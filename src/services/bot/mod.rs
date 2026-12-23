//! Background ticket resale scanner (the bot).
//!
//! Two passes per tick:
//! 1. **Discovery** (every `BOT_HOME_REFRESH_SECS`): fetch the billetterie
//!    home page, resolve each card against the calendar snapshot
//!    ([`crate::services::bot::matching`]) and persist every open resale link in
//!    `resale_links` ([`crate::services::bot::resale::upsert_discovered`]). The
//!    home page is only hit for discovery; a waiting-queue page is reported
//!    distinctly and never stops the polling.
//! 2. **Direct poll** (every `BOT_SCAN_INTERVAL_SECS`): fetch each stored
//!    link directly ([`crate::services::bot::resale::links_to_scan`]), record the
//!    seats durably in `ticket_offers`
//!    ([`crate::services::tickets::record_offers`]), match the listing against
//!    the pending **buying** requests
//!    ([`crate::services::bot::purchases::plan_checkouts`]) to feed the Phase 4B
//!    checkout orchestrator, and only then alert the pending `ticket_requests`
//!    alerters ([`crate::services::notifications::notify_new_seats`]) through
//!    email and/or Telegram. The purchase phase comes first because a slow
//!    notification channel must never postpone an add-to-cart past the resale
//!    window.
//!
//! `ticket_offers` is the single "new seats" source of truth: only the seats
//! it actually inserts are logged, so a restart never re-announces old seats.

pub mod checkout;
pub mod dispatch;
pub mod matching;
pub(crate) mod outbox;
pub mod purchases;
pub mod quiet_hours;
pub mod resale;

use std::time::Duration;
use std::time::Instant;

use parser::core::encounter::Encounter;
use parser::core::seat::Seat;
use parser::interface::club_manager;
use parser::interface::curl::web::RATE_LIMITED;
use parser::interface::ScanError;
use scanner::app::scan::Scanner;

use crate::services::bot::resale::{ScanStatus, ScanTarget};
use crate::services::channels::alerts::{SeatAlert, SeatBrief};
use crate::services::state::AppState;
use crate::services::tickets::{self, OfferKey};
use dispatch::Dispatch;

// ============================== SCAN LOOP ==============================

/// Starts the ticket resale scanner loop (the bot). Disabled by default; enable
/// with `BOT_ENABLED=true`. Two cadences: `BOT_SCAN_INTERVAL_SECS` drives the
/// whole loop (direct poll of the stored links, default 60 s), and
/// `BOT_HOME_REFRESH_SECS` the home-page discovery (default 60 s).
pub fn spawn(state: AppState) {
    if !env_flag("BOT_ENABLED", true) {
        tracing::info!("bot scan disabled (set BOT_ENABLED=true to enable)");
        return;
    }

    let quiet = *quiet_hours::WINDOW;

    let club = club_manager::stade_rochelais();
    let poll_secs = scan_interval(env_u64("BOT_SCAN_INTERVAL_SECS", 60));
    let home_secs = env_u64("BOT_HOME_REFRESH_SECS", 60);

    tracing::info!(
        "bot scan enabled: resale poll every {poll_secs}s, home discovery every {home_secs}s"
    );
    tokio::spawn(async move {
        let alerts = Dispatch::start(&state);
        let scanner = Scanner::default();
        let second = Scanner::default();
        let mut interval = tokio::time::interval(Duration::from_secs(poll_secs));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        // Last successful home discovery, to pace the next one. Empty at
        // startup so the first tick discovers immediately (cold start).
        let mut last_refresh: Option<Instant> = None;
        // Quiet-window state at the previous tick. Empty at startup so the
        // first tick never reports a transition.
        let mut in_quiet: Option<bool> = None;
        loop {
            interval.tick().await;
            let quiet_now = quiet.is_quiet_hours();
            match quiet_hours::phase_change(in_quiet, quiet_now) {
                Some(quiet_hours::QuietChange::Started) => {
                    tracing::info!("quiet hours started ({}): new checkouts blocked", quiet);
                }
                Some(quiet_hours::QuietChange::Ended) => {
                    tracing::info!("quiet hours ended ({}): new checkouts allowed", quiet);
                }
                None => {}
            }
            in_quiet = Some(quiet_now);
            expire_finished_requests(&state).await;
            if let Err(e) = tickets::expire_unpaid(&state.pool).await {
                tracing::warn!("failed to expire unpaid reservations: {e}");
                continue;
            }
            let mut pacing = Pacing::Normal;
            let mut prefetched = None;
            if last_refresh.is_none_or(|at: Instant| at.elapsed().as_secs() >= home_secs) {
                // Overlap only the oldest stored link with discovery. Reload
                // the ordered registry before consuming any speculative data.
                let oldest = resale::links_to_scan(&state.pool)
                    .await
                    .ok()
                    .and_then(|links| links.into_iter().next());
                let (home, first) = tokio::join!(
                    discover_home(&state, &scanner, &club, &mut last_refresh),
                    async {
                        let target = oldest?;
                        let listing = fetch_listing(&second, &target).await;
                        Some((target, listing))
                    }
                );
                pacing = home;
                prefetched = first;
            }
            if pacing != Pacing::Stop {
                poll_links(
                    &state,
                    [&scanner, &second],
                    quiet_now,
                    &alerts,
                    pacing,
                    prefetched,
                )
                .await;
            }
        }
    });
}

