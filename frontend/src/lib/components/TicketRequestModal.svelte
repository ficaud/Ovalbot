<script lang="ts">
  import type {
    MatchView,
    TicketKind,
    TicketRequestDraft,
    TicketRequestStatus,
    TicketRequestView
  } from '#lib/types';

  const MAX_SINGLE = 10;
  const MIN_GROUP = 2;
  const MAX_GROUP = 10;

  let {
    onsave,
    onremove,
    onpaid,
    onretry
  }: {
    onsave: (draft: TicketRequestDraft) => Promise<void>;
    onremove: (matchId: number) => Promise<void>;
    onpaid: (matchId: number, reservation: string) => Promise<TicketRequestView>;
    onretry: (matchId: number) => Promise<void>;
  } = $props();

  let dialogEl: HTMLDialogElement;

  let match = $state<MatchView | null>(null);
  let hasExisting = $state(false);
  let kind = $state<TicketKind>('single');
  let singleQuantity = $state<number | undefined>(1);
  let singlePrice = $state<number | undefined>(undefined);
  let duoPrice = $state<number | undefined>(undefined);
  let groupPlaces = $state<number | undefined>(4);
  let saving = $state(false);
  let removing = $state(false);
  let confirming = $state(false);
  let retrying = $state(false);
  let serverError = $state('');
  let status = $state<TicketRequestStatus | undefined>(undefined);
  let stored = $state<TicketRequestView>();
  let now = $state(0);
  let busy = $derived(saving || removing || retrying || confirming);
  $effect(() => {
    if (!stored?.reservations.length) return;
    const timer = setInterval(() => now = Math.floor(Date.now() / 1000), 1000);
    return () => clearInterval(timer);
  });

  // A request that left `pending` can no longer be modified (the backend answers 409).
  let locked = $derived(status !== undefined && status !== 'pending');

  // Seats the bot has seen on this match's resale (null = resale never tracked).
  let seatsSeen = $derived(match?.stats?.seats_seen ?? null);
  let seatsClaimed = $derived(match?.stats?.seats_claimed ?? null);

  let error = $derived.by(() => {
    if (kind === 'notify') {
      // Notification-only: nothing to configure.
      return '';
    }
    if (kind === 'single') {
      if (!inRange(singleQuantity, 1, MAX_SINGLE)) {
        return `Number of tickets must be between 1 and ${MAX_SINGLE}.`;
      }
      return priceError(singlePrice, 'per ticket');
    }
    if (kind === 'duo') {
      return priceError(duoPrice, 'per seat');
    }
    if (!inRange(groupPlaces, MIN_GROUP, MAX_GROUP)) {
      return `Number of places must be between ${MIN_GROUP} and ${MAX_GROUP}.`;
    }
    return '';
  });

  function inRange(value: number | undefined, min: number, max: number): boolean {
    return value !== undefined && Number.isInteger(value) && value >= min && value <= max;
  }

  function validPrice(value: number | undefined): value is number {
    return value !== undefined && Number.isFinite(value) && value > 0;
  }

  function priceError(value: number | undefined, suffix: string): string {
    return validPrice(value) ? '' : `Enter a maximum price ${suffix}.`;
  }

  function toCents(value: number | undefined): number | null {
    return validPrice(value) ? Math.round(value * 100) : null;
  }

  function toEuros(cents: number | null): number | undefined {
    return cents === null ? undefined : cents / 100;
  }

  export function open(
    selected: MatchView,
    draft: TicketRequestDraft | null,
    existing?: TicketRequestView
  ) {
    match = selected;
    hasExisting = draft !== null;
    kind = draft?.kind ?? 'single';
    singleQuantity = draft?.single.quantity ?? 1;
    singlePrice = toEuros(draft?.single.maxPriceCents ?? null);
    duoPrice = toEuros(draft?.duo.maxPriceCents ?? null);
    groupPlaces = draft?.group.places ?? 4;
    stored = existing;
    now = Math.floor(Date.now() / 1000);
    status = existing?.status;
    saving = false;
    removing = false;
    confirming = false;
    retrying = false;
    serverError = '';
    dialogEl?.showModal();
  }

  function close() {
    dialogEl?.close();
  }

  // Swaps in a refetched MatchView (fresh resale statistics). Guarded on the
  // match id so a late response cannot clobber a match opened since.
  export function updateMatch(next: MatchView) {
    if (match?.id === next.id) {
      match = next;
    }
  }

  async function save() {
    if (!match || error !== '' || saving || removing || locked) return;
    saving = true;
    serverError = '';
    try {
      await onsave({
        matchId: match.id,
        kind,
        single: {
          quantity: inRange(singleQuantity, 1, MAX_SINGLE) ? singleQuantity! : 1,
          maxPriceCents: toCents(singlePrice)
        },
        duo: { maxPriceCents: toCents(duoPrice) },
        group: {
          places: inRange(groupPlaces, MIN_GROUP, MAX_GROUP) ? groupPlaces! : MIN_GROUP
        }
      });
      close();
    } catch (err) {
      serverError = err instanceof Error ? err.message : 'Failed to send ticket request';
    } finally {
      saving = false;
    }
  }

  async function remove() {
    if (!match || saving || removing || locked) return;
    removing = true;
    serverError = '';
    try {
      await onremove(match.id);
      close();
    } catch (err) {
      serverError = err instanceof Error ? err.message : 'Failed to remove ticket request';
    } finally {
      removing = false;
    }
  }

  async function confirmPaid(id: string) {
    if (!match || busy) return;
    confirming = true;
    serverError = '';
    try {
      stored = await onpaid(match.id, id);
      status = stored.status;
    } catch (err) {
      serverError = err instanceof Error ? err.message : 'Failed to confirm the purchase';
    } finally {
      confirming = false;
    }
  }

  async function retryRequest() {
    if (!match || confirming || retrying) return;
    if (status !== 'accepted' && status !== 'failed') return;
    retrying = true;
    serverError = '';
    try {
      await onretry(match.id);
      stored = undefined;
      status = 'pending';
    } catch (err) {
      serverError = err instanceof Error ? err.message : 'Failed to retry the request';
    } finally {
      retrying = false;
    }
  }
