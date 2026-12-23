//! Ticket requests: the per-user, per-match "what I want to buy" parameters
//! persisted in SQLite (`ticket_requests`), validated server-side against the
//! bounds the frontend modal enforces.
//!
//! The rows double as the bot's matching source: an accepted request can be
//! switched out of `pending` (accepted/purchased/…) by the Phase 4 flow, and
//! the atomic conditional `UPDATE`s here guarantee a claim can't race.
//! APIs: `upsert` / `remove` / `list_for_user` (called by `routes::tickets`),
//! `pending_requesters` + `record_offers` (called by the bot scan loop: who to
//! alert, and which resale seats are genuinely new — the durable anti-spam
//! guard over `ticket_offers`), and `expire_stale` (the bot expires the open
//! requests of finished matches, releasing their seat claims).
//!
//! One stored kind is not a buying intent: `kind = "notify"` subscribes the
//! user to the resale-seats alerts of a single match with no bot involvement
//! (the Phase 4 matcher must not serve those rows). Alert candidates are
//! **only** these subscriptions — the buying kinds never receive alerts
//! themselves; engaging the buy bot (Phase 4) is the only path a buying
//! request takes.

use std::collections::HashMap;

use parser::core::seat::Seat;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, QueryBuilder, Sqlite, SqlitePool};

use crate::common::error::AppError;

// ============================== TICKET INPUT FROM FRONTEND ==============================

// Defensive upper bound for a ticket price, in cents (1000 €).
const MAX_PRICE_CENTS: u32 = 100_000;

/// Per-match ticket request, tagged on the buying mode (`{"kind": ...}`).
///
/// Each kind fills exactly the columns it needs (`columns()`), the others are
/// NULL — kills the ambiguity of one generic row shape.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum TicketRequestInput {
    /// One-at-a-time buying (`quantity` in 1..=10 tickets, each ≤
    /// `max_price_cents`), bought as they become available.
    Single { quantity: u8, max_price_cents: u32 },
    /// One adjacent pair (two seats): `max_price_cents` is a **per-seat**
    /// budget. The bot only takes an atomic 2-ticket resale pack whose tickets
    /// share the block, the row and the seat-number parity (neighbours are
    /// `1 & 3` or `2 & 4`).
    Duo { max_price_cents: u32 },
    /// 2..=10-standing seats on a shared billing; the pelouse rate applies
    /// automatically, so no price is requested.
    Group { places: u8 },
    /// Notification-only subscription: the user wants to be alerted about
    /// resale seats for the match but must not be served by the buy bot
    /// (Phase 4 matcher has to skip this kind). No payload columns.
    Notify,
}

impl TicketRequestInput {
    // Bounds mirrored from the frontend modal.
    /// Validates the variant against the same bounds the frontend enforces
    /// (Single: quantity 1..=10 and price 1..=[`MAX_PRICE_CENTS`]; Duo:
    /// per-seat price; Group: places 2..=10; Notify: payloadless, always
    /// valid).
    ///
    /// # Returns
    /// `true` when the payload may be stored; the route answers 400 otherwise.
    fn is_valid(&self) -> bool {
        match self {
            Self::Single {
                quantity,
                max_price_cents,
            } => (1..=10).contains(quantity) && is_valid_price(*max_price_cents),
            Self::Duo { max_price_cents } => is_valid_price(*max_price_cents),
            Self::Group { places } => (2..=10).contains(places),
            Self::Notify => true,
        }
    }

    /// Flattens the variant into the `ticket_requests` columns
    /// `(kind, quantity, max_price_cents, places)` — exactly one of the three
    /// payload columns is `Some`, per the SQL CHECK constraints (`Notify`
    /// leaves all three `None`).
    ///
    /// # Returns
    /// The column tuple to bind in the upsert statement.
    fn columns(&self) -> (TicketKind, Option<u8>, Option<u32>, Option<u8>) {
        match self {
            Self::Single {
                quantity,
                max_price_cents,
            } => (
                TicketKind::Single,
                Some(*quantity),
                Some(*max_price_cents),
                None,
            ),
            Self::Duo { max_price_cents } => (TicketKind::Duo, None, Some(*max_price_cents), None),
            Self::Group { places } => (TicketKind::Group, None, None, Some(*places)),
            Self::Notify => (TicketKind::Notify, None, None, None),
        }
    }
}

/// Checks if the price is valid (not too high).
fn is_valid_price(cents: u32) -> bool {
    (1..=MAX_PRICE_CENTS).contains(&cents)
}

// ============================== TICKET REQUEST TYPES ==============================

