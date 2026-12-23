//! Purchase matching: pair the seats currently offered on a match's resale
//! with the pending **buying** requests (`kind IN ('single', 'duo', 'group')`)
//! and build the checkout plans the orchestrator
//! executes with the user's stored shop credentials.
//!
//! **Progressive fill** (user-validated design): a request is a quota, not a
//! one-shot basket. The bot takes unclaimed **packs** as they appear — one or
//! several per pass, whatever kinds/categories they come in — until the
//! ordered count is reached. A resale pack is **atomic** (the billetterie
//! cannot split a 2-ticket listing), so the pack is the planning and checkout
//! unit: a pack is eligible only when every ticket of it matches the request
//! and the whole pack fits the remaining quota.
//! - `single`: any category, every ticket within the per-ticket budget, quota
//!   `quantity` spread over as many waves as needed;
//! - `duo`: exactly one atomic 2-ticket pack, both tickets from the current
//!   wave (freshness is a hard criterion), seated next to each other (same
//!   block and row, seat numbers exactly two apart: `1 & 3`, `2 & 4`),
//!   priced **per seat**. The
//!   request is a single pair (`2` seats): once claimed it is complete, a
//!   second pair is never taken;
//! - `group`: same fill logic, restricted to packs sold at the **Pelouse
//!   rate** (`15.00 €` per ticket), quota `places`. The price is the
//!   discriminator: the site's category labels are price categories
//!   (`CATÉGORIE 8` on the 2026-11-07 Bayonne resale), not the physical stand.
//!
//! Claimed seats live in `ticket_offers.claimed_by` (set by the orchestrator
//! once the add-to-cart succeeded). The matcher plans only unclaimed packs —
//! one claimed ticket takes its whole pack out of the market — and a request's
//! headroom is its quota minus its own claims, so a served pack is never
//! planned a second time, whatever the wave.
//!
//! Serving rules:
//! - Only `pending` rows in a buying kind are served; `notify` subscriptions
//!   go to the seats alerts ([`crate::services::notifications`]).
//! - **Freshness first**: the seats `record_offers` just inserted are served
//!   before older listing entries (an older pack may already be gone), and the
//!   pool is ordered deterministically (fresh, then price, then ticket id) so
//!   two identical listings always produce the same plan. For `duo` this is a
//!   hard requirement, not only an ordering hint: a pair recorded by an
//!   earlier scan is never planned (nothing re-inserts an offer, so it is
//!   permanently out of the matcher's scope).
//! - Requests are served **oldest first** (`created_at ASC`): a contested
//!   seat goes to the oldest demand.
//! - A request without stored shop credentials cannot be executed: it is
//!   skipped for the pass (logged) and stays `pending`.
//!
//! Matching decisions are logged at debug (why a request was not served) and
//! info (what was planned) — the diagnostic trail for a run that bought
//! nothing must be readable straight off `RUST_LOG=ovalbot=debug`.

use std::collections::{HashMap, HashSet};

use parser::core::seat::Seat;
use sqlx::SqlitePool;

use crate::common::error::AppError;
use crate::services::tickets::{OfferKey, TicketKind};

// ============================== TYPES ==============================

/// One pending buying request joined with its owner's shop email and its
/// claim progress, as fetched by the internal candidate query.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PurchaseCandidate {
    /// Request generation used for all conditional checkout writes.
    pub request_id: String,
    /// User who made the request (`users.id`).
    pub user_id: i64,
    /// Shop email the checkout will log in with; `None` = no credentials
    /// stored, the request cannot be served yet.
    pub shop_email: Option<String>,
    /// Buying mode (`Single` or `Group` only — the SQL filters the rest).
    pub kind: TicketKind,
    /// `Single` only: how many individual tickets are wanted in total.
    pub quantity: Option<u8>,
    /// `Single`/`Duo` only: per-ticket or per-seat budget in cents (a duo is
    /// priced per seat, like a single ticket).
    pub max_price_cents: Option<u32>,
    /// `Group` only: how many pelouse places in total.
    pub places: Option<u8>,
    /// RFC 3339 insert timestamp; requests are served oldest first.
    pub created_at: String,
    /// Seats of this match this user already got into their cart (the
    /// progressive-fill progress; `0` on a fresh request).
    pub claimed: i64,
}

/// One served request: the seats the orchestrator should add to this user's
/// shop cart. The seat list is fully owned (cloned from the parsed listing).
#[derive(Debug, Clone)]
pub struct PlanCheckout {
    /// Generation observed by the matcher before any network calls.
    pub request_id: String,
    /// User whose credentials and cart the checkout will use.
    pub user_id: i64,
    /// LNR match id the request and the seats belong to.
    pub match_id: i64,
    /// The served buying mode (drives the add-to-cart sequence shape).
    pub kind: TicketKind,
    /// The ordered total (`quantity` for Single, `places` for Group) — the
    /// checkout reports progress as `claims/total` and closes the request when
    /// the total is reached.
    pub total: u32,
    /// The seats to add, in listing order.
    pub seats: Vec<Seat>,
}

// ============================== SERVICE ==============================

/// Plans the checkouts for one match's current resale listing, without a
/// freshness hint (every seat is treated as equally old).
///
/// Thin wrapper over [`plan_checkouts_with_fresh`] for callers that only have
/// the listing.
///
/// # Errors
/// `AppError::Sqlx` on query failure.
pub async fn plan_checkouts(
    pool: &SqlitePool,
    match_id: i64,
    seats: &[Seat],
) -> Result<Vec<PlanCheckout>, AppError> {
    plan_checkouts_with_fresh(pool, match_id, seats, &[]).await
}

/// Plans the checkouts for one match's current resale listing against its
/// pending buying requests.
///
/// Trigger contract: the scan loop calls this when `record_offers` reports
/// genuinely new seats (the durable anti-spam guard). Availability is the
/// whole listing minus the seats already claimed into a user's cart
/// (`ticket_offers.claimed_by`); plans fill a request's quota in one or many
/// waves ([`claim_seat`] records each success).
///
/// # Arguments
/// * `fresh` - The seats inserted by the current wave (`record_offers`); they
///   are served first, since an older listing entry may already be gone.
///
/// # Returns
/// One [`PlanCheckout`] per served request (oldest first), plus a debug/info
/// log trail for every decision.
///
/// # Errors
/// `AppError::Sqlx` on query failure.
pub async fn plan_checkouts_with_fresh(
    pool: &SqlitePool,
    match_id: i64,
    seats: &[Seat],
    fresh: &[OfferKey],
) -> Result<Vec<PlanCheckout>, AppError> {
    crate::services::tickets::expire_unpaid(pool).await?;
    // Get all the requests from all the users ordering the oldest to the newest.
    let candidates = candidate_requests(pool, match_id).await?;
    if candidates.is_empty() {
        return Ok(Vec::new());
    }

    // A pack is atomic: one ticket already claimed takes the whole pack out of
    // the market (the site either keeps or drops the pack as a whole)
    // The idea here is to identify packed to avoid getting single tickets that
    // doesn't match the whole ticket offers.
    let claimed: HashSet<(u64, String)> = claimed_seats(pool, match_id).await?;
    let mut claimed_packs: HashSet<u64> = HashSet::new();
    for seat in seats {
        if claimed.contains(&(seat.id.pack_id, seat.id.ticket_id.clone())) {
            claimed_packs.insert(seat.id.pack_id);
        }
    }

    // All seats that are available
    let available = seats
        .iter()
        .filter(|seat| !claimed_packs.contains(&seat.id.pack_id));
    let fresh_keys = fresh
        .iter()
        .map(|key| (key.pack_id, key.ticket_id.as_str()))
        .collect();
    let mut available = Pool::new(available, &fresh_keys);
    // initiate the plan checkout
    let mut plans = Vec::new();

    for candidate in candidates {
        let (planned, reason, kind) = match candidate.kind {
            TicketKind::Single => {
                let (taken, reason) = plan_single(match_id, &candidate, &mut available);
                (taken, reason, TicketKind::Single)
            }
            TicketKind::Duo => {
                let (taken, reason) = plan_duo(match_id, &candidate, &mut available);
                (taken, reason, TicketKind::Duo)
            }
            TicketKind::Group => {
                let (taken, reason) = plan_group(match_id, &candidate, &mut available);
                (taken, reason, TicketKind::Group)
            }
            // The SQL only returns buying kinds; other kinds are logged and
            // skipped rather than trusted.
            _ => {
                tracing::debug!(
                    user_id = candidate.user_id,
                    match_id,
                    kind = candidate.kind.as_str(),
                    "purchase matching: request skipped (kind not in the buying scope)"
                );
                continue;
            }
        };
        if let Some(seats_taken) = planned {
            let mut packs: Vec<u64> = seats_taken.iter().map(|seat| seat.id.pack_id).collect();
            packs.sort_unstable();
            packs.dedup();
            tracing::info!(
                user_id = candidate.user_id,
                match_id,
                kind = kind.as_str(),
                taken = seats_taken.len(),
                claimed = candidate.claimed,
                packs = ?packs,
                "purchase matching: checkout plan"
            );
            let total = match kind {
                TicketKind::Single => u32::from(candidate.quantity.unwrap_or(0)),
                TicketKind::Duo => DUO_SEATS,
                TicketKind::Group => u32::from(candidate.places.unwrap_or(0)),
                // Unreachable: the arm above already skipped non-buying kinds.
                TicketKind::Notify => 0,
            };
            plans.push(PlanCheckout {
                request_id: candidate.request_id,
                user_id: candidate.user_id,
                match_id,
                kind,
                total,
                seats: seats_taken,
            });
        } else {
            // The reason was built by the planner itself.
            tracing::debug!(
                user_id = candidate.user_id,
                match_id,
                kind = kind.as_str(),
                "purchase matching: request skipped ({}{})",
                reason,
                progress_suffix(&candidate)
            );
        }
    }

    Ok(plans)
}