// ============================== EXPIRATION PASS ==============================

/// Expires the ticket requests of finished matches (calendar snapshot):
/// a match the bot can no longer serve must not keep its requests open.
/// Cheap per tick (no-op when no match is finished) and idempotent.
///
/// # Arguments
/// * `state` - shared app dependencies (pool + calendar snapshot)
async fn expire_finished_requests(state: &AppState) {
    let finished: Vec<i64> = state
        .calendar
        .snapshot()
        .iter()
        .filter(|event| event.status == calendar::MatchStatus::Finished)
        .map(|event| i64::from(event.id))
        .collect();
    if finished.is_empty() {
        return;
    }
    if let Err(e) = tickets::expire_stale(&state.pool, &finished).await {
        tracing::warn!("failed to expire ticket requests: {e}");
    }
}

// ============================== ENV HELPERS ==============================
/// Reads a boolean flag from the environment (`1`/`true`/`0`/`false`, case-insensitive).
///
/// Public because the binary also parses the checkout flags (`CART_ENABLED`,
/// `CART_DRY_RUN`) when it builds the app state.
pub fn env_flag(name: &str, default: bool) -> bool {
    std::env::var(name)
        .ok()
        .map(|v| match v.trim().to_ascii_lowercase().as_str() {
            "1" | "true" => true,
            "0" | "false" => false,
            _ => default,
        })
        .unwrap_or(default)
}

/// Reads a non-negative integer from the environment.
fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

/// Tokio intervals require a positive period, unlike the discovery throttle.
fn scan_interval(seconds: u64) -> u64 {
    if seconds == 0 {
        tracing::warn!("BOT_SCAN_INTERVAL_SECS cannot be zero; using 60 seconds");
        return 60;
    }
    seconds
}

// ============================== DISCOVERY PASS ==============================

/// Runs the home-discovery pass when its cadence allows it: fetch + parse the
/// match list, resolve every card against the calendar snapshot, then persist
/// the links in `resale_links`.
///
/// A queued or failed home page never aborts the loop: the caller just logs a
/// warning and the stored links keep polling.
///
/// # Arguments
/// * `state` - shared app dependencies (pool + calendar snapshot)
/// * `club` - the club to discover
/// * `scanner` - anonymous transport shared with resale polling
/// * `last_refresh` - pacing state, updated on the first success
async fn discover_home(
    state: &AppState,
    scanner: &Scanner,
    club: &parser::core::club::Club,
    last_refresh: &mut Option<Instant>,
) -> Pacing {
    match scanner.discover(club.clone()).await {
        Ok(encounters) => {
            // Resolve every encounter against the calendar snapshot: it is
            // populated by the first sync, started before this loop.
            let events = state.calendar.snapshot();
            let match_ids = resolve_encounters(&encounters, &events);
            match resale::upsert_discovered(&state.pool, &encounters, &match_ids).await {
                Ok(counts) => tracing::debug!(
                    cards = encounters.len(),
                    links = counts.with_link,
                    new = counts.inserted,
                    updated = counts.updated,
                    "bot home refresh"
                ),
                Err(e) => tracing::warn!("home refresh: failed to persist resale links: {e}"),
            }
            if encounters.is_empty() {
                // With a live site this never happens: dozens of cards are
                // always listed. Debug-worthy, so the caller sees it.
                tracing::warn!("bot home refresh: 0 card parsed — queue page or layout change?");
            } else {
                *last_refresh = Some(Instant::now());
            }
        }
        Err(ScanError::WaitingQueue) => {
            tracing::warn!("bot home refresh blocked by waiting queue; stored links keep polling");
            return Pacing::Serial;
        }
        Err(ScanError::Fetch(e)) => {
            tracing::warn!("bot home refresh failed: {e}");
            if e == RATE_LIMITED {
                return Pacing::Stop;
            }
        }
    }
    Pacing::Normal
}