/// Buying mode of a stored request — serialized as `"single"`/`"duo"`/`"group"`/`"notify"`
/// and stored with the same spelling (sqlx `rename_all`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum TicketKind {
    Single,
    Duo,
    Group,
    /// Notification-only subscription: no payload columns, and the buy bot
    /// (Phase 4 matcher) must skip it — the user only asked to be alerted.
    Notify,
}

impl TicketKind {
    /// The lowercase SQLite representation of the kind, as written by the
    /// migrations and reused in log fields.
    pub fn as_str(self) -> &'static str {
        match self {
            TicketKind::Single => "single",
            TicketKind::Duo => "duo",
            TicketKind::Group => "group",
            TicketKind::Notify => "notify",
        }
    }
}

/// Lifecycle of a request. Fresh rows are `Pending`; the Phase 4 claim flow
/// moves them out of it (upsert/remove refuse everything but `Pending`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(rename_all = "lowercase")]
pub enum TicketStatus {
    /// Waiting for a matching offer; still modifiable.
    Pending,
    /// An offer matched and was claimed.
    Accepted,
    /// Tickets bought; terminal success.
    Purchased,
    /// The attempt failed terminally.
    Failed,
    /// Expired without ever being claimed.
    Expired,
    /// Withdrawn by the user (or removed after a bot claim attempt).
    Cancelled,
}

/// One stored request as serialized by `GET /api/requests` (flat shape; the
/// payload columns unused by `kind` are `None`).
#[derive(Debug, Clone, FromRow, Serialize)]
pub struct TicketRequestView {
    /// Opaque generation, replaced on an effective change or recreation.
    #[serde(skip)]
    pub request_id: String,
    /// LNR match id the request targets (the bot resolves offers to it too).
    pub match_id: i64,
    /// Buying mode; drives which payload columns are set.
    pub kind: TicketKind,
    /// `Single` only: how many individual tickets are wanted (1..=10).
    pub quantity: Option<u8>,
    /// `Single`/`Duo` only: per-ticket / per-seat budget in cents.
    pub max_price_cents: Option<u32>,
    /// `Group` only: how many pelouse places (2..=10, shared billing).
    pub places: Option<u8>,
    /// Lifecycle state (`pending` until Phase 4 claims or closes it).
    pub status: TicketStatus,
    /// Start of this generation's place in the queue.
    pub created_at: String,
    /// Last modification timestamp (RFC 3339).
    pub updated_at: String,
    /// Unpaid packs that can be confirmed separately.
    #[sqlx(skip)]
    pub reservations: Vec<Reservation>,
    /// Confirmed seats already counted toward this order.
    #[sqlx(default)]
    pub paid: i64,
}

/// A pack awaiting the user's explicit payment confirmation.
#[derive(Debug, Clone, FromRow, Serialize)]
pub struct Reservation {
    #[serde(skip)]
    match_id: i64,
    pub id: String,
    pub pack_id: i64,
    pub seats: i64,
    /// UTC Unix seconds, shared by every ticket in this pack.
    pub expires_at: i64,
}

/// Outcome of [`remove`]: distinguishes the plain "ok" from the two requests
/// that leave the DB untouched (missing row vs no longer modifiable).
pub enum RemoveOutcome {
    /// The `pending` row was deleted.
    Removed,
    /// No row matched; the HTTP layer answers 204 anyway (idempotent).
    NotFound,
    /// The row exists but left `pending`; modification is refused.
    Locked,
}

/// Outcome of a user-driven status move ([`mark_purchased`] / [`reset`]).
pub enum StatusOutcome {
    /// The row moved to the target status.
    Moved,
    /// The row was already in the target status: the call is a no-op.
    Already,
    /// The row exists but its current status does not allow the move.
    Refused,
    /// No request exists for this `(user_id, match_id)` pair.
    NotFound,
}

// ============================== SERVICE ==============================