/// Appends the claim progress (`2/4 filled`) to a skip reason when the
/// request has total-progress data.
fn progress_suffix(candidate: &PurchaseCandidate) -> String {
    match (candidate.kind, candidate.quantity, candidate.places) {
        (TicketKind::Single, Some(quantity), _) => {
            format!(
                "; {}/{} filled",
                candidate.claimed.min(i64::from(quantity)),
                quantity
            )
        }
        (TicketKind::Duo, _, _) => format!(
            "; {}/{} filled",
            candidate.claimed.min(i64::from(DUO_SEATS)),
            DUO_SEATS
        ),
        (TicketKind::Group, _, Some(places)) => format!(
            "; {}/{} filled",
            candidate.claimed.min(i64::from(places)),
            places
        ),
        _ => String::new(),
    }
}

// ============================== PLANNERS ==============================

/// Immutable listing data shared by all requests in this wave.
struct Offer<'a> {
    seat: &'a Seat,
    fresh: bool,
    cents: Option<u32>,
}

/// Duo eligibility in diagnostic priority order.
enum Pair {
    WrongSize,
    Stale,
    Separated,
    Adjacent,
}

/// One resale pack inside the availability pool: the atomic purchase unit.
struct PackRef {
    /// Pack identity on the site.
    pack_id: u64,
    /// Indices into the pool, in listing order.
    indices: Vec<usize>,
    pair: Pair,
    pelouse: bool,
    cheapest: Option<u32>,
}

/// Only packs are removed; indices into the original sorted listing stay valid.
struct Pool<'a> {
    offers: Vec<Offer<'a>>,
    packs: Vec<PackRef>,
    cheapest: Option<u32>,
}

impl<'a> Pool<'a> {
    /// Rank tickets once, then group them by first appearance, even when
    /// different prices or freshness split a pack across the listing.
    fn new(seats: impl IntoIterator<Item = &'a Seat>, fresh: &HashSet<(u64, &str)>) -> Self {
        let mut offers: Vec<_> = seats
            .into_iter()
            .map(|seat| Offer {
                seat,
                fresh: fresh.contains(&(seat.id.pack_id, seat.id.ticket_id.as_str())),
                cents: parse_price_cents(&seat.price),
            })
            .collect();
        offers.sort_by_key(|o| {
            (
                !o.fresh,
                o.cents.unwrap_or(u32::MAX),
                o.seat.id.ticket_id.as_str(),
                o.seat.id.pack_id,
            )
        });
        let mut packs = Vec::new();
        let mut positions = HashMap::new();
        for (i, offer) in offers.iter().enumerate() {
            let pack_id = offer.seat.id.pack_id;
            let pos = *positions.entry(pack_id).or_insert_with(|| {
                packs.push(PackRef {
                    pack_id,
                    indices: Vec::new(),
                    pair: Pair::WrongSize,
                    pelouse: true,
                    cheapest: None,
                });
                packs.len() - 1
            });
            let pack = &mut packs[pos];
            pack.indices.push(i);
            pack.pelouse &= is_pelouse(offer.cents);
            if let Some(price) = offer.cents {
                pack.cheapest = Some(pack.cheapest.unwrap_or(price).min(price));
            }
        }
        for pack in &mut packs {
            if let [a, b] = pack.indices.as_slice() {
                let (left, right) = (&offers[*a], &offers[*b]);
                pack.pair = if !left.fresh || !right.fresh {
                    Pair::Stale
                } else if !is_duo_pair(left.seat, right.seat) {
                    Pair::Separated
                } else {
                    Pair::Adjacent
                };
            }
        }
        let cheapest = packs.iter().filter_map(|p| p.cheapest).min();
        Self {
            offers,
            packs,
            cheapest,
        }
    }

    /// Evict whole packs by their first ticket. Keep the caller's ticket order.
    fn take(&mut self, indices: Vec<usize>) -> Vec<Seat> {
        self.packs.retain(|p| !indices.contains(&p.indices[0]));
        self.cheapest = self.packs.iter().filter_map(|p| p.cheapest).min();
        indices
            .into_iter()
            .map(|i| self.offers[i].seat.clone())
            .collect()
    }
}

/// Serves a `single` request: whole packs whose every ticket is within the
/// per-ticket budget, up to the remaining quota (`quantity` minus what the
/// user already claimed). A pack larger than the remaining quota is skipped
/// (the billetterie cannot split it).
fn plan_single(
    match_id: i64,
    candidate: &PurchaseCandidate,
    available: &mut Pool<'_>,
) -> (Option<Vec<Seat>>, String) {
    let quantity = candidate.quantity.map(u32::from).unwrap_or(0);
    let Some(max) = candidate.max_price_cents else {
        return (
            None,
            "malformed single payload (quantity or budget missing)".to_string(),
        );
    };
    if quantity == 0 {
        return (
            None,
            "malformed single payload (quantity or budget missing)".to_string(),
        );
    }
    let remaining = compute_remaining(quantity, candidate.claimed, match_id, candidate.user_id);
    if remaining == 0 {
        return (
            None,
            "order already complete, waiting for the orchestrator's status update".to_string(),
        );
    }
    if candidate.shop_email.is_none() {
        return (None, "no shop credentials stored".to_string());
    }

    // Preserve descending ticket order when returning Single and Group plans.
    let quota = remaining as usize;
    let mut take: Vec<usize> = Vec::new();
    let mut above_max_packs = 0u32;
    let mut oversized_packs = 0u32;
    for pack in &available.packs {
        if take.len() >= quota {
            break;
        }
        if pack.indices.len() > quota - take.len() {
            oversized_packs += 1;
            continue;
        }
        let mut eligible = true;
        for &index in &pack.indices {
            match available.offers[index].cents {
                Some(cents) if cents <= max => {}
                Some(_) => {
                    eligible = false;
                    above_max_packs += 1;
                    break;
                }
                None => {
                    eligible = false;
                    tracing::debug!(
                        user_id = candidate.user_id,
                        match_id,
                        pack_id = pack.pack_id,
                        price = %available.offers[index].seat.price,
                        "purchase matching: seat price not parsable, pack skipped"
                    );
                    break;
                }
            }
        }
        if eligible {
            take.extend(pack.indices.iter().copied());
        }
    }
    if take.is_empty() {
        let cheapest = available.cheapest.unwrap_or(max);
        return (
            None,
            format!(
                "no unclaimed pack within budget (max {}, {} pack(s) priced above it, \
                 {} pack(s) larger than the remaining {} seat(s), cheapest on resale {})",
                format_cents(max),
                above_max_packs,
                oversized_packs,
                remaining,
                format_cents(cheapest)
            ),
        );
    }

    take.sort_unstable_by(|a, b| b.cmp(a));
    (Some(available.take(take)), String::new())
}