/// Resolves every encounter against the calendar snapshot.
///
/// Unresolvable encounters (non-match cards, unknown opponents, unparseable
/// date, no or ambiguous calendar match) log at debug and yield `None`,
/// keeping index alignment with `encounters`.
///
/// # Returns
/// One entry per encounter, in order: `Some(match_id)` when the encounter is
/// tied to exactly one calendar match, `None` otherwise.
fn resolve_encounters(encounters: &[Encounter], events: &[calendar::Event]) -> Vec<Option<u32>> {
    encounters
        .iter()
        .map(|encounter| match matching::resolve(encounter, events) {
            Ok(match_id) => Some(match_id),
            Err(e) => {
                tracing::debug!(
                    title = %encounter.title,
                    date = %encounter.date,
                    error = %e,
                    "encounter not resolved"
                );
                None
            }
        })
        .collect()
}

// ============================== DIRECT POLL PASS ==============================

/// Polls every stored resale link directly: fetches the product page, records
/// the seats and alerts the requesters. The DB drives the loop, so a queued
/// home page changes nothing here.
///
/// Fetch/dB failures warn and continue — one broken link cannot skip the
/// others.
async fn poll_links(
    state: &AppState,
    scanners: [&Scanner; 2],
    is_quiet_hours: bool,
    alerts: &Dispatch,
    pacing: Pacing,
    prefetched: Option<(ScanTarget, Listing)>,
) {
    let targets = match resale::links_to_scan(&state.pool).await {
        Ok(targets) => targets,
        Err(e) => {
            tracing::warn!("resale poll: failed to read resale_links: {e}");
            return;
        }
    };
    if targets.is_empty() {
        tracing::debug!("resale poll: no stored link yet (waiting for the first discovery)");
        return;
    }
    let mut pending = targets.iter();
    let mut serial = pacing == Pacing::Serial;
    if let Some((old, listing)) = prefetched {
        let backoff = listing.pacing();
        if targets.first() == Some(&old) {
            pending.next();
            poll_one(state, &old, listing, is_quiet_hours, alerts).await;
        }
        if backoff == Pacing::Stop {
            return;
        }
        serial |= backoff == Pacing::Serial;
    }
    while let Some(first) = pending.next() {
        let second = if serial { None } else { pending.next() };
        // The first listing can go straight to checkout while the second GET
        // is running. Only the read-only work overlaps; writes stay ordered.
        let (first_status, next) = tokio::join!(
            async {
                let result = fetch_listing(scanners[0], first).await;
                let status = result.pacing();
                poll_one(state, first, result, is_quiet_hours, alerts).await;
                status
            },
            async {
                match second {
                    Some(target) => Some((target, fetch_listing(scanners[1], target).await)),
                    None => None,
                }
            }
        );
        let mut status = first_status;
        if let Some((target, result)) = next {
            status = status.max(result.pacing());
            poll_one(state, target, result, is_quiet_hours, alerts).await;
        }
        match status {
            Pacing::Normal => {}
            Pacing::Serial => serial = true,
            Pacing::Stop => break,
        }
    }
}

/// Back off for the rest of this tick after queue or rate-limit responses.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Pacing {
    Normal,
    Serial,
    Stop,
}

/// Result of a read-only poll, before any database or cart operation.
struct Listing {
    started: Instant,
    result: Option<Result<Vec<Seat>, ScanError>>,
}

impl Listing {
    /// A queue disables parallelism; a rate limit stops scheduling new reads.
    fn pacing(&self) -> Pacing {
        match &self.result {
            Some(Err(ScanError::Fetch(e))) if e == RATE_LIMITED => Pacing::Stop,
            Some(Err(ScanError::WaitingQueue)) => Pacing::Serial,
            _ => Pacing::Normal,
        }
    }
}