/// Insert the request, or update the existing one while it is still `pending`.
///
/// An identical save retains the generation and priority. Returns `TicketRequestLocked` when the
/// stored request has already left the `pending` state.
pub async fn upsert(
    pool: &SqlitePool,
    user_id: i64,
    match_id: i64,
    input: &TicketRequestInput,
) -> Result<TicketRequestView, AppError> {
    if !input.is_valid() {
        return Err(AppError::InvalidTicketRequest);
    }

    let now = crate::common::time::now();
    let (kind, quantity, max_price_cents, places) = input.columns();

    let mut tx = pool.begin().await?;
    let view = sqlx::query_as::<_, TicketRequestView>(
        "INSERT INTO ticket_requests \
             (user_id, match_id, kind, quantity, max_price_cents, places, status, created_at, updated_at, request_id) \
         VALUES (?, ?, ?, ?, ?, ?, 'pending', ?, ?, lower(hex(randomblob(16)))) \
         ON CONFLICT(user_id, match_id) DO UPDATE SET \
             kind = excluded.kind, \
             quantity = excluded.quantity, \
             max_price_cents = excluded.max_price_cents, \
             places = excluded.places, \
             updated_at = excluded.updated_at, created_at = excluded.created_at, request_id = excluded.request_id \
         WHERE ticket_requests.status = 'pending' AND (kind, quantity, max_price_cents, places) \
            IS NOT (excluded.kind, excluded.quantity, excluded.max_price_cents, excluded.places) \
         RETURNING *",
    )
    .bind(user_id)
    .bind(match_id)
    .bind(kind)
    .bind(quantity)
    .bind(max_price_cents)
    .bind(places)
    .bind(&now)
    .bind(&now)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(view) = view {
        release_unpaid(&mut tx, user_id, match_id).await?;
        tx.commit().await?;
        tracing::info!(user_id, match_id, "new ticket request generation");
        return Ok(view);
    }
    let view = sqlx::query_as::<_, TicketRequestView>(
        "SELECT * FROM ticket_requests WHERE user_id=? AND match_id=? AND status='pending'",
    )
    .bind(user_id)
    .bind(match_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::TicketRequestLocked)?;
    tx.commit().await?;
    Ok(view)
}

/// Discard unpaid holds locally without touching confirmed purchase history.
async fn release_unpaid(
    tx: &mut sqlx::SqliteConnection,
    user_id: i64,
    match_id: i64,
) -> Result<u64, AppError> {
    Ok(sqlx::query("UPDATE ticket_offers SET claimed_by=NULL, claim_request_id=NULL, \
        expires_at=NULL, reservation_id=NULL WHERE match_id=? AND claimed_by=? AND purchased_at IS NULL")
        .bind(match_id).bind(user_id).execute(tx).await?.rows_affected())
}

/// Delete the request while it is still `pending`.
///
/// A request that left the `pending` state cannot be removed (`Locked`); a
/// missing request is not an error (`NotFound`), so the operation stays
/// idempotent at the HTTP level.
pub async fn remove(
    pool: &SqlitePool,
    user_id: i64,
    match_id: i64,
) -> Result<RemoveOutcome, AppError> {
    let mut tx = pool.begin().await?;
    let removed = sqlx::query_scalar::<_, i64>(
        "DELETE FROM ticket_requests \
         WHERE user_id = ? AND match_id = ? AND status = 'pending' \
         RETURNING match_id",
    )
    .bind(user_id)
    .bind(match_id)
    .fetch_optional(&mut *tx)
    .await?;

    if removed.is_some() {
        release_unpaid(&mut tx, user_id, match_id).await?;
        tx.commit().await?;
        tracing::info!(user_id, match_id, "ticket request removed");
        return Ok(RemoveOutcome::Removed);
    }
    tx.rollback().await?;

    // Either the request does not exist, or it is no longer pending.
    let status: Option<TicketStatus> =
        sqlx::query_scalar("SELECT status FROM ticket_requests WHERE user_id = ? AND match_id = ?")
            .bind(user_id)
            .bind(match_id)
            .fetch_optional(pool)
            .await?;

    match status {
        Some(_) => {
            tracing::info!(user_id, match_id, "ticket request locked, removal refused");
            Ok(RemoveOutcome::Locked)
        }
        None => Ok(RemoveOutcome::NotFound),
    }
}

/// List the ticket requests of a single user, ordered by match id.
pub async fn list_for_user(
    pool: &SqlitePool,
    user_id: i64,
) -> Result<Vec<TicketRequestView>, AppError> {
    expire_unpaid(pool).await?;
    let mut tx = pool.begin().await?;
    let mut views = sqlx::query_as::<_, TicketRequestView>(
        "SELECT r.*, (SELECT count(*) FROM current_ticket_claims o WHERE o.match_id = r.match_id \
            AND o.claimed_by = r.user_id AND o.purchased_at IS NOT NULL) AS paid \
         FROM ticket_requests r \
         WHERE user_id = ? \
         ORDER BY match_id",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    let packs = sqlx::query_as::<_, Reservation>(
        "SELECT match_id, reservation_id AS id, pack_id, count(*) AS seats, expires_at \
         FROM current_ticket_claims WHERE claimed_by = ? AND expires_at > unixepoch() \
         GROUP BY match_id, reservation_id, expires_at ORDER BY expires_at, pack_id",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    for pack in packs {
        if let Some(view) = views.iter_mut().find(|r| r.match_id == pack.match_id) {
            view.reservations.push(pack);
        }
    }
    Ok(views)
}

/// Release elapsed unpaid holds and reopen only previously complete carts.
/// A failed login still requires a manual retry; finished matches stay closed.
pub async fn expire_unpaid(pool: &SqlitePool) -> Result<u64, AppError> {
    // Both updates must see the same cutoff even across a second boundary.
    let cutoff = time::OffsetDateTime::now_utc().unix_timestamp();
    if !sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM ticket_offers WHERE expires_at <= ?)",
    )
    .bind(cutoff)
    .fetch_one(pool)
    .await?
    {
        return Ok(0);
    }
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE ticket_requests AS r SET status='pending', updated_at=? \
        WHERE status='accepted' AND EXISTS (SELECT 1 FROM ticket_offers o \
        WHERE o.match_id=r.match_id AND o.claimed_by=r.user_id AND o.expires_at <= ?)",
    )
    .bind(crate::common::time::now())
    .bind(cutoff)
    .execute(&mut *tx)
    .await?;
    let released = sqlx::query(
        "UPDATE ticket_offers SET claimed_by=NULL, claim_request_id=NULL, reservation_id=NULL, expires_at=NULL \
         WHERE expires_at <= ? AND purchased_at IS NULL",
    )
    .bind(cutoff)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(released)
}