/// Serves a `group` request: packs sold at the **Pelouse rate** only, up to
/// the remaining quota (`places` minus what the user already claimed). A
/// pelouse place is identified solely by its unit price (`15.00 €`), not by
/// the category label. A pack larger than the remaining quota is skipped
/// (the billetterie cannot split it).
fn plan_group(
    match_id: i64,
    candidate: &PurchaseCandidate,
    available: &mut Pool<'_>,
) -> (Option<Vec<Seat>>, String) {
    let places = candidate.places.map(u32::from).unwrap_or(0);
    if places < 2 {
        return (None, "malformed group payload (places missing)".to_string());
    }
    let remaining = compute_remaining(places, candidate.claimed, match_id, candidate.user_id);
    if remaining == 0 {
        return (
            None,
            "order already complete, waiting for the orchestrator's status update".to_string(),
        );
    }
    if candidate.shop_email.is_none() {
        return (None, "no shop credentials stored".to_string());
    }

    // Whole pelouse-priced packs only, capped at the remaining quota;
    // eviction keeps the pool ordered for the next request.
    let quota = remaining as usize;
    let mut take: Vec<usize> = Vec::new();
    let mut oversized_packs = 0u32;
    let mut other_price_packs = 0u32;
    for pack in &available.packs {
        if take.len() >= quota {
            break;
        }
        if pack.indices.len() > quota - take.len() {
            oversized_packs += 1;
            continue;
        }
        if pack.pelouse {
            take.extend(pack.indices.iter().copied());
        } else {
            other_price_packs += 1;
        }
    }
    if take.is_empty() {
        let mut reason = format!(
            "no unclaimed pack at the Pelouse rate ({}; need {remaining} more)",
            format_cents(PELOUSE_PRICE_CENTS)
        );
        if oversized_packs > 0 {
            reason.push_str(&format!(
                ", {oversized_packs} pack(s) larger than the remaining quota"
            ));
        }
        if other_price_packs > 0 {
            reason.push_str(&format!(", {other_price_packs} pack(s) at another price"));
        }
        return (None, reason);
    }

    take.sort_unstable_by(|a, b| b.cmp(a));
    (Some(available.take(take)), String::new())
}

/// Serves a `duo` request: exactly one resale pack of two tickets, both from
/// the **current wave** (`fresh`), within the **per-seat** budget, seated next
/// to each other (same block and row, seat numbers two apart).
///
/// A resale pack is atomic, so the pair is bought whole and only once: the
/// request is complete after those two seats. Packs of another size, pairs
/// whose tickets were recorded by an earlier scan, non-adjacent pairs and
/// pairs above the per-seat budget are skipped with a counted diagnostic.
///
/// # Arguments
/// * `available` — the unclaimed seats of the listing, in serving order
///
/// # Returns
/// The two seats of the chosen pack, or `None` with the skip reason when
/// nothing was planned.
fn plan_duo(
    match_id: i64,
    candidate: &PurchaseCandidate,
    available: &mut Pool<'_>,
) -> (Option<Vec<Seat>>, String) {
    let Some(max) = candidate.max_price_cents.filter(|cents| *cents > 0) else {
        return (None, "malformed duo payload (budget missing)".to_string());
    };
    let total = DUO_SEATS;
    let remaining = compute_remaining(total, candidate.claimed, match_id, candidate.user_id);
    if remaining == 0 {
        return (
            None,
            "order already complete, waiting for the orchestrator's status update".to_string(),
        );
    }
    if candidate.shop_email.is_none() {
        return (None, "no shop credentials stored".to_string());
    }
    if remaining < total {
        return (
            None,
            format!(
                "{}/{} seat(s) already claimed, a duo pack cannot be split",
                candidate.claimed, total
            ),
        );
    }

    let mut not_a_pair = 0u32;
    let mut not_fresh = 0u32;
    let mut not_adjacent = 0u32;
    let mut above_max_pairs = 0u32;
    let mut pick: Option<Vec<usize>> = None;

    for pack in &available.packs {
        match pack.pair {
            Pair::WrongSize => {
                not_a_pair += 1;
                continue;
            }
            Pair::Stale => {
                not_fresh += 1;
                continue;
            }
            Pair::Separated => {
                not_adjacent += 1;
                continue;
            }
            Pair::Adjacent => {}
        }
        let mut eligible = true;
        for &index in &pack.indices {
            let offer = &available.offers[index];
            match offer.cents {
                Some(cents) if cents <= max => {}
                Some(_) => {
                    eligible = false;
                    above_max_pairs += 1;
                    break;
                }
                None => {
                    eligible = false;
                    tracing::debug!(
                        user_id = candidate.user_id,
                        match_id,
                        pack_id = pack.pack_id,
                        price = %offer.seat.price,
                        "purchase matching: seat price not parsable, duo pack skipped"
                    );
                    break;
                }
            }
        }
        if eligible {
            pick = Some(pack.indices.clone());
            break;
        }
    }

    // Evaluate the reasons where there is no pick for duo user's request
    let Some(indices) = pick else {
        let mut reason = format!(
            "no valid fresh duo pack ({} pack(s) not a pair, {} pair(s) not fresh, \
             {} pair(s) with non-adjacent seats, {} pair(s) above budget {})",
            not_a_pair,
            not_fresh,
            not_adjacent,
            above_max_pairs,
            format_cents(max)
        );
        if let Some(cheapest) = available.cheapest {
            reason.push_str(&format!(
                ", cheapest seat on resale {}",
                format_cents(cheapest)
            ));
        }
        return (None, reason);
    };

    (Some(available.take(indices)), String::new())
}

/// Whether two seats of the same pack are adjacent places: same block, same
/// row and two known seat numbers exactly two apart, in either order.
fn is_duo_pair(left: &Seat, right: &Seat) -> bool {
    let left_seat = &left.seat_info.composition;
    let right_seat = &right.seat_info.composition;
    left_seat.seat_number > 0
        && right_seat.seat_number > 0
        && !left_seat.bloc.trim().is_empty()
        && !left_seat.row.trim().is_empty()
        && left_seat.bloc == right_seat.bloc
        && left_seat.row == right_seat.row
        && left_seat.seat_number.abs_diff(right_seat.seat_number) == 2
}

/// The user's remaining quota for this pass (never negative: claims cannot
/// exceed the ordered count, but a stale DB state stays defensive).
fn compute_remaining(quota: u32, claimed: i64, match_id: i64, user_id: i64) -> u32 {
    let remaining = quota.saturating_sub(claimed.max(0) as u32);
    if claimed > i64::from(quota) {
        // Over-claim (should not happen): keep serving nothing and surface it.
        tracing::warn!(
            user_id,
            match_id,
            claimed,
            "purchase matching: claims exceed the ordered quota"
        );
    }
    remaining
}

// ============================== CLAIMS ==============================