/// Skip retired pages before issuing a request. None means retire the link.
async fn fetch_listing(scanner: &Scanner, target: &ScanTarget) -> Listing {
    let started = Instant::now();
    let encounter = target.to_encounter();
    let result = if encounter.date_passed_in_season(crate::services::calendar::SEASON_START) {
        None
    } else {
        Some(scanner.fetch_seats(encounter).await)
    };
    Listing { started, result }
}

/// Polls one stored resale link: retirement of past-dated matches first, then
/// the seat fetch, the durable recording, the purchase phase and finally the
/// (best-effort) alert. Purchase comes before alerting so a slow notification
/// channel cannot cost the resale window.
async fn poll_one(
    state: &AppState,
    target: &ScanTarget,
    listing: Listing,
    is_quiet_hours: bool,
    alerts: &Dispatch,
) {
    let poll_started = listing.started;

    // A link whose match is over is removed, not polled: the product page
    // could be recycled by a later wave.
    let Some(result) = listing.result else {
        match resale::delete_one(&state.pool, &target.title, &target.date).await {
            Ok(removed) if removed => tracing::info!(
                title = %target.title,
                date = %target.date,
                link = %target.resale_link,
                "past-dated resale link removed"
            ),
            Ok(_) => {}
            Err(e) => tracing::warn!("failed to remove past-dated resale link: {e}"),
        }
        return;
    };

    let seats = match result {
        Ok(seats) => seats,
        Err(ScanError::WaitingQueue) => {
            mark_and_continue(state, target, ScanStatus::Queue).await;
            return;
        }
        Err(ScanError::Fetch(e)) => {
            tracing::warn!(link = %target.resale_link, "resale poll fetch failed: {e}");
            mark_and_continue(state, target, ScanStatus::HttpError).await;
            return;
        }
    };

    let status = if seats.is_empty() {
        ScanStatus::NoSeats
    } else {
        ScanStatus::Ok
    };

    let Some(match_id) = target.match_id else {
        // Cards outside the calendar (basket games, other events) keep their
        // link and get polled, but the resolver has no match id for them:
        // nothing to record, nothing to alert. The next discovery pass
        // re-resolves them anyway.
        tracing::debug!(
            title = %target.title,
            date = %target.date,
            "resale poll: encounter not resolved (no calendar match)"
        );
        mark_and_continue(state, target, status).await;
        return;
    };
    let Ok(event_id) = u32::try_from(match_id) else {
        tracing::warn!(match_id, "resale poll: impossible match id");
        mark_and_continue(state, target, status).await;
        return;
    };

    let fresh = match tickets::record_offers(
        &state.pool,
        i64::from(event_id),
        &target.title,
        &target.date,
        &seats,
    )
    .await
    {
        Ok(fresh) => fresh,
        Err(e) => {
            tracing::warn!("failed to record ticket offers for match {event_id}: {e}");
            mark_and_continue(state, target, status).await;
            return;
        }
    };

    // The seats this call inserted are at once the alert's and the log's
    // subject: whatever was known before is re-announced by nobody, ever.
    let fresh_seats = seats_matching(&seats, &fresh);
    for seat in &fresh_seats {
        tracing::info!(
            event_id,
            title = %target.title,
            date = %target.date,
            category = %seat.seat_info.composition.category,
            full_name = %seat.seat_info.full_name,
            price = %seat.price,
            pack_id = seat.id.pack_id,
            ticket_id = %seat.id.ticket_id,
            "resale poll: new seat on resale"
        );
    }
    tracing::debug!(
        event_id,
        title = %target.title,
        date = %target.date,
        seats = seats.len(),
        new = fresh_seats.len(),
        "bot resale poll"
    );

    if !fresh_seats.is_empty() {
        // Time-critical first: a resale window is only a few minutes wide,
        // while notifications are best-effort and may hit a slow Bot API.
        // Running the purchase phase before the alerts keeps a 504 (or any
        // slow channel) from postponing the add-to-cart until the pack is gone
        // (incident of 2026-11-19: a 120 s mirror timeout lost a duo pack).
        let purchase_started = Instant::now();
        tracing::debug!(
            event_id,
            fresh = fresh_seats.len(),
            "poll: purchase phase before alerts"
        );

        // Purchase matching (Phase 4B): decide which pending buying requests
        // the current listing serves, then let the checkout orchestrator turn
        // the plans into real add-to-cart calls (behind `CART_ENABLED`). Every
        // skip/plan reason is logged inside; a matching/checkout failure never
        // stops the poll.
        match purchases::plan_checkouts_with_fresh(&state.pool, i64::from(event_id), &seats, &fresh)
            .await
        {
            Ok(plans) if !plans.is_empty() => {
                let checkout_target = checkout::CheckoutTarget {
                    match_id: i64::from(event_id),
                    title: target.title.clone(),
                    date: target.date.clone(),
                    resale_link: target.resale_link.clone(),
                };
                if state.cart_enabled && !is_quiet_hours {
                    checkout::execute_plans(state, &checkout_target, plans, alerts).await;
                } else if is_quiet_hours {
                    tracing::info!(
                        event_id,
                        plans = plans.len(),
                        "checkout skipped (quiet hours), purchase plans logged only"
                    );
                } else {
                    tracing::info!(
                        event_id,
                        plans = plans.len(),
                        "checkout disabled (CART_ENABLED), purchase plans logged only"
                    );
                }
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("purchase matching failed for match {event_id}: {e}"),
        }
        tracing::debug!(
            event_id,
            elapsed_ms = purchase_started.elapsed().as_millis(),
            "poll: purchase phase done"
        );

        // Alerts last: they are informational, so a slow email/Telegram send
        // can no longer delay the checkout. The Bot API is also bounded by a
        // client timeout, so the worst case is seconds, not minutes.
        let alert = SeatAlert {
            opponent: target.title.clone(),
            date: target.date.clone(),
            link: target.resale_link.clone(),
            seats: fresh_seats
                .iter()
                .map(|seat| SeatBrief {
                    bloc: seat.seat_info.composition.bloc.clone(),
                    row: seat.seat_info.composition.row.clone(),
                    seat_number: seat.seat_info.composition.seat_number,
                    price: seat.price.clone(),
                    full_name: seat.seat_info.full_name.clone(),
                })
                .collect(),
        };
        alerts.seats(event_id, alert);
    }

    mark_and_continue(state, target, status).await;
    tracing::debug!(
        title = %target.title,
        date = %target.date,
        elapsed_ms = poll_started.elapsed().as_millis(),
        "poll: target done"
    );
}

/// Keeps the `fresh_keys`-matching seats in their parsed order.
///
/// # Arguments
/// * `seats` - the seats currently parsed from the resale page
/// * `fresh` - the offer keys inserted by this call (`record_offers`)
/// # Returns
/// The subset of `seats` whose `(pack_id, ticket_id)` is in `fresh`.
fn seats_matching<'a>(seats: &'a [Seat], fresh: &[OfferKey]) -> Vec<&'a Seat> {
    let keys: std::collections::HashSet<_> = fresh
        .iter()
        .map(|key| (key.pack_id, key.ticket_id.as_str()))
        .collect();
    seats
        .iter()
        .filter(|s| keys.contains(&(s.id.pack_id, s.id.ticket_id.as_str())))
        .collect()
}