/// Pay exactly the pack shown in the modal, never a later wave.
pub async fn confirm_pack(
    pool: &SqlitePool,
    user_id: i64,
    match_id: i64,
    id: &str,
) -> Result<StatusOutcome, AppError> {
    expire_unpaid(pool).await?;
    let mut tx = pool.begin().await?;
    let changed = sqlx::query(
        "UPDATE ticket_offers SET purchased_at=unixepoch(), expires_at=NULL \
        WHERE claimed_by=? AND match_id=? AND reservation_id=? AND expires_at > unixepoch() \
        AND EXISTS (SELECT 1 FROM ticket_requests r WHERE r.user_id=claimed_by \
        AND r.match_id=ticket_offers.match_id AND r.status IN ('accepted','pending','failed'))",
    )
    .bind(user_id)
    .bind(match_id)
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if changed == 0 {
        let paid: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM ticket_offers \
            WHERE claimed_by=? AND match_id=? AND reservation_id=? AND purchased_at IS NOT NULL)",
        )
        .bind(user_id)
        .bind(match_id)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        tx.rollback().await?;
        return Ok(if paid {
            StatusOutcome::Already
        } else {
            StatusOutcome::Refused
        });
    }
    sqlx::query(
        "UPDATE ticket_requests AS r SET status='purchased', updated_at=? \
        WHERE user_id=? AND match_id=? AND (SELECT COUNT(*) FROM current_ticket_claims o \
        WHERE o.match_id=r.match_id AND o.claimed_by=r.user_id AND o.purchased_at IS NOT NULL) \
        >= COALESCE(quantity, places, 2)",
    )
    .bind(crate::common::time::now())
    .bind(user_id)
    .bind(match_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusOutcome::Moved)
}

// ============================== STATUS MOVES ==============================

/// Moves a still-`pending` request to a terminal status, atomically.
///
/// The conditional `UPDATE` is the single writer: a request that already left
/// `pending` (accepted, failed, removed…) is never rewritten, so concurrent
/// checkout waves cannot double-close a request.
///
/// # Returns
/// `true` when this call performed the move, `false` when the row was absent
/// or no longer `pending`.
///
/// # Errors
/// `AppError::Sqlx` on query failure.
pub(crate) async fn transition(
    pool: &SqlitePool,
    user_id: i64,
    match_id: i64,
    to: TicketStatus,
    generation: Option<&str>,
) -> Result<bool, AppError> {
    let now = crate::common::time::now();
    let moved = sqlx::query_scalar::<_, i64>(
        "UPDATE ticket_requests SET status = ?, updated_at = ? \
         WHERE user_id = ? AND match_id = ? AND status = 'pending' \
         AND (? IS NULL OR request_id = ?) \
         AND (? IS NULL OR ? != 'accepted' OR (SELECT COUNT(*) FROM current_ticket_claims o \
             WHERE o.match_id=ticket_requests.match_id AND o.claimed_by=ticket_requests.user_id \
             AND (o.expires_at IS NULL OR o.expires_at > unixepoch())) >= COALESCE(quantity,places,2)) \
         RETURNING match_id",
    )
    .bind(to)
    .bind(&now)
    .bind(user_id)
    .bind(match_id)
    .bind(generation)
    .bind(generation)
    .bind(generation)
    .bind(to)
    .fetch_optional(pool)
    .await?;
    Ok(moved.is_some())
}

/// Marks a request `accepted`: the bot completed the order (every ordered
/// seat is in the user's cart).
///
/// # Errors
/// `AppError::Sqlx` on query failure.
pub async fn accept(pool: &SqlitePool, user_id: i64, match_id: i64) -> Result<bool, AppError> {
    transition(pool, user_id, match_id, TicketStatus::Accepted, None).await
}