/// Counts how many of the match's seats a user already got into their cart —
/// the checkout's completion check (`claims >= total` closes the request).
///
/// # Errors
/// `AppError::Sqlx` on query failure.
pub async fn claimed_count(
    pool: &SqlitePool,
    match_id: i64,
    user_id: i64,
) -> Result<i64, AppError> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM current_ticket_claims WHERE match_id = ? AND claimed_by = ? \
         AND (expires_at IS NULL OR expires_at > unixepoch())",
    )
    .bind(match_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

/// Marks a seat as claimed into a user's cart — the orchestrator calls this
/// right after a successful add-to-cart.
///
/// Atomically wins-loses against a concurrent claim: the call returning
/// `false` means another user's cart already holds the seat between the plan
/// and the checkout (the site arbitrates the same way: a later add fails).
///
/// # Returns
/// `true` when this call won the claim, `false` when the seat was already
/// claimed (by anyone, including a repeated call) or was never recorded in
/// `ticket_offers`.
///
/// # Errors
/// `AppError::Sqlx` on query failure.
pub async fn claim_seat(
    pool: &SqlitePool,
    match_id: i64,
    pack_id: u64,
    ticket_id: &str,
    user_id: i64,
) -> Result<bool, AppError> {
    claim_pack(
        pool,
        match_id,
        pack_id,
        &[ticket_id.to_owned()],
        user_id,
        None,
        None,
    )
    .await
}

/// Give every seat of one successful add the same confirmation ID and deadline.
pub(super) async fn claim_pack(
    pool: &SqlitePool,
    match_id: i64,
    pack_id: u64,
    tickets: &[String],
    user_id: i64,
    generation: Option<&str>,
    wave: Option<&super::outbox::Wave<'_>>,
) -> Result<bool, AppError> {
    let id = hex::encode(rand::random::<[u8; 16]>());
    let expires = time::OffsetDateTime::now_utc().unix_timestamp() + 20 * 60;
    let mut tx = pool.begin().await?;
    for ticket in tickets {
        let changed = sqlx::query(
            "UPDATE ticket_offers SET claimed_by = ?, reservation_id = ?, expires_at = ?, \
             claim_request_id=(SELECT request_id FROM ticket_requests WHERE user_id=? AND match_id=?) \
             WHERE match_id = ? AND pack_id = ? AND ticket_id = ? AND claimed_by IS NULL \
             AND (? IS NULL OR EXISTS (SELECT 1 FROM ticket_requests r WHERE r.request_id=? \
                 AND r.match_id=ticket_offers.match_id AND r.user_id=? AND r.status='pending'))",
        )
        .bind(user_id)
        .bind(&id)
        .bind(expires)
        .bind(user_id)
        .bind(match_id)
        .bind(match_id)
        .bind(pack_id as i64)
        .bind(ticket)
        .bind(generation)
        .bind(generation)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        if changed.rows_affected() != 1 {
            tx.rollback().await?;
            return Ok(false);
        }
    }
    if let Some(wave) = wave {
        wave.enqueue(&mut tx, &id).await?;
    }
    tx.commit().await?;
    Ok(!tickets.is_empty())
}

// ============================== SQL ==============================

/// Fetches the match's pending buying requests, oldest first, joining the
/// owner's shop email and the per-request claim count.
///
/// The kind filter is SQL-side (`kind IN ('single', 'duo', 'group')`): the
/// alert subscriptions (`notify`) never reach the matcher.
///
/// # Errors
/// `AppError::Sqlx` on query failure.
async fn candidate_requests(
    pool: &SqlitePool,
    match_id: i64,
) -> Result<Vec<PurchaseCandidate>, AppError> {
    let rows = sqlx::query_as::<_, PurchaseCandidate>(
        "SELECT tr.request_id, tr.user_id, u.shop_email, tr.kind, tr.quantity, tr.max_price_cents, \
             tr.places, tr.created_at, \
             (SELECT COUNT(*) FROM current_ticket_claims t \
              WHERE t.match_id = tr.match_id AND t.claimed_by = tr.user_id) AS claimed \
         FROM ticket_requests tr \
         JOIN users u ON u.id = tr.user_id \
         WHERE tr.match_id = ? AND tr.status = 'pending' \
               AND tr.kind IN ('single', 'duo', 'group') \
         ORDER BY tr.created_at ASC, tr.user_id ASC",
    )
    .bind(match_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// The `(pack_id, ticket_id)` pairs of the match's seats already claimed into
/// someone's cart.
///
/// # Errors
/// `AppError::Sqlx` on query failure.
async fn claimed_seats(
    pool: &SqlitePool,
    match_id: i64,
) -> Result<HashSet<(u64, String)>, AppError> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT pack_id, ticket_id FROM ticket_offers \
         WHERE match_id = ? AND claimed_by IS NOT NULL",
    )
    .bind(match_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(pack_id, ticket_id)| (pack_id as u64, ticket_id))
        .collect())
}

// ============================== HELPERS ==============================

/// Unit price of a Pelouse place, in cents: the site's flat pelouse rate
/// (`15.00 €`). Group requests are matched on this exact price.
const PELOUSE_PRICE_CENTS: u32 = 1_500;

/// Seats in a duo request: exactly one resale pack of two tickets.
const DUO_SEATS: u32 = 2;

/// Whether the seat is a Pelouse place, identified **solely by its unit
/// price** (`15.00 €`). The category/tribune labels are not used: `category`
/// is a price category (`CATÉGORIE 8` on the live 2026-11-07 Bayonne page),
/// and the physical "Tribune PELOUSE" text is not a stable classifier.
fn is_pelouse(cents: Option<u32>) -> bool {
    cents == Some(PELOUSE_PRICE_CENTS)
}

/// Render exact cents into a diagnostic without allocating a temporary string.
fn format_cents(cents: u32) -> impl std::fmt::Display {
    std::fmt::from_fn(move |f| write!(f, "{}.{:02} €", cents / 100, cents % 100))
}

// ============================== PRICE PARSING ==============================

/// Parses a resale price string into whole cents.
///
/// Tolerates the shapes the site prints (`"49.00"`, `"59"`, `"1 240,50 €"`,
/// spaces / non-breaking spaces in thousands separators). Rejects ambiguous
/// formats instead of stripping signs, labels or extra decimals. A price that
/// parses to `0` cents is treated as un-parsable (a free seat is a page
/// anomaly, not a real offer).
///
/// # Returns
/// Price in cents, or `None` when no price can be extracted.
pub fn parse_price_cents(raw: &str) -> Option<u32> {
    let raw = raw.trim();
    let amount = raw.strip_suffix('€').unwrap_or(raw).trim_end();
    let (integer, fraction) = match amount.split_once([',', '.']) {
        Some((whole, decimals))
            if (1..=2).contains(&decimals.len())
                && decimals.bytes().all(|b| b.is_ascii_digit()) =>
        {
            (
                whole,
                decimals.parse::<u32>().ok()? * if decimals.len() == 1 { 10 } else { 1 },
            )
        }
        Some(_) => return None,
        None => (amount, 0),
    };
    let mut groups = integer.split([' ', '\u{a0}', '\u{202f}']).peekable();
    let first = groups.next()?;
    if !first.bytes().all(|b| b.is_ascii_digit()) || (groups.peek().is_some() && first.len() > 3) {
        return None;
    }
    let mut whole = first.parse::<u32>().ok()?;
    for group in groups {
        if group.len() != 3 || !group.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        whole = whole.checked_mul(1000)?.checked_add(group.parse().ok()?)?;
    }
    let cents = whole.checked_mul(100)?.checked_add(fraction)?;
    (cents > 0).then_some(cents)
}

// ============================== TESTS ==============================

#[cfg(test)]
mod tests {
    use super::*;
    use parser::core::seat::{SeatComposition, SeatId, SeatInfo};
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Count tickets still assignable after whole-pack eviction.
    fn remaining(pool: &Pool<'_>) -> usize {
        pool.packs.iter().map(|p| p.indices.len()).sum()
    }

    /// Check the cached Pelouse rule against a raw listing price.
    fn pelouse_seat(seat: &Seat) -> bool {
        is_pelouse(parse_price_cents(&seat.price))
    }