/// Marks the poll outcome in `resale_links`; a failure here only logs — the
/// next tick overwrites the status anyway.
async fn mark_and_continue(state: &AppState, target: &ScanTarget, status: ScanStatus) {
    if let Err(e) = resale::mark_scanned(&state.pool, &target.title, &target.date, status).await {
        tracing::warn!("failed to mark resale link scanned: {e}");
    }
}

// ============================== TESTS ==============================

#[cfg(test)]
mod env_helpers_tests {
    use super::*;

    #[test]
    fn zero_scan_interval_falls_back_to_one_minute() {
        assert_eq!(scan_interval(0), 60);
        assert_eq!(scan_interval(1), 1);
    }

    #[test]
    fn env_flag_parses_variants() {
        let name = "OVB_TEST_ENV_FLAG_A";
        std::env::set_var(name, "1");
        assert!(env_flag(name, false));
        std::env::set_var(name, "TRUE");
        assert!(env_flag(name, false));
        std::env::set_var(name, "0");
        assert!(!env_flag(name, true));
        std::env::set_var(name, "false");
        assert!(!env_flag(name, true));
        std::env::set_var(name, " maybe ");
        // Invalid values fall back to the default.
        assert!(env_flag(name, true));
        std::env::remove_var(name);
        assert!(!env_flag(name, false));
    }