/// Marks a request `failed`: the bot hit a terminal checkout error (no retry
/// — the seats already in the cart are the user's to pay or not).
///
/// # Errors
/// `AppError::Sqlx` on query failure.
pub async fn fail(pool: &SqlitePool, user_id: i64, match_id: i64) -> Result<bool, AppError> {
    transition(pool, user_id, match_id, TicketStatus::Failed, None).await
}

/// Confirms a purchase: moves an `accepted` request to `purchased`.
///
/// `accepted` is the bot's completion signal (every ordered seat is in the
/// user's cart); only the user can attest that they actually paid. Repeating
/// the call on an already `purchased` row is a successful no-op, so a
/// double-click or a retried request never surfaces an error.
///
/// # Returns
/// [`StatusOutcome::Moved`] on the transition, [`StatusOutcome::Already`] when
/// the request is already `purchased`, [`StatusOutcome::Refused`] on any other
/// status and [`StatusOutcome::NotFound`] when no request exists.
///
/// # Errors
/// `AppError::Sqlx` on query failure.
pub async fn mark_purchased(
    pool: &SqlitePool,
    user_id: i64,
    match_id: i64,
) -> Result<StatusOutcome, AppError> {
    expire_unpaid(pool).await?;
    let mut tx = pool.begin().await?;
    let now = crate::common::time::now();
    let moved = sqlx::query_scalar::<_, i64>(
        "UPDATE ticket_requests SET status = 'purchased', updated_at = ? \
         WHERE user_id = ? AND match_id = ? AND status = 'accepted' \
         AND NOT EXISTS (SELECT 1 FROM ticket_offers o WHERE o.match_id=ticket_requests.match_id \
         AND o.claimed_by=ticket_requests.user_id AND o.expires_at <= unixepoch()) \
         RETURNING match_id",
    )
    .bind(&now)
    .bind(user_id)
    .bind(match_id)
    .fetch_optional(&mut *tx)
    .await?;

    if moved.is_some() {
        sqlx::query(
            "UPDATE ticket_offers SET purchased_at=unixepoch(), expires_at=NULL \
            WHERE claimed_by=? AND match_id=? AND purchased_at IS NULL",
        )
        .bind(user_id)
        .bind(match_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        tracing::info!(user_id, match_id, "ticket request confirmed purchased");
        return Ok(StatusOutcome::Moved);
    }
    tx.rollback().await?;
    inspect_status(pool, user_id, match_id, TicketStatus::Purchased).await
}

/// Reopens a closed request: moves `accepted`/`failed` back to `pending` so
/// the bot can serve it again.
///
/// The rows claimed in `ticket_offers` for this `(match_id, user_id)` are
/// released in the same transaction: keeping them would make the matcher
/// count the quota as already filled and treat those seats as taken forever.
/// An already `pending` request is left untouched (its partial claims are
/// legitimate) and `purchased` stays terminal.
///
/// # Returns
/// [`StatusOutcome::Moved`] when the request was reopened and its claims
/// released, [`StatusOutcome::Already`] when it is already `pending`,
/// [`StatusOutcome::Refused`] on any other status and
/// [`StatusOutcome::NotFound`] when no request exists.
///
/// # Errors
/// `AppError::Sqlx` on query failure (the transaction is rolled back then).
pub async fn reset(
    pool: &SqlitePool,
    user_id: i64,
    match_id: i64,
) -> Result<StatusOutcome, AppError> {
    let now = crate::common::time::now();
    let mut tx = pool.begin().await?;
    let moved = sqlx::query_scalar::<_, i64>(
        "UPDATE ticket_requests SET status = 'pending', updated_at = ? \
         WHERE user_id = ? AND match_id = ? AND status IN ('accepted', 'failed') \
         RETURNING match_id",
    )
    .bind(&now)
    .bind(user_id)
    .bind(match_id)
    .fetch_optional(&mut *tx)
    .await?;

    if moved.is_none() {
        tx.rollback().await?;
        return inspect_status(pool, user_id, match_id, TicketStatus::Pending).await;
    }

    let released = release_unpaid(&mut tx, user_id, match_id).await?;
    tx.commit().await?;

    tracing::info!(
        user_id,
        match_id,
        released,
        "ticket request reset to pending"
    );
    Ok(StatusOutcome::Moved)
}

/// Expires the requests of finished matches: the bot can never serve them
/// again, so leaving them open would keep the ticket request modal (and the
/// matcher's candidate pool) stuck on matches that are over.
///
/// One transaction over the finished ids: the requests that are still open
/// (`pending`, and the `accepted`/`failed` ones whose cart window or terminal
/// error has become moot) move to `expired`, their seat claims are released
/// (`ticket_offers.claimed_by`) and the match-scheduling subscriptions of
/// those matches are purged (`match_notifications` — a played match can no
/// longer flip to `Scheduled`). `purchased` rows are kept as the record of a
/// completed buy.
///
/// Idempotent by construction: a second pass finds no open row left.
///
/// # Arguments
/// * `pool` — the shared SQLite pool.
/// * `finished_match_ids` — LNR ids of the finished matches (from the
///   calendar snapshot; the caller filters `MatchStatus::Finished`).
///
/// # Returns
/// The number of requests moved to `expired`.
///
/// # Errors
/// `AppError::Sqlx` on query failure (the transaction is rolled back then).
pub async fn expire_stale(
    pool: &SqlitePool,
    finished_match_ids: &[i64],
) -> Result<usize, AppError> {
    if finished_match_ids.is_empty() {
        return Ok(0);
    }
    let now = crate::common::time::now();

    let mut tx = pool.begin().await?;

    // The match ids are bound one by one (no dynamic string interpolation).
    let mut expired_stmt =
        QueryBuilder::new("UPDATE ticket_requests SET status = 'expired', updated_at = ");
    expired_stmt
        .push_bind(&now)
        .push(" WHERE status IN ('pending', 'accepted', 'failed') AND match_id IN (");
    push_ids(&mut expired_stmt, finished_match_ids);
    expired_stmt.push(") RETURNING user_id, match_id");
    let expired = expired_stmt
        .build_query_as::<(i64, i64)>()
        .fetch_all(&mut *tx)
        .await?;

    let mut released_stmt =
        QueryBuilder::new("UPDATE ticket_offers SET claimed_by = NULL, expires_at=NULL, reservation_id=NULL WHERE match_id IN (");
    push_ids(&mut released_stmt, finished_match_ids);
    released_stmt.push(") AND claimed_by IS NOT NULL AND purchased_at IS NULL");
    let released = released_stmt
        .build()
        .execute(&mut *tx)
        .await?
        .rows_affected();

    let mut purged_stmt = QueryBuilder::new("DELETE FROM match_notifications WHERE match_id IN (");
    push_ids(&mut purged_stmt, finished_match_ids);
    purged_stmt.push(")");
    purged_stmt.build().execute(&mut *tx).await?;

    tx.commit().await?;

    if !expired.is_empty() {
        tracing::info!(
            expired = expired.len(),
            released,
            "ticket requests expired (matches finished)"
        );
    }
    Ok(expired.len())
}

/// Binds the match ids as the content of an `IN (...)` clause: `?, ?, ?`.
fn push_ids(builder: &mut QueryBuilder<Sqlite>, ids: &[i64]) {
    for (index, id) in ids.iter().enumerate() {
        if index > 0 {
            builder.push(", ");
        }
        builder.push_bind(*id);
    }
}

/// Classifies a failed conditional transition: missing row, already at the
/// target status, or a status that does not allow the move.
///
/// # Errors
/// `AppError::Sqlx` on query failure.
async fn inspect_status(
    pool: &SqlitePool,
    user_id: i64,
    match_id: i64,
    already: TicketStatus,
) -> Result<StatusOutcome, AppError> {
    let status: Option<TicketStatus> =
        sqlx::query_scalar("SELECT status FROM ticket_requests WHERE user_id = ? AND match_id = ?")
            .bind(user_id)
            .bind(match_id)
            .fetch_optional(pool)
            .await?;

    match status {
        None => Ok(StatusOutcome::NotFound),
        Some(status) if status == already => Ok(StatusOutcome::Already),
        Some(_) => Ok(StatusOutcome::Refused),
    }
}

/// One user subscribed to a match's seats alerts, fetched by
/// [`pending_requesters`] for the bot: the subscriber's contact + channel
/// gates, plus the raw per-kind columns a future matcher may need. Under the
/// current notify-only filter those payload columns are always `None`.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct PendingRequester {
    /// User who made the request (`users.id`).
    pub user_id: i64,
    /// Email address to alert ([`crate::services::channels::mailer::Mailer::send_seats_alert`]).
    pub email: String,
    /// Linked Telegram chat id; unlinked users get nothing on that channel.
    pub telegram_id: Option<String>,
    /// Per-channel gate: the user must accept email alerts.
    pub notify_email: bool,
    /// Per-channel gate: the user must accept Telegram alerts.
    pub notify_telegram: bool,
    /// Buying mode; drives which parameter columns are set.
    pub kind: TicketKind,
    /// `Single` only: how many individual tickets are wanted (1..=10).
    pub quantity: Option<u8>,
    /// `Single`/`Duo` only: per-ticket / per-seat budget in cents.
    pub max_price_cents: Option<u32>,
    /// `Group` only: how many pelouse places (2..=10).
    pub places: Option<u8>,
}