    #[test]
    fn interleaved_pack_updates_the_minimum_and_preserves_ticket_order() {
        let a = seat_at(1, "a", "15", "N", "A", 2);
        let b = seat_at(2, "b", "20", "N", "A", 3);
        let c = seat_at(1, "c", "25", "N", "A", 4);
        let mut pool = Pool::new([&c, &b, &a], &fresh_of(&[&a, &b, &c]));
        assert_eq!(pool.cheapest, Some(1500));
        assert_eq!(pool.packs[0].indices, [0, 2]);
        assert!(!pool.packs[0].pelouse);
        let (pair, _) = plan_duo(42, &duo_candidate(2500, true, 0), &mut pool);
        let pair = pair.unwrap();
        assert_eq!(
            [pair[0].id.ticket_id.as_str(), pair[1].id.ticket_id.as_str()],
            ["a", "c"]
        );
        assert_eq!(pool.cheapest, Some(2000));
        let (_, why) = plan_single(42, &single_candidate(1, 1500, true, 0), &mut pool);
        assert!(why.contains("cheapest on resale 20.00 €"), "{why}");
        let (last, _) = plan_single(42, &single_candidate(1, 2000, true, 0), &mut pool);
        assert_eq!(last.unwrap()[0].id.ticket_id, "b");
        assert_eq!(pool.cheapest, None);
    }

    /// Monotonic pack ids so each [`seat`] call mints its own 1-ticket pack.
    static NEXT_PACK: AtomicU64 = AtomicU64::new(1);

    /// Builds a resale seat in its own 1-ticket pack (resale packs are atomic,
    /// so independent test seats must not share a pack).
    fn seat(price: &str, category: &str) -> Seat {
        let pack_id = NEXT_PACK.fetch_add(1, Ordering::Relaxed);
        seat_in(pack_id, &format!("t{pack_id}"), price, category)
    }

    /// Builds a resale seat inside an explicit pack (pack id + ticket id).
    fn seat_in(pack_id: u64, ticket_id: &str, price: &str, category: &str) -> Seat {
        Seat {
            id: SeatId {
                pack_id,
                ticket_id: ticket_id.to_string(),
            },
            seat_info: SeatInfo {
                full_name: format!("{category} Place 12"),
                composition: SeatComposition {
                    category: category.to_string(),
                    bloc: "NORD".to_string(),
                    row: "U".to_string(),
                    seat_number: 12,
                },
            },
            price: price.to_string(),
        }
    }

    /// Builds a resale seat at an explicit position (duo adjacency tests need
    /// the block/row/seat number).
    fn seat_at(
        pack_id: u64,
        ticket_id: &str,
        price: &str,
        bloc: &str,
        row: &str,
        seat_number: u64,
    ) -> Seat {
        Seat {
            id: SeatId {
                pack_id,
                ticket_id: ticket_id.to_string(),
            },
            seat_info: SeatInfo {
                full_name: format!("{bloc} • Rang {row} • Siège {seat_number}"),
                composition: SeatComposition {
                    category: "CATÉGORIE 3".to_string(),
                    bloc: bloc.to_string(),
                    row: row.to_string(),
                    seat_number,
                },
            },
            price: price.to_string(),
        }
    }