    #[test]
    fn env_u64_parses_or_falls_back_to_default() {
        let name = "OVB_TEST_ENV_U64_B";
        std::env::set_var(name, "42");
        assert_eq!(env_u64(name, 7), 42);
        std::env::set_var(name, " 60 ");
        assert_eq!(env_u64(name, 7), 60);
        std::env::set_var(name, "not-a-number");
        assert_eq!(env_u64(name, 7), 7);
        std::env::set_var(name, "-3");
        assert_eq!(env_u64(name, 7), 7);
        std::env::remove_var(name);
        assert_eq!(env_u64(name, 7), 7);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn prefetch_identity_includes_product_and_calendar_binding() {
        let old = ScanTarget {
            title: "A".into(),
            date: "B".into(),
            resale_link: "first".into(),
            match_id: None,
        };
        assert_ne!(
            old,
            ScanTarget {
                resale_link: "second".into(),
                ..old.clone()
            }
        );
        assert_ne!(
            old,
            ScanTarget {
                match_id: Some(7),
                ..old.clone()
            }
        );
    }
    #[test]
    fn concurrent_pages_keep_the_strongest_backoff() {
        let pacing = |e| {
            Listing {
                started: Instant::now(),
                result: Some(Err(e)),
            }
            .pacing()
        };
        let queue = pacing(ScanError::WaitingQueue);
        let limited = pacing(ScanError::Fetch("HTTP 429".into()));
        assert!(queue == Pacing::Serial);
        assert!(queue.max(limited) == Pacing::Stop);
        assert!(pacing(ScanError::Fetch("offline".into())) == Pacing::Normal);
    }
    use super::*;
    use calendar::{Event, MatchStatus, Team, TeamType};
    use parser::core::club::ClubType;
    use parser::core::encounter::MatchNature;
    use parser::core::seat::{SeatComposition, SeatId, SeatInfo};

    fn seat(pack_id: u64, ticket_id: &str, price: &str) -> Seat {
        Seat {
            id: SeatId {
                pack_id,
                ticket_id: ticket_id.to_string(),
            },
            seat_info: SeatInfo {
                full_name: format!("Pelouse - Rangée 1, Siège {ticket_id}"),
                composition: SeatComposition {
                    category: "Pelouse".to_string(),
                    bloc: String::new(),
                    row: "1".to_string(),
                    seat_number: pack_id,
                },
            },
            price: price.to_string(),
        }
    }

    // Builds a calendar `Team` whose id/name follow the TeamType conventions.
    fn team(team_type: TeamType) -> Team {
        Team {
            id: team_type.id().to_string(),
            name: team_type.to_string(),
            team_type,
        }
    }

    // The fresh-seat filter keeps only the seats whose ids were inserted by
    // this call, in parsed order.
    #[test]
    fn seats_matching_keeps_only_fresh_seats() {
        let seats = vec![seat(1001, "42", "45.00"), seat(1001, "43", "49.00")];
        let fresh = vec![OfferKey {
            pack_id: 1001,
            ticket_id: "43".to_string(),
        }];
        let kept = seats_matching(&seats, &fresh);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].id.ticket_id, "43");

        let mut all_fresh = vec![
            OfferKey {
                pack_id: 1001,
                ticket_id: "42".to_string(),
            },
            OfferKey {
                pack_id: 1001,
                ticket_id: "43".to_string(),
            },
        ];
        all_fresh.reverse();
        let kept = seats_matching(&seats, &all_fresh);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].id.ticket_id, "42");
        assert!(seats_matching(&seats, &[]).is_empty());
    }

    // Resolution happens once per discovery pass: known encounters map to
    // their calendar match id, anything else yields None.
    #[test]
    fn resolve_encounters_maps_or_drops_encounters() {
        let encounter_with = |title: &str, date: &str| {
            Encounter::new(
                ClubType::StadeRochelais,
                title.to_string(),
                date.to_string(),
                MatchNature::Rugby,
                None,
            )
        };
        let encounters = [
            encounter_with("AVIRON BAYONNAIS", "dimanche 8 novembre à 21h05"),
            encounter_with("CONNACHT RUGBY", "samedi 16 janvier à 18h30"),
        ];
        let event = Event {
            id: 11877,
            team: team(TeamType::StadeRochelais),
            opponent: team(TeamType::AvironBayonnais),
            kickoff: "samedi 7 novembre – dimanche 8 novembre 21h05".to_string(),
            status: MatchStatus::Scheduled,
        };

        assert_eq!(
            resolve_encounters(&encounters, &[event]),
            [Some(11877), None]
        );
    }
}