</script>

<dialog bind:this={dialogEl} class="modal" onclose={() => stored = undefined}
  oncancel={(event) => { if (busy) event.preventDefault(); }}>
  <div class="modal__head">
    <h2>Ticket request</h2>
    <button class="modal__close" type="button" aria-label="Close" disabled={busy} onclick={close}>&times;</button>
  </div>

  {#if match}
    <p class="muted">For {match.team} vs {match.opponent} — {match.kickoff}</p>
  {/if}

  {#if serverError}
    <div class="alert alert-error">{serverError}</div>
  {/if}

  {#if stored?.paid}
    <p class="alert alert-success">Payment confirmed for {stored.paid} seat(s).</p>
  {/if}
  {#if stored?.reservations.length}
    <div class="alert alert-info">
      <strong>Payment confirmation required</strong>
      <p>Pay on the official ticketing site, then confirm each paid pack here within
        20 minutes of its addition. Unconfirmed seats expire and the bot may look for replacements.</p>
      {#each stored.reservations as pack (pack.id)}
        {@const remaining = pack.expires_at - now}
        <p>Pack #{pack.pack_id} · {pack.seats} seat(s) ·
          {remaining > 0 ? `${Math.floor(remaining / 60)}:${String(remaining % 60).padStart(2, '0')} left` : 'Expired — reopen to refresh'}</p>
        <button class="btn btn-primary" type="button" disabled={busy || remaining <= 0}
          onclick={() => confirmPaid(pack.id)}>I paid for pack #{pack.pack_id}</button>
      {/each}
    </div>
  {/if}
  {#if locked && status}
    {#if status === 'accepted'}
      <p class="hint">
        Retry releases the seats the bot tracked and lets it look for seats again — do it once
        your cart is empty or expired.
      </p>
    {:else if status === 'failed'}
      <div class="alert alert-error">
        The bot could not complete this order. Check your cart on the official ticketing site before retrying. Only retry once the cart is empty or expired.
      </div>
    {:else if status === 'purchased'}
      <div class="alert alert-success">Purchase confirmed — this request is complete.</div>
    {:else}
      <div class="alert alert-error">
        This request is now “{status.toUpperCase()}” and can no longer be modified.
      </div>
    {/if}
  {/if}

  {#if hasExisting && !locked}
    <p class="hint">Changing this request starts a new order at the back of the queue.
      Changing or removing it releases unpaid reservations in OvalBot only.
      Check your shop cart separately. Previous payments do not count toward a new order.</p>
  {/if}
  <fieldset class="options" disabled={locked || busy}>
    <legend>Choose one option for this match.</legend>

    <div class="option" class:option--active={kind === 'single'}>
      <label class="option__head">
        <input type="radio" name="ticket-kind" value="single" bind:group={kind} />
        <span>Single tickets</span>
      </label>
      <div class="option__fields" class:option__fields--off={kind !== 'single'}>
        <label class="option__field">
          <span>Number of tickets (1–{MAX_SINGLE})</span>
          <input
            class="input"
            type="number"
            min="1"
            max={MAX_SINGLE}
            step="1"
            bind:value={singleQuantity}
            disabled={kind !== 'single'}
          />
        </label>
        <label class="option__field">
          <span>Max price per ticket</span>
          <span class="price">
            <input
              class="input"
              type="number"
              min="0"
              step="0.01"
              inputmode="decimal"
              bind:value={singlePrice}
              disabled={kind !== 'single'}
            />
            <span class="price__unit">€</span>
          </span>
        </label>
        {#if kind === 'single' && inRange(singleQuantity, 1, MAX_SINGLE)}
          <p class="hint">
            Up to {singleQuantity} ticket{singleQuantity === 1 ? '' : 's'}, bought as they become
            available.
          </p>
        {/if}
        {#if kind === 'single' && error}
          <p class="hint hint--warn">{error}</p>
        {/if}
      </div>
    </div>

    <div class="option" class:option--active={kind === 'duo'}>
      <label class="option__head">
        <input type="radio" name="ticket-kind" value="duo" bind:group={kind} />
        <span>Duo (2 adjacent seats)</span>
      </label>
      <div class="option__fields" class:option__fields--off={kind !== 'duo'}>
        <label class="option__field">
          <span>Max price per seat</span>
          <span class="price">
            <input
              class="input"
              type="number"
              min="0"
              step="0.01"
              inputmode="decimal"
              bind:value={duoPrice}
              disabled={kind !== 'duo'}
            />
            <span class="price__unit">€</span>
          </span>
        </label>
        <p class="hint">
          One pair, bought as a single resale listing. The bot only takes a pair seated next to each
          other (same block and row, numbers two apart) within your per-seat budget.
        </p>
        {#if kind === 'duo' && error}
          <p class="hint hint--warn">{error}</p>
        {/if}
      </div>
    </div>

    <div class="option" class:option--active={kind === 'group'}>
      <label class="option__head">
        <input type="radio" name="ticket-kind" value="group" bind:group={kind} />
        <span>Group tickets — grass area only (pelouse)</span>
      </label>
      <div class="option__fields" class:option__fields--off={kind !== 'group'}>
        <label class="option__field">
          <span>Number of places ({MIN_GROUP}–{MAX_GROUP})</span>
          <input
            class="input"
            type="number"
            min={MIN_GROUP}
            max={MAX_GROUP}
            step="1"
            bind:value={groupPlaces}
            disabled={kind !== 'group'}
          />
        </label>
        <p class="hint">
          No assigned seat: the group can stand together. The standard pelouse price applies.
        </p>
        {#if kind === 'group' && error}
          <p class="hint hint--warn">{error}</p>
        {/if}
      </div>
    </div>
    <div class="option" class:option--active={kind === 'notify'}>
      <label class="option__head">
        <input type="radio" name="ticket-kind" value="notify" bind:group={kind} />
        <span>Match tickets notification</span>
      </label>
      <div class="option__fields" class:option__fields--off={kind !== 'notify'}>
        <p class="hint">
          To get notified each time there is a match ticket available on resale. The bot will not
          try to buy for this match.
        </p>
      </div>
    </div>
  </fieldset>
  {#if seatsSeen !== null}
    <div class="statistic">
      <p>Already <b>{seatsSeen} ticket{seatsSeen === 1 ? '' : 's'}</b> have been detected on the resale</p>
      {#if seatsClaimed !== null && seatsClaimed > 0}
        <p>
          The bot has claimed <b>{seatsClaimed} seat{seatsClaimed === 1 ? '' : 's'}</b> for you so far
        </p>
      {/if}
    </div>
  {/if}
  <div class="actions">
    {#if hasExisting && !locked}
      <button
        class="btn btn-danger"
        type="button"
        onclick={remove}
        disabled={busy}
      >
        {removing ? 'Removing…' : 'Remove request'}
      </button>
    {/if}
    <div class="actions__end">
      <button
        class="btn btn-secondary"
        type="button"
        onclick={close}
        disabled={saving || removing || confirming || retrying}
      >
        Close
      </button>
      {#if !locked}
        <button
          class="btn btn-primary"
          type="button"
          onclick={save}
          disabled={error !== '' || busy}
        >
          {saving ? 'Saving…' : 'Save request'}
        </button>
      {:else if status === 'accepted'}
        <button
          class="btn btn-secondary"
          type="button"
          onclick={retryRequest}
          disabled={confirming || retrying}
          title="Release the seats tracked by the bot and let it try again"
        >
          {retrying ? 'Retrying…' : 'Retry'}
        </button>
      {:else if status === 'failed'}
        <button
          class="btn btn-primary"
          type="button"
          onclick={retryRequest}
          disabled={confirming || retrying}
        >
          {retrying ? 'Retrying…' : 'Retry'}
        </button>
      {/if}
    </div>
  </div>
</dialog>

<style>
  .options {
    border: none;
    padding: 0;
    margin: 16px 0 0;
  }

  .options legend {
    font-weight: 600;
    font-size: 0.9rem;
    padding: 0;
    margin-bottom: 10px;
  }

  .option {
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 12px 14px;
    margin-bottom: 10px;
    transition: border-color 0.15s ease;
  }

  .option--active {
    border-color: var(--yellow);
    background: #fffdf0;
  }

  .option__head {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    font-weight: 600;
  }

  .option__fields {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 12px;
  }

  .option__fields--off .option__field > span:first-child {
    opacity: 0.5;
  }

  .option__field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .option__field > span:first-child {
    font-size: 0.9rem;
    font-weight: 600;
  }

  .price {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .price__unit {
    color: var(--muted);
    font-weight: 600;
  }

  .hint--warn {
    color: var(--danger);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 20px;
  }

  .actions__end {
    display: flex;
    gap: 8px;
    margin-left: auto;
  }
</style>