    /// The `(pack_id, ticket_id)` freshness set of a wave.
    fn fresh_of<'a>(seats: &[&'a Seat]) -> HashSet<(u64, &'a str)> {
        seats
            .iter()
            .map(|seat| (seat.id.pack_id, seat.id.ticket_id.as_str()))
            .collect()
    }

    fn single_candidate(
        quantity: u8,
        max_price_cents: u32,
        credentials: bool,
        claimed: i64,
    ) -> PurchaseCandidate {
        PurchaseCandidate {
            request_id: String::new(),
            user_id: 1,
            shop_email: credentials.then(|| "shop@example.com".to_string()),
            kind: TicketKind::Single,
            quantity: Some(quantity),
            max_price_cents: Some(max_price_cents),
            places: None,
            created_at: String::new(),
            claimed,
        }
    }

    fn group_candidate(places: u8, credentials: bool, claimed: i64) -> PurchaseCandidate {
        PurchaseCandidate {
            request_id: String::new(),
            user_id: 1,
            shop_email: credentials.then(|| "shop@example.com".to_string()),
            kind: TicketKind::Group,
            quantity: None,
            max_price_cents: None,
            places: Some(places),
            created_at: String::new(),
            claimed,
        }
    }

    fn duo_candidate(max_price_cents: u32, credentials: bool, claimed: i64) -> PurchaseCandidate {
        PurchaseCandidate {
            request_id: String::new(),
            user_id: 1,
            shop_email: credentials.then(|| "shop@example.com".to_string()),
            kind: TicketKind::Duo,
            quantity: None,
            max_price_cents: Some(max_price_cents),
            places: None,
            created_at: String::new(),
            claimed,
        }
    }

    // The matcher order is freshness first, then price, then ticket id: a
    // current-wave seat is never shadowed by an older listing entry.
    #[test]
    fn sort_available_puts_fresh_seats_first() {
        let old_cheap = seat("39.00", "CATÉGORIE 3");
        let fresh_pricey = seat("49.00", "CATÉGORIE 3");
        let fresh_cheap = seat("45.00", "CATÉGORIE 3");
        let available = vec![&old_cheap, &fresh_pricey, &fresh_cheap];
        let fresh = fresh_of(&[&fresh_pricey, &fresh_cheap]);

        let available = Pool::new(available, &fresh);

        let ids: Vec<&str> = available
            .offers
            .iter()
            .map(|offer| offer.seat.id.ticket_id.as_str())
            .collect();
        assert_eq!(
            ids,
            vec![
                fresh_cheap.id.ticket_id.as_str(),
                fresh_pricey.id.ticket_id.as_str(),
                old_cheap.id.ticket_id.as_str()
            ]
        );
    }

    // Without a freshness hint the order is still deterministic: cheapest
    // first, then ticket id.
    #[test]
    fn sort_available_is_deterministic() {
        let cheap = seat("40.00", "CATÉGORIE 3");
        let pricey = seat("49.00", "CATÉGORIE 3");
        let forward = vec![&cheap, &pricey];
        let backward = vec![&pricey, &cheap];

        let forward = Pool::new(forward, &HashSet::new());
        let backward = Pool::new(backward, &HashSet::new());

        assert_eq!(forward.offers[0].seat.id.ticket_id, cheap.id.ticket_id);
        assert_eq!(backward.offers[0].seat.id.ticket_id, cheap.id.ticket_id);
    }

    // Common integer / decimal price shapes all land on the expected cents.
    #[test]
    fn parses_the_sites_price_shapes() {
        assert_eq!(parse_price_cents("49.00"), Some(4900));
        assert_eq!(parse_price_cents("49"), Some(4900));
        assert_eq!(parse_price_cents("59,50"), Some(5950));
        assert_eq!(parse_price_cents("49.00 €"), Some(4900));
        assert_eq!(parse_price_cents("1 240,50 €"), Some(124_050));
        assert_eq!(parse_price_cents("1\u{202f}240,5 €"), Some(124_050));
    }

    // Junk / zero prices are rejected (parse failure, not "free seat").
    #[test]
    fn rejects_unparsable_prices() {
        for bad in [
            "",
            "gratuit",
            "0",
            "0.00",
            "€",
            "-15.00",
            "49.999",
            "abc15xyz",
            "1 24",
            "1.2.3",
            "49.",
            "4294967296.50",
            "42949673.01",
        ] {
            assert_eq!(parse_price_cents(bad), None, "{bad:?} should not parse");
        }
    }

    // Pelouse detection is price-based: only the 15.00 € unit price matters,
    // whatever the category/tribune labels say.
    #[test]
    fn pelouse_detection_is_price_based() {
        // The live 2026-11-07 shape: physically PELOUSE, labelled CATÉGORIE 8.
        assert!(pelouse_seat(&seat("15.00", "CATÉGORIE 8")));
        assert!(pelouse_seat(&seat("15", "PELOUSE")));
        assert!(pelouse_seat(&seat("15,00", "")));
        assert!(!pelouse_seat(&seat("14.99", "PELOUSE")));
        assert!(!pelouse_seat(&seat("16.00", "PELOUSE")));
        assert!(!pelouse_seat(&seat("33.00", "PELOUSE")));
        assert!(!pelouse_seat(&seat("", "PELOUSE")));
    }

    // The log price renderer keeps two decimals.
    #[test]
    fn format_cents_renders_two_decimals() {
        assert_eq!(format_cents(4900).to_string(), "49.00 €");
        assert_eq!(format_cents(124_050).to_string(), "1240.50 €");
        assert_eq!(format_cents(u32::MAX).to_string(), "42949672.95 €");
    }

    // A single request takes what's available, capped at the remaining quota.
    #[test]
    fn plan_single_caps_at_the_remaining_quota() {
        let s1 = seat("40.00", "CATÉGORIE 3");
        let s2 = seat("45.00", "CATÉGORIE 2");
        let mut available = Pool::new([&s1, &s2], &HashSet::new());

        // Quota 4, already claimed 3 → only 1 more seat is taken.
        let (taken, reason) = plan_single(42, &single_candidate(4, 5000, true, 3), &mut available);
        assert!(reason.is_empty(), "{reason}");
        assert_eq!(taken.unwrap().len(), 1);
        assert_eq!(remaining(&available), 1);

        // The fully-claimed variant refuses instead.
        let (taken, reason) = plan_single(42, &single_candidate(4, 5000, true, 4), &mut available);
        assert!(taken.is_none());
        assert!(reason.contains("order already complete"), "{reason}");
    }

    // A group request works like Single: whatever pelouse is available, up
    // to the remaining quota — no "N at once" gate anymore.
    #[test]
    fn plan_group_takes_the_pelouse_available() {
        let candidate = group_candidate(4, true, 0);

        // One pelouse (live CATÉGORIE 8 label) for a 4-place request → 1 planned.
        let only = seat("15.00", "CATÉGORIE 8");
        let mut one_pelouse = Pool::new([&only], &HashSet::new());
        let (taken, reason) = plan_group(42, &candidate, &mut one_pelouse);
        assert!(reason.is_empty(), "{reason}");
        assert_eq!(taken.unwrap().len(), 1);

        // Two pelouse-priced seats among a cat seat → those two planned.
        let pelouse1 = seat("15.00", "CATÉGORIE 8");
        let pelouse2 = seat("15.00", "PELOUSE");
        let cat = seat("45.00", "CATÉGORIE 2");
        let mut listing = Pool::new([&pelouse1, &cat, &pelouse2], &HashSet::new());
        let (taken, reason) = plan_group(42, &candidate, &mut listing);
        assert!(reason.is_empty(), "{reason}");
        let taken = taken.unwrap();
        assert_eq!(taken.len(), 2);
        assert!(taken.iter().all(pelouse_seat));

        // Remaining quota respected: 2/4 filled, 1 pelouse left → 1 seat.
        let mut late = Pool::new([&pelouse1], &HashSet::new());
        let (taken, reason) = plan_group(42, &group_candidate(4, true, 2), &mut late);
        assert!(reason.is_empty(), "{reason}");
        assert_eq!(taken.unwrap().len(), 1);
    }

    // A pack is atomic: a 2-ticket pack cannot serve a 1-seat quota.
    #[test]
    fn plan_single_skips_a_pack_larger_than_the_quota() {
        let duo_a = seat_in(900, "a", "40.00", "CATÉGORIE 3");
        let duo_b = seat_in(900, "b", "40.00", "CATÉGORIE 3");
        let mut available = Pool::new([&duo_a, &duo_b], &HashSet::new());
        let (taken, reason) = plan_single(42, &single_candidate(1, 5000, true, 0), &mut available);
        assert!(taken.is_none());
        assert!(
            reason.contains("1 pack(s) larger than the remaining 1 seat(s)"),
            "{reason}"
        );
        assert_eq!(remaining(&available), 2, "the pack stays on the market");
    }

    // When the quota covers the whole pack, every ticket of it is planned at
    // once (the checkout will send one add-to-cart POST for the pack).
    #[test]
    fn plan_single_takes_a_whole_pack_within_the_quota() {
        let duo_a = seat_in(901, "a", "40.00", "CATÉGORIE 3");
        let duo_b = seat_in(901, "b", "40.00", "CATÉGORIE 3");
        let mut available = Pool::new([&duo_a, &duo_b], &HashSet::new());
        let (taken, reason) = plan_single(42, &single_candidate(2, 5000, true, 0), &mut available);
        assert!(reason.is_empty(), "{reason}");
        let taken = taken.unwrap();
        assert_eq!(taken.len(), 2);
        assert!(taken.iter().all(|s| s.id.pack_id == 901));
        assert!(available.packs.is_empty());
    }

    // A Pelouse duo is one purchase unit: a 4-place group takes both tickets.
    #[test]
    fn plan_group_takes_a_whole_pelouse_pack() {
        let duo_a = seat_in(902, "a", "15.00", "Pelouse");
        let duo_b = seat_in(902, "b", "15.00", "Pelouse");
        let mut available = Pool::new([&duo_a, &duo_b], &HashSet::new());
        let (taken, reason) = plan_group(42, &group_candidate(4, true, 0), &mut available);
        assert!(reason.is_empty(), "{reason}");
        let taken = taken.unwrap();
        assert_eq!(taken.len(), 2);
        assert!(taken.iter().all(|s| s.id.pack_id == 902));
    }

    // A pelouse pack bigger than the remaining quota is skipped, not split.
    #[test]
    fn plan_group_skips_a_pack_that_does_not_fit() {
        let trio = [
            seat_in(903, "a", "15.00", "Pelouse"),
            seat_in(903, "b", "15.00", "Pelouse"),
            seat_in(903, "c", "15.00", "Pelouse"),
        ];
        let mut available = Pool::new(trio.iter(), &HashSet::new());
        // 3/4 filled: 1 place left, a 3-ticket pack does not fit.
        let (taken, reason) = plan_group(42, &group_candidate(4, true, 3), &mut available);
        assert!(taken.is_none());
        assert!(
            reason.contains("1 pack(s) larger than the remaining quota"),
            "{reason}"
        );
    }

    // A mixed-price pack cannot serve a group: the billetterie sells it whole,
    // and not every ticket is at the pelouse rate.
    #[test]
    fn plan_group_ignores_a_mixed_pack() {
        let pelouse = seat_in(904, "a", "15.00", "CATÉGORIE 8");
        let cat = seat_in(904, "b", "45.00", "CATÉGORIE 2");
        let mut available = Pool::new([&pelouse, &cat], &HashSet::new());
        let (taken, reason) = plan_group(42, &group_candidate(4, true, 0), &mut available);
        assert!(taken.is_none());
        assert!(
            reason.contains("no unclaimed pack at the Pelouse rate"),
            "{reason}"
        );
    }

    // The price is the only pelouse criterion: a seat labelled PELOUSE at
    // another price is not a pelouse place.
    #[test]
    fn plan_group_ignores_a_pelouse_labelled_pack_at_another_price() {
        let mislabelled = seat("49.00", "PELOUSE");
        let mut available = Pool::new([&mislabelled], &HashSet::new());
        let (taken, reason) = plan_group(42, &group_candidate(4, true, 0), &mut available);
        assert!(taken.is_none());
        assert!(
            reason.contains("no unclaimed pack at the Pelouse rate"),
            "{reason}"
        );
        assert!(
            reason.contains("1 pack(s) at another price"),
            "the diagnostic must name the rejected pack: {reason}"
        );
    }

    // A fresh 2-ticket pack whose seats share the parity (19/21, same row) is
    // a duo and is taken whole.
    #[test]
    fn plan_duo_takes_a_fresh_adjacent_pair() {
        let a = seat_at(910, "a", "49.00", "SUD", "I", 19);
        let b = seat_at(910, "b", "49.00", "SUD", "I", 21);
        let fresh = fresh_of(&[&a, &b]);
        let mut available = Pool::new([&a, &b], &fresh);

        let (taken, reason) = plan_duo(42, &duo_candidate(4900, true, 0), &mut available);

        assert!(reason.is_empty(), "{reason}");
        let taken = taken.unwrap();
        assert_eq!(taken.len(), 2);
        assert!(taken.iter().all(|seat| seat.id.pack_id == 910));
        assert!(available.packs.is_empty());
    }

    // The even side of the aisle works the same way (2/4).
    #[test]
    fn plan_duo_accepts_even_numbered_pairs() {
        let a = seat_at(911, "a", "39.00", "NORD", "U", 2);
        let b = seat_at(911, "b", "39.00", "NORD", "U", 4);
        let fresh = fresh_of(&[&a, &b]);
        let mut available = Pool::new([&a, &b], &fresh);

        let (taken, reason) = plan_duo(42, &duo_candidate(4900, true, 0), &mut available);

        assert!(reason.is_empty(), "{reason}");
        assert_eq!(taken.unwrap().len(), 2);
    }

    // Mixed parities (19/20) are not neighbours on the site's numbering.
    #[test]
    fn duo_needs_known_positions_exactly_two_apart() {
        let pair = |bloc, row, n| {
            is_duo_pair(
                &seat_at(1, "a", "49", bloc, row, 12),
                &seat_at(1, "b", "49", bloc, row, n),
            )
        };
        assert!(pair("A", "B", 10));
        assert!(pair("A", "B", 14));
        assert!(!pair("A", "B", 12));
        assert!(!pair("A", "B", 16));
        assert!(!pair(" ", "B", 14));
        assert!(!pair("A", "", 14));
    }

    #[test]
    fn plan_duo_rejects_pairs_with_mixed_parity() {
        let a = seat_at(912, "a", "49.00", "SUD", "I", 19);
        let b = seat_at(912, "b", "49.00", "SUD", "I", 20);
        let fresh = fresh_of(&[&a, &b]);
        let mut available = Pool::new([&a, &b], &fresh);

        let (taken, reason) = plan_duo(42, &duo_candidate(4900, true, 0), &mut available);

        assert!(taken.is_none());
        assert!(
            reason.contains("1 pair(s) with non-adjacent seats"),
            "{reason}"
        );
        assert_eq!(remaining(&available), 2, "the pair stays on the market");
    }

    // Different rows or blocks are never a duo, whatever the numbers.
    #[test]
    fn plan_duo_rejects_pairs_across_rows_or_blocks() {
        for (bloc, row) in [("SUD", "J"), ("EST", "I")] {
            let a = seat_at(913, "a", "49.00", "SUD", "I", 19);
            let b = seat_at(913, "b", "49.00", bloc, row, 21);
            let fresh = fresh_of(&[&a, &b]);
            let mut available = Pool::new([&a, &b], &fresh);

            let (taken, reason) = plan_duo(42, &duo_candidate(4900, true, 0), &mut available);

            assert!(taken.is_none(), "{bloc}/{row} must not be a duo");
            assert!(
                reason.contains("1 pair(s) with non-adjacent seats"),
                "{reason}"
            );
        }
    }

    // Packs of 1 or 3 tickets are atomic and cannot serve a pair.
    #[test]
    fn plan_duo_only_takes_pair_packs() {
        let single = seat_at(914, "a", "49.00", "SUD", "I", 19);
        let trio = [
            seat_at(915, "a", "49.00", "SUD", "I", 19),
            seat_at(915, "b", "49.00", "SUD", "I", 21),
            seat_at(915, "c", "49.00", "SUD", "I", 23),
        ];
        let fresh = fresh_of(&[&single, &trio[0], &trio[1], &trio[2]]);
        let mut available = Pool::new([&single, &trio[0], &trio[1], &trio[2]], &fresh);

        let (taken, reason) = plan_duo(42, &duo_candidate(4900, true, 0), &mut available);

        assert!(taken.is_none());
        assert!(reason.contains("2 pack(s) not a pair"), "{reason}");
        assert_eq!(remaining(&available), 4);
    }

    // Freshness is a hard criterion: both tickets must come from this wave.
    #[test]
    fn plan_duo_requires_both_tickets_fresh() {
        let a = seat_at(916, "a", "49.00", "SUD", "I", 19);
        let b = seat_at(916, "b", "49.00", "SUD", "I", 21);

        // Nothing fresh: the pair is out of scope.
        let mut available = Pool::new([&a, &b], &HashSet::new());
        let (taken, reason) = plan_duo(42, &duo_candidate(4900, true, 0), &mut available);
        assert!(taken.is_none());
        assert!(reason.contains("1 pair(s) not fresh"), "{reason}");

        // Only one ticket fresh: still refused.
        let partial = fresh_of(&[&a]);
        let mut available = Pool::new([&a, &b], &partial);
        let (taken, reason) = plan_duo(42, &duo_candidate(4900, true, 0), &mut available);
        assert!(taken.is_none());
        assert!(reason.contains("1 pair(s) not fresh"), "{reason}");
    }

    // The budget applies to the price of each seat, not to the pair total.
    #[test]
    fn plan_duo_respects_the_per_seat_budget() {
        let a = seat_at(917, "a", "59.00", "SUD", "I", 19);
        let b = seat_at(917, "b", "59.00", "SUD", "I", 21);
        let fresh = fresh_of(&[&a, &b]);

        let mut available = Pool::new([&a, &b], &fresh);
        let (taken, reason) = plan_duo(42, &duo_candidate(4900, true, 0), &mut available);
        assert!(taken.is_none());
        assert!(
            reason.contains("1 pair(s) above budget 49.00 €"),
            "{reason}"
        );

        // Same pair within a 59 € per-seat budget is served.
        let mut available = Pool::new([&a, &b], &fresh);
        let (taken, reason) = plan_duo(42, &duo_candidate(5900, true, 0), &mut available);
        assert!(reason.is_empty(), "{reason}");
        assert_eq!(taken.unwrap().len(), 2);
    }

    // Among eligible fresh pairs, the cheapest per seat is taken (the global
    // freshness-then-price order is applied before the planner walks the pool).
    #[test]
    fn plan_duo_picks_the_cheapest_fresh_pair() {
        let pricey = [
            seat_at(918, "a", "59.00", "SUD", "I", 19),
            seat_at(918, "b", "59.00", "SUD", "I", 21),
        ];
        let cheap = [
            seat_at(919, "a", "49.00", "NORD", "U", 2),
            seat_at(919, "b", "49.00", "NORD", "U", 4),
        ];
        let fresh = fresh_of(&[&pricey[0], &pricey[1], &cheap[0], &cheap[1]]);
        let mut available = Pool::new([&pricey[0], &pricey[1], &cheap[0], &cheap[1]], &fresh);

        let (taken, reason) = plan_duo(42, &duo_candidate(6000, true, 0), &mut available);

        assert!(reason.is_empty(), "{reason}");
        let taken = taken.unwrap();
        assert_eq!(taken.len(), 2);
        assert!(taken.iter().all(|seat| seat.id.pack_id == 919));
    }

    // One duo maximum: only the first eligible pair leaves the market, and the
    // request is complete once it is claimed.
    #[test]
    fn plan_duo_takes_a_single_pair() {
        let first = [
            seat_at(920, "a", "49.00", "SUD", "I", 19),
            seat_at(920, "b", "49.00", "SUD", "I", 21),
        ];
        let second = [
            seat_at(921, "a", "49.00", "NORD", "U", 2),
            seat_at(921, "b", "49.00", "NORD", "U", 4),
        ];
        let fresh = fresh_of(&[&first[0], &first[1], &second[0], &second[1]]);
        let mut available = Pool::new([&first[0], &first[1], &second[0], &second[1]], &fresh);

        let (taken, reason) = plan_duo(42, &duo_candidate(4900, true, 0), &mut available);
        assert!(reason.is_empty(), "{reason}");
        assert_eq!(taken.unwrap().len(), 2);
        assert_eq!(
            remaining(&available),
            2,
            "the second pair stays on the market"
        );

        // 2/2 claimed: the request is complete, even with a pair available.
        let (taken, reason) = plan_duo(42, &duo_candidate(4900, true, 2), &mut available);
        assert!(taken.is_none());
        assert!(reason.contains("order already complete"), "{reason}");
    }

    // An unparsable seat number (0) cannot prove adjacency.
    #[test]
    fn plan_duo_rejects_unknown_seat_numbers() {
        let a = seat_at(922, "a", "49.00", "SUD", "I", 0);
        let b = seat_at(922, "b", "49.00", "SUD", "I", 2);
        let fresh = fresh_of(&[&a, &b]);
        let mut available = Pool::new([&a, &b], &fresh);

        let (taken, reason) = plan_duo(42, &duo_candidate(4900, true, 0), &mut available);

        assert!(taken.is_none());
        assert!(
            reason.contains("1 pair(s) with non-adjacent seats"),
            "{reason}"
        );
    }

    // A pair with one seat already claimed cannot be split.
    #[test]
    fn plan_duo_reports_partial_claims() {
        let a = seat_at(923, "a", "49.00", "SUD", "I", 19);
        let b = seat_at(923, "b", "49.00", "SUD", "I", 21);
        let fresh = fresh_of(&[&a, &b]);
        let mut available = Pool::new([&a, &b], &fresh);

        let (taken, reason) = plan_duo(42, &duo_candidate(4900, true, 1), &mut available);
        assert!(taken.is_none());
        assert!(reason.contains("cannot be split"), "{reason}");
        assert_eq!(remaining(&available), 2);
    }

    // No listing still produces the counted diagnostic.
    #[test]
    fn plan_duo_with_no_listing_reports_naturally() {
        let mut available = Pool::new([], &HashSet::new());
        let (taken, reason) = plan_duo(42, &duo_candidate(4900, true, 0), &mut available);
        assert!(taken.is_none());
        assert!(reason.contains("no valid fresh duo pack"), "{reason}");
        assert!(reason.contains("0 pack(s) not a pair"), "{reason}");
    }

    // A request without shop credentials is skipped, whatever the seats.
    #[test]
    fn candidates_without_credentials_are_skipped() {
        let s1 = seat("40.00", "CATÉGORIE 3");
        let pelouse = seat("15.00", "Pelouse");
        let mut available = Pool::new([&s1, &pelouse], &HashSet::new());

        let (taken, reason) = plan_single(42, &single_candidate(2, 5000, false, 0), &mut available);
        assert!(taken.is_none());
        assert_eq!(reason, "no shop credentials stored");

        let (taken, reason) = plan_group(42, &group_candidate(2, false, 0), &mut available);
        assert!(taken.is_none());
        assert_eq!(reason, "no shop credentials stored");

        let (taken, reason) = plan_duo(42, &duo_candidate(4900, false, 0), &mut available);
        assert!(taken.is_none());
        assert_eq!(reason, "no shop credentials stored");
    }

    // The budget filter only keeps seats at or under the per-ticket max.
    #[test]
    fn plan_single_respects_the_budget() {
        let seat_over = seat("55.00", "CATÉGORIE 1");
        let seat_under = seat("45.00", "CATÉGORIE 3");
        let mut available = Pool::new([&seat_over, &seat_under], &HashSet::new());
        let (taken, reason) = plan_single(42, &single_candidate(2, 4900, true, 0), &mut available);
        assert!(reason.is_empty(), "{reason}");
        let taken = taken.unwrap();
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].price, "45.00");
        assert_eq!(remaining(&available), 1);
        assert_eq!(
            available.offers[available.packs[0].indices[0]].seat.price,
            "55.00"
        );
    }

    // An unmatched budget still produces a priced diagnostic reason.
    #[test]
    fn plan_single_reports_why_the_budget_failed() {
        let over = seat("55.00", "CATÉGORIE 1");
        let over_too = seat("60.00", "CATÉGORIE 1");
        let mut available = Pool::new([&over, &over_too], &HashSet::new());
        let (taken, reason) = plan_single(42, &single_candidate(2, 4900, true, 0), &mut available);
        assert!(taken.is_none());
        assert!(
            reason.contains("no unclaimed pack within budget"),
            "{reason}"
        );
        assert!(reason.contains("max 49.00 €"), "{reason}");
        assert!(reason.contains("cheapest on resale 55.00 €"), "{reason}");
        assert!(reason.contains("2 pack(s)"), "{reason}");
    }

    // An empty listing produces the same priced diagnostic structure.
    #[test]
    fn plan_single_with_no_listing_reports_naturally() {
        let mut available = Pool::new([], &HashSet::new());
        let (taken, reason) = plan_single(42, &single_candidate(1, 4900, true, 0), &mut available);
        assert!(taken.is_none());
        assert!(
            reason.contains("no unclaimed pack within budget"),
            "{reason}"
        );
    }

    // A depleted group quota logs a "need more" reason mentioning the count.
    #[test]
    fn plan_group_reports_the_missing_pelouse() {
        let cat = seat("45.00", "CATÉGORIE 2");
        let mut available = Pool::new([&cat], &HashSet::new());
        let (taken, reason) = plan_group(42, &group_candidate(2, true, 0), &mut available);
        assert!(taken.is_none());
        assert!(
            reason.contains("no unclaimed pack at the Pelouse rate"),
            "{reason}"
        );
        assert!(reason.contains("need 2 more"), "{reason}");
    }

    // Evicting several seats keeps later planners from double-planning them:
    // two quantity-1 requests share a 2-seat listing exactly once each, and
    // the second pass over a depleted pool plans nothing.
    #[test]
    fn consecutive_plans_do_not_share_seats() {
        let mut s1 = seat("40.00", "CATÉGORIE 3");
        let mut s2 = seat("45.00", "CATÉGORIE 3");
        s1.id.ticket_id = "a".to_string();
        s2.id.ticket_id = "b".to_string();
        let mut available = Pool::new([&s1, &s2], &HashSet::new());

        let (first, _) = plan_single(42, &single_candidate(1, 5000, true, 0), &mut available);
        let (second, _) = plan_single(42, &single_candidate(1, 5000, true, 0), &mut available);
        let (third, reason) = plan_single(42, &single_candidate(1, 5000, true, 0), &mut available);

        assert!(first.is_some() && second.is_some());
        let got = [first.unwrap(), second.unwrap()]
            .iter()
            .map(|seats| seats[0].id.ticket_id.clone())
            .collect::<Vec<_>>();
        assert_ne!(
            got[0], got[1],
            "two plans must not claim the same seat: {got:?}"
        );
        assert!(third.is_none());
        assert!(
            reason.contains("no unclaimed pack within budget"),
            "{reason}"
        );
    }

    // The exact live seat shape logged on the Bayonne resale (2026-11-07):
    // physically Pelouse, but the site's price category is CATÉGORIE 8. The
    // matcher must recognize it by its 15.00 € price, not the category label.
    #[test]
    fn takes_the_live_pelouse_seat_as_a_candidate() {
        let live = Seat {
            id: SeatId {
                pack_id: 35596,
                ticket_id: "51955".to_string(),
            },
            seat_info: SeatInfo {
                full_name: "Tribune PELOUSE • Bloc PELOUSE • Accès PELOUSE • Siège 230".to_string(),
                composition: SeatComposition {
                    category: "CATÉGORIE 8".to_string(),
                    bloc: "PELOUSE".to_string(),
                    row: String::new(),
                    seat_number: 230,
                },
            },
            price: "15.00".to_string(),
        };
        assert!(pelouse_seat(&live));

        let mut available = Pool::new([&live], &HashSet::new());
        let (taken, reason) = plan_group(11877, &group_candidate(4, true, 0), &mut available);
        assert!(reason.is_empty(), "{reason}");
        let taken = taken.unwrap();
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].id.pack_id, 35596);
        assert_eq!(taken[0].id.ticket_id, "51955");

        let mut available = Pool::new([&live], &HashSet::new());
        let (taken, reason) =
            plan_single(11877, &single_candidate(1, 1500, true, 0), &mut available);
        assert!(reason.is_empty(), "{reason}");
        assert_eq!(taken.unwrap().len(), 1);
    }
}