/// Lists the seats-alert subscribers of a single match, ordered by user id.
///
/// The bot scan loop calls this (through
/// [`crate::services::notifications::notify_new_seats`]) when a match's resale
/// gained seats. Only **explicit alert subscriptions** count: `pending` rows
/// with `kind = 'notify'` — the user selected the notification option in the
/// frontend. Buying kinds (`Single` / `Duo` / `Group`) are never alerted;
/// serving them is Phase 4's job. Contact info and the per-channel gates ride
/// along, one query total.
///
/// # Returns
/// One [`PendingRequester`] per subscriber, keyed and ordered by user id;
/// empty when nobody subscribed to the match's alerts.
///
/// # Errors
/// `AppError::Sqlx` on query failure.
pub async fn pending_requesters(
    pool: &SqlitePool,
    match_id: i64,
) -> Result<Vec<PendingRequester>, AppError> {
    let requesters = sqlx::query_as::<_, PendingRequester>(
        "SELECT tr.user_id, u.email, u.telegram_id, u.notify_email, u.notify_telegram, \
             tr.kind, tr.quantity, tr.max_price_cents, tr.places \
         FROM ticket_requests tr \
         JOIN users u ON u.id = tr.user_id \
         WHERE tr.match_id = ? AND tr.status = 'pending' AND tr.kind = 'notify' \
         ORDER BY tr.user_id",
    )
    .bind(match_id)
    .fetch_all(pool)
    .await?;
    Ok(requesters)
}

