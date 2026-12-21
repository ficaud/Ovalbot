<script lang="ts">
  import { onMount } from 'svelte';
  import type { PageData } from './$types';
  import type {
    MatchView,
    TeamView,
    TicketRequestDraft,
    TicketRequestView
  } from '#lib/types';
  import {
    ApiError,
    deleteRequest,
    getNotifications,
    getTeamMatches,
    getTeams,
    listRequests,
    markRequestPurchased,
    putRequest,
    resetRequest,
    subscribe,
    toTicketRequestDraft,
    unsubscribe
  } from '#lib/api';
  import NotificationSettingsModal from '#lib/components/NotificationSettingsModal.svelte';
  import ShopCredentialsModal from '#lib/components/ShopCredentialsModal.svelte';
  import TicketRequestModal from '#lib/components/TicketRequestModal.svelte';

  let { data }: { data: PageData } = $props();

  let teams: TeamView[] = $state([]);
  let selected = $state('stade-rochelais');
  let matches: MatchView[] = $state([]);
  let loading = $state(false);
  let subscribed: number[] = $state([]);
  let pending: number[] = $state([]);
  let requests = $state<Record<number, TicketRequestDraft>>({});
  let storedRequests = $state<Record<number, TicketRequestView>>({});
  let requestsLoading = $state(true);
  let requestsError = $state<'session' | 'network' | null>(null);
  let calendarError = $state(false);

  let settingsModal: ReturnType<typeof NotificationSettingsModal> | undefined;
  let shopModal: ReturnType<typeof ShopCredentialsModal> | undefined;
  let requestModal: ReturnType<typeof TicketRequestModal> | undefined;

  // The tickets bot currently only scrapes the Stade Rochelais billetterie
  // (the club's upcoming home games); requests for any other team cannot be
  // serviced. Extend when a new club parser is added.
  const BOT_SUPPORTED_TEAM_IDS = ['stade-rochelais'];

  const BOT_UNAVAILABLE_TITLE =
    'The bot only covers Stade Rochelais home games for now.';

  function isBotSupported(match: MatchView): boolean {
    return BOT_SUPPORTED_TEAM_IDS.includes(match.team_id);
  }

  function isRequestable(match: MatchView): boolean {
    // Existing requests stay reachable so they can still be removed.
    return (
      isBotSupported(match) ||
      requests[match.id] !== undefined ||
      storedRequests[match.id] !== undefined
    );
  }

  async function saveRequest(draft: TicketRequestDraft) {
    await putRequest(draft);
    requests = { ...requests, [draft.matchId]: draft };
    delete storedRequests[draft.matchId];
  }

  async function removeRequest(matchId: number) {
    await deleteRequest(matchId);
    const next = { ...requests };
    delete next[matchId];
    requests = next;
    delete storedRequests[matchId];
  }

  async function confirmPurchase(matchId: number, reservation: string) {
    await markRequestPurchased(matchId, reservation);
    const updated = (await listRequests()).find((r) => r.match_id === matchId);
    if (!updated) throw new Error('Request no longer available.');
    storedRequests[matchId] = updated;
    return updated;
  }

  async function retryRequest(matchId: number) {
    await resetRequest(matchId);
    delete storedRequests[matchId];
  }

  let matchLoad = 0;
  let matchError = $state(false);

  async function refreshMatches(modalId?: number) {
    const team = selected;
    const load = ++matchLoad;
    loading = modalId === undefined;
    matchError = false;
    try {
      const next = await getTeamMatches(team);
      if (load !== matchLoad || team !== selected) return;
      matches = next;
      const updated = next.find((m) => m.id === modalId);
      if (updated) requestModal?.updateMatch(updated);
    } catch {
      if (load === matchLoad && modalId === undefined) matchError = true;
    } finally {
      if (load === matchLoad) loading = false;
    }
  }

  // Resolve the authoritative status before exposing any editable fields.
  async function openRequest(match: MatchView) {
    if (requestsLoading) return;
    const selection = matchLoad;
    if (!(await loadRequests()) || selection !== matchLoad) return;
    requestModal?.open(match, requests[match.id] ?? null, storedRequests[match.id]);
    await refreshMatches(match.id);
  }

  async function toggleNotification(match: MatchView) {
    if (pending.includes(match.id)) return;
    pending = [...pending, match.id];
    try {
      if (subscribed.includes(match.id)) {
        await unsubscribe(match.id);
        subscribed = subscribed.filter((id) => id !== match.id);
      } else {
        await subscribe(match.id);
        subscribed = [...subscribed, match.id];
      }
    } finally {
      pending = pending.filter((id) => id !== match.id);
    }
  }

  async function loadRequests() {
    requestsLoading = true;
    requestsError = null;
    try {
      const stored = await listRequests();
      requests = Object.fromEntries(
        stored.map((view) => [view.match_id, toTicketRequestDraft(view)])
      );
      storedRequests = Object.fromEntries(stored.map((view) => [view.match_id, view]));
      return true;
    } catch (error) {
      requestsError = error instanceof ApiError && error.status === 401 ? 'session' : 'network';
      return false;
    } finally {
      requestsLoading = false;
    }
  }

  async function loadCalendar() {
    calendarError = false;
    try {
      [teams, subscribed] = await Promise.all([getTeams(), getNotifications()]);
      await refreshMatches();
    } catch {
      calendarError = true;
    }
  }

  onMount(() => {
    if (data.user.status !== 'active') return;
    void loadRequests();
    void loadCalendar();
  });