/// Site-native identity of one resale seat, as recorded in `ticket_offers`.
#[derive(Debug, Clone, PartialEq)]
pub struct OfferKey {
    /// Product/pack the ticket belongs to on the billetterie.
    pub pack_id: u64,
    /// Site-native ticket id inside the pack.
    pub ticket_id: String,
}

/// Records a match's resale seats durably in `ticket_offers` — the bot's
/// anti-spam guard.
///
/// Image semantics: `ON CONFLICT DO NOTHING` keyed on
/// `(match_id, pack_id, ticket_id)`. Anything already recorded (or recorded by
/// an earlier scan/restart) is ignored; what this call actually inserted is
/// reported back, so a seat can alert the match's requesters exactly once —
/// even across server restarts.
///
/// # Arguments
/// * `title` / `date` — the encounter's display identity, stored as-is from
///   the first time the seat is seen (display-only columns).
/// * `seats` — the seats currently on resale for the encounter.
///
/// # Returns
/// The [`OfferKey`] of the seats inserted by this call (truly new ones).
///
/// # Errors
/// `AppError::Sqlx` on query failure.
pub async fn record_offers(
    pool: &SqlitePool,
    match_id: i64,
    title: &str,
    date: &str,
    seats: &[Seat],
) -> Result<Vec<OfferKey>, AppError> {
    let now = crate::common::time::now();
    let mut fresh = Vec::with_capacity(seats.len());
    if seats.is_empty() {
        return Ok(fresh);
    }
    let mut tx = pool.begin().await?;
    // 600 parameters stay below even SQLite's historical limit of 999.
    for batch in seats.chunks(100) {
        let mut query = QueryBuilder::<Sqlite>::new(
            "INSERT INTO ticket_offers (match_id, title, date, pack_id, ticket_id, first_seen_at) ",
        );
        query.push_values(batch, |mut row, seat| {
            row.push_bind(match_id)
                .push_bind(title)
                .push_bind(date)
                .push_bind(seat.id.pack_id as i64)
                .push_bind(&seat.id.ticket_id)
                .push_bind(&now);
        });
        query.push(
            " ON CONFLICT(match_id, pack_id, ticket_id) DO NOTHING RETURNING pack_id, ticket_id",
        );
        let mut inserted = query
            .build_query_as::<(i64, String)>()
            .fetch_all(&mut *tx)
            .await?;
        // RETURNING has no ordering guarantee. Preserve the first appearance
        // of each new key, even if a capture repeats a ticket.
        if inserted.len() > 1 {
            let mut order = std::collections::HashMap::with_capacity(batch.len());
            for (index, seat) in batch.iter().enumerate() {
                order
                    .entry((seat.id.pack_id, seat.id.ticket_id.as_str()))
                    .or_insert(index);
            }
            inserted.sort_unstable_by_key(|(pack, ticket)| order[&(*pack as u64, ticket.as_str())]);
        }
        fresh.extend(inserted.into_iter().map(|(pack_id, ticket_id)| OfferKey {
            pack_id: pack_id as u64,
            ticket_id,
        }));
    }
    tx.commit().await?;
    if !fresh.is_empty() {
        tracing::debug!(
            match_id,
            seats = seats.len(),
            fresh = fresh.len(),
            "ticket offers recorded"
        );
    }
    Ok(fresh)
}

/// Resale-seat statistics of one match, served to the frontend modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeatCounts {
    /// Distinct seats the bot has ever seen on this match's resale.
    pub seen: u32,
    /// Seats of that listing already taken by a user's cart (`claimed_by`).
    pub claimed: u32,
}

/// Counts the resale seats recorded per match, keyed by LNR match id — the
/// "N tickets have been detected" and "M claimed for you" statistics served
/// to the frontend.
///
/// Every distinct `(match_id, pack_id, ticket_id)` row counts exactly once
/// (the `ticket_offers` primary key), whatever the number of scans that saw
/// it. `claimed` counts only this user's paid seats and live reservations.
/// Matches never seen on resale
/// are simply absent from the map.
///
/// # Returns
/// One entry per match having at least one recorded seat offer.
///
/// # Errors
/// `AppError::Sqlx` on query failure.
pub async fn seats_stats_counts(
    pool: &SqlitePool,
    user_id: i64,
) -> Result<HashMap<i64, SeatCounts>, AppError> {
    let rows = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT match_id, COUNT(*), COUNT(*) FILTER (WHERE claimed_by=? \
            AND (purchased_at IS NOT NULL OR expires_at > unixepoch())) \
         FROM ticket_offers GROUP BY match_id",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(match_id, seen, claimed)| {
            (
                match_id,
                SeatCounts {
                    seen: seen as u32,
                    claimed: claimed as u32,
                },
            )
        })
        .collect())
}

// ============================== TICKET PROPOSAL TYPES ==============================

// All the types that the proposal bot can sent to the backend of ovalbot.

// ============================== TICKET PROPOSAL SERVICE ==============================

// All the services that the proposal bot can send to the backend of ovalbot.

// ============================== TESTS ==============================

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind accepts its nominal payload.
    #[test]
    fn accepts_valid_payloads() {
        assert!(TicketRequestInput::Single {
            quantity: 3,
            max_price_cents: 4500
        }
        .is_valid());
        assert!(TicketRequestInput::Duo {
            max_price_cents: 9000
        }
        .is_valid());
        assert!(TicketRequestInput::Group { places: 4 }.is_valid());
        assert!(TicketRequestInput::Notify.is_valid());
    }

    /// Single tickets require a quantity between 1 and 10 and a positive price.
    #[test]
    fn rejects_invalid_single() {
        assert!(!TicketRequestInput::Single {
            quantity: 0,
            max_price_cents: 4500
        }
        .is_valid());
        assert!(!TicketRequestInput::Single {
            quantity: 11,
            max_price_cents: 4500
        }
        .is_valid());
        assert!(!TicketRequestInput::Single {
            quantity: 2,
            max_price_cents: 0
        }
        .is_valid());
        assert!(!TicketRequestInput::Single {
            quantity: 2,
            max_price_cents: MAX_PRICE_CENTS + 1
        }
        .is_valid());
    }

    /// Duo requires a positive price only.
    #[test]
    fn rejects_invalid_duo() {
        assert!(!TicketRequestInput::Duo { max_price_cents: 0 }.is_valid());
        assert!(!TicketRequestInput::Duo {
            max_price_cents: MAX_PRICE_CENTS + 1
        }
        .is_valid());
    }

    /// Group tickets require between 2 and 10 places.
    #[test]
    fn rejects_invalid_group() {
        assert!(!TicketRequestInput::Group { places: 1 }.is_valid());
        assert!(!TicketRequestInput::Group { places: 11 }.is_valid());
    }

    /// Each kind maps to its own columns, leaving the others empty.
    #[test]
    fn columns_maps_each_kind() {
        let (kind, quantity, max_price_cents, places) = TicketRequestInput::Single {
            quantity: 3,
            max_price_cents: 4500,
        }
        .columns();
        assert_eq!(kind, TicketKind::Single);
        assert_eq!(quantity, Some(3));
        assert_eq!(max_price_cents, Some(4500));
        assert_eq!(places, None);

        let (kind, quantity, max_price_cents, places) = TicketRequestInput::Duo {
            max_price_cents: 9000,
        }
        .columns();
        assert_eq!(kind, TicketKind::Duo);
        assert_eq!(quantity, None);
        assert_eq!(max_price_cents, Some(9000));
        assert_eq!(places, None);

        let (kind, quantity, max_price_cents, places) =
            TicketRequestInput::Group { places: 4 }.columns();
        assert_eq!(kind, TicketKind::Group);
        assert_eq!(quantity, None);
        assert_eq!(max_price_cents, None);
        assert_eq!(places, Some(4));

        assert_eq!(
            TicketRequestInput::Notify.columns(),
            (TicketKind::Notify, None, None, None)
        );
    }
}