</script>

<svelte:head>
  <title>OvalBot</title>
</svelte:head>
<section class="page">
  {#if data.user.status === 'waiting'}
    <div class="card">
      <h2>You're on the waitlist</h2>
      <p class="muted">
        OvalBot is limited to 10 active members. Your account is confirmed — a spot will open up
        soon and you'll be able to browse the match calendar.
      </p>
    </div>
  {:else}
    <div class="card">
      <h2>Home matches</h2>
      <p class="muted">Pick a team to see its upcoming home games.</p>
      <label class="field" for="team-select">Team</label>
      <select
        id="team-select"
        class="input"
        value={selected}
        onchange={(event) => {
          selected = event.currentTarget.value;
          void refreshMatches();
        }}
      >
        {#each teams as team (team.id)}
          <option value={team.id}>{team.name}</option>
        {/each}
      </select>
    </div>

    {#if requestsError === 'session'}
      <p role="alert">Your session expired. <a href="/login" data-sveltekit-reload>Sign in again</a></p>
    {:else if requestsError}
      <p role="alert">Could not load ticket requests. <button onclick={loadRequests}>Retry</button></p>
    {:else if requestsLoading}
      <p role="status">Loading ticket requests…</p>
    {/if}
    {#if calendarError}
      <p role="alert">Could not load calendar. <button onclick={loadCalendar}>Retry</button></p>
    {:else if loading || !teams.length}
      <p class="muted">Loading…</p>
    {:else if matchError}
      <p role="alert">Could not load matches. <button onclick={() => refreshMatches()}>Retry</button></p>
    {:else if matches.length === 0}
      <div class="card">
        <p class="muted">No upcoming home matches for this team.</p>
      </div>
    {:else}
      <div class="matches">
        {#each matches as match (match.id)}
          <div class="match-card">
            <div class="match-card__teams">
              <span class="match-card__club">
                <img
                  class="match-card__logo"
                  src={`/teams/${match.team_id}.png`}
                  alt={match.team}
                />
                <span class="match-card__name">{match.team}</span>
              </span>
              <span class="match-card__vs">vs</span>
              <span class="match-card__club match-card__club--away">
                <span class="match-card__name">{match.opponent}</span>
                <img
                  class="match-card__logo"
                  src={`/teams/${match.opponent_id}.png`}
                  alt={match.opponent}
                />
              </span>
            </div>
            <div class="match-card__footer">
              <span class="match-card__kickoff">{match.kickoff}</span>
              <div class="match-card__meta">
                <button
                  class="bell"
                  class:bell--active={requests[match.id] !== undefined}
                  type="button"
                  disabled={requestsLoading || !!requestsError || !isRequestable(match)}
                  aria-label="Ticket request"
                  title={isRequestable(match)
                    ? 'Ticket request'
                    : BOT_UNAVAILABLE_TITLE}
                  onclick={() => openRequest(match)}
                >
                  <svg
                    viewBox="0 0 24 24"
                    fill="none"
                    stroke="currentColor"
                    stroke-width="2"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    aria-hidden="true"
                  >
                    <path d="M12 8V4H8" />
                    <rect width="16" height="12" x="4" y="8" rx="2" />
                    <path d="M2 14h2" />
                    <path d="M20 14h2" />
                    <path d="M15 13v2" />
                    <path d="M9 13v2" />
                  </svg>
                </button>
                {#if match.status === 'not scheduled'}
                  <button
                    class="bell"
                    class:bell--active={subscribed.includes(match.id)}
                    type="button"
                    disabled={pending.includes(match.id)}
                    aria-pressed={subscribed.includes(match.id)}
                    aria-label={subscribed.includes(match.id)
                      ? 'Turn off notifications for this match'
                      : 'Be notified when this match gets a date'}
                    title={subscribed.includes(match.id)
                      ? 'Turn off notifications for this match'
                      : 'Be notified when this match gets a date'}
                    onclick={() => toggleNotification(match)}
                  >
                    <svg
                      viewBox="0 0 24 24"
                      fill="none"
                      stroke="currentColor"
                      stroke-width="2"
                      stroke-linecap="round"
                      stroke-linejoin="round"
                      aria-hidden="true"
                    >
                      <path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9" />
                      <path d="M10.3 21a1.94 1.94 0 0 0 3.4 0" />
                    </svg>
                  </button>
                {/if}
                <span
                  class="badge {match.status === 'scheduled'
                    ? 'badge-scheduled'
                    : 'badge-tbd'}"
                >
                  {match.status}
                </span>
              </div>
            </div>
          </div>
        {/each}
      </div>
    {/if}

    {#if data.user.role === 'admin'}
      <div class="card">
        <h3>Administration</h3>
        <p class="muted">Manage accounts and the waitlist.</p>
        <a href="/admin" class="btn btn-secondary">Manage accounts</a>
      </div>
    {/if}

    <div class="card">
      <h3>Notifications</h3>
      <p class="muted">Choose how you want to be alerted when a match gets a date.</p>
      <button class="btn btn-secondary" type="button" onclick={() => settingsModal?.open()}>
        Notification settings
      </button>
    </div>

    <div class="card">
      <h3>Bot billetterie account</h3>
      {#if data.user.shop_email}
        {#if data.user.cart_alerts_available === false}
          <p class="alert alert-error">
            Automatic cart additions are paused. Enable email or link and enable Telegram
            in notification settings. If alerts remain unavailable, contact the administrator.
          </p>
        {:else}
        <p class="muted">
          Connected as <strong>{data.user.shop_email}</strong> — the bot adds matching resale seats
          to your cart and alerts you to pay.
        </p>
        {/if}
      {:else}
        <p class="muted">
          Store your club's ticketing credentials so the bot can buy for you (automatic
          add-to-cart, you pay in your cart when alerted).
        </p>
      {/if}
      <button class="btn btn-secondary" type="button" onclick={() => shopModal?.open()}>
        {data.user.shop_email ? 'Manage billetterie account' : 'Connect billetterie account'}
      </button>
    </div>
  {/if}
</section>

<NotificationSettingsModal
  bind:this={settingsModal}
  telegramLinked={data.user.telegram_linked}
  notifyEmail={data.user.notify_email}
  notifyTelegram={data.user.notify_telegram}
  isAdmin={data.user.role === 'admin'}
/>

<ShopCredentialsModal
  bind:this={shopModal}
  shopEmail={data.user.shop_email}
/>

<TicketRequestModal
  bind:this={requestModal}
  onsave={saveRequest}
  onremove={removeRequest}
  onpaid={confirmPurchase}
  onretry={retryRequest}
/>

<style>
  .matches {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .match-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    text-align: left;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 16px 20px;
    font-family: inherit;
    font-size: 1rem;
    color: var(--ink);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.06);
    transition: border-color 0.15s ease;
  }

  .bell {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border-radius: 50%;
    border: 1px solid var(--border);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    transition:
      color 0.15s ease,
      border-color 0.15s ease,
      background 0.15s ease;
  }

  .bell svg {
    width: 16px;
    height: 16px;
  }

  .bell:hover:not(:disabled) {
    border-color: var(--yellow);
    color: var(--black);
  }

  .bell:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .bell--active {
    background: var(--yellow);
    border-color: var(--yellow);
    color: var(--black);
  }

  .match-card:hover {
    border-color: var(--yellow);
  }

  .match-card__teams {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .match-card__club {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: 1;
    min-width: 0;
  }

  .match-card__club--away {
    justify-content: flex-end;
  }

  .match-card__logo {
    width: 28px;
    height: 28px;
    object-fit: contain;
    flex-shrink: 0;
  }

  .match-card__name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .match-card__vs {
    color: var(--muted);
    font-weight: 500;
    flex-shrink: 0;
  }

  .match-card__footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .match-card__kickoff {
    color: var(--muted);
    font-size: 0.9rem;
  }

  .match-card__meta {
    display: flex;
    align-items: center;
    gap: 10px;
  }
</style>
