mod common;

use common::insert_active_user;
use ovalbot::common::error::AppError;
use ovalbot::services::bot::purchases::{claim_seat, claimed_count};
use ovalbot::services::tickets::{
    accept, expire_stale, fail, list_for_user, mark_purchased, pending_requesters, record_offers,
    remove, reset, seats_stats_counts, upsert, OfferKey, RemoveOutcome, SeatCounts, StatusOutcome,
    TicketKind, TicketRequestInput, TicketRequestView, TicketStatus,
};
use parser::core::seat::{Seat, SeatComposition, SeatId, SeatInfo};
use sqlx::SqlitePool;

/// The user's match-scheduling subscriptions (after `expire_stale` purges
/// them, the list must be empty).
async fn list_notifications(pool: &SqlitePool, user: i64) -> Vec<i64> {
    ovalbot::services::notifications::list_for_user(pool, user)
        .await
        .unwrap()
}

fn duo(max_price_cents: u32) -> TicketRequestInput {
    TicketRequestInput::Duo { max_price_cents }
}

fn single(quantity: u8, max_price_cents: u32) -> TicketRequestInput {
    TicketRequestInput::Single {
        quantity,
        max_price_cents,
    }
}

fn group(places: u8) -> TicketRequestInput {
    TicketRequestInput::Group { places }
}

fn resale_seat(pack_id: u64, ticket_id: &str) -> Seat {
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
        price: "45.00 €".to_string(),
    }
}

async fn stored(pool: &SqlitePool, user: i64) -> Result<Vec<TicketRequestView>, AppError> {
    list_for_user(pool, user).await
}

/// The first upsert inserts the row and returns the stored view.
#[sqlx::test]
async fn upsert_inserts_and_returns_the_view(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;

    let view = upsert(&pool, user, 42, &duo(9000)).await.unwrap();
    assert_eq!(view.match_id, 42);
    assert_eq!(view.kind, TicketKind::Duo);
    assert_eq!(view.quantity, None);
    assert_eq!(view.max_price_cents, Some(9000));
    assert_eq!(view.places, None);
    assert_eq!(view.status, TicketStatus::Pending);

    assert_eq!(stored(&pool, user).await.unwrap().len(), 1);
}

/// A second upsert on the same pair updates the single stored row in place.
#[sqlx::test]
async fn upsert_twice_updates_in_place(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;

    let first = upsert(&pool, user, 42, &duo(9000)).await.unwrap();

    // A changed order goes to the back of the queue.
    sqlx::query("UPDATE ticket_requests SET created_at='2000-01-01T00:00:00Z', updated_at = '2000-01-01T00:00:00Z'")
        .execute(&pool)
        .await
        .unwrap();

    let second = upsert(&pool, user, 42, &single(3, 4500)).await.unwrap();

    let rows = stored(&pool, user).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(second.quantity, Some(3));
    assert_eq!(second.max_price_cents, Some(4500));
    assert_ne!(first.request_id, rows[0].request_id);
    assert_ne!(rows[0].created_at, "2000-01-01T00:00:00Z");
    assert_ne!(rows[0].updated_at, "2000-01-01T00:00:00Z");
}

/// Two users requesting the same match do not overwrite each other.
#[sqlx::test]
async fn upsert_keeps_users_apart(pool: SqlitePool) {
    let first = insert_active_user(&pool, "a@example.com").await;
    let second = insert_active_user(&pool, "b@example.com").await;

    upsert(&pool, first, 42, &group(4)).await.unwrap();
    upsert(&pool, second, 42, &duo(9000)).await.unwrap();

    assert_eq!(stored(&pool, first).await.unwrap().len(), 1);
    assert_eq!(stored(&pool, second).await.unwrap().len(), 1);
}

/// Switching kind replaces the outgoing columns with empty ones.
#[sqlx::test]
async fn upsert_switches_kind(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;

    upsert(&pool, user, 42, &duo(9000)).await.unwrap();
    let view = upsert(&pool, user, 42, &group(4)).await.unwrap();

    assert_eq!(view.kind, TicketKind::Group);
    assert_eq!(view.quantity, None);
    assert_eq!(view.max_price_cents, None);
    assert_eq!(view.places, Some(4));
}

/// An upsert on a request that left the `pending` state is rejected.
#[sqlx::test]
async fn upsert_locks_a_non_pending_request(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;

    upsert(&pool, user, 42, &duo(9000)).await.unwrap();
    sqlx::query("UPDATE ticket_requests SET status = 'accepted'")
        .execute(&pool)
        .await
        .unwrap();

    assert!(matches!(
        upsert(&pool, user, 42, &duo(9000)).await,
        Err(AppError::TicketRequestLocked)
    ));
}

/// The list contains only the user's own requests, ordered by match id.
#[sqlx::test]
async fn list_for_user_is_scoped_and_sorted(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    let other = insert_active_user(&pool, "b@example.com").await;

    upsert(&pool, user, 9, &duo(9000)).await.unwrap();
    upsert(&pool, user, 7, &single(2, 4500)).await.unwrap();
    upsert(&pool, other, 8, &group(3)).await.unwrap();

    let views = stored(&pool, user).await.unwrap();
    let ids: Vec<i64> = views.iter().map(|view| view.match_id).collect();
    assert_eq!(ids, vec![7, 9]);

    assert_eq!(stored(&pool, other).await.unwrap().len(), 1);
}

/// Removing reports every outcome and keeps the row when it is locked.
#[sqlx::test]
async fn remove_reports_each_outcome(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;

    // Absent row: not an error.
    assert!(matches!(
        remove(&pool, user, 42).await,
        Ok(RemoveOutcome::NotFound)
    ));

    // Pending row: removed.
    upsert(&pool, user, 42, &duo(9000)).await.unwrap();
    assert!(matches!(
        remove(&pool, user, 42).await,
        Ok(RemoveOutcome::Removed)
    ));
    assert!(stored(&pool, user).await.unwrap().is_empty());

    // Removing again stays idempotent.
    assert!(matches!(
        remove(&pool, user, 42).await,
        Ok(RemoveOutcome::NotFound)
    ));

    // A locked row is protected.
    upsert(&pool, user, 42, &duo(9000)).await.unwrap();
    sqlx::query("UPDATE ticket_requests SET status = 'accepted'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        remove(&pool, user, 42).await,
        Ok(RemoveOutcome::Locked)
    ));
    assert_eq!(stored(&pool, user).await.unwrap().len(), 1);
}

/// Deleting a user removes their requests through the foreign key cascade.
#[sqlx::test]
async fn deleting_user_cascades_their_requests(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(&pool, user, 42, &duo(9000)).await.unwrap();

    sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();

    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ticket_requests")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

/// The table CHECK constraints reject incoherent rows coming from elsewhere.
#[sqlx::test]
async fn check_constraint_rejects_incoherent_rows(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    let now = ovalbot::common::time::now();

    // A duo cannot carry a quantity.
    let wrong_kind = sqlx::query(
        "INSERT INTO ticket_requests \
             (user_id, match_id, kind, quantity, status, created_at, updated_at) \
         VALUES (?, ?, 'duo', 3, 'pending', ?, ?)",
    )
    .bind(user)
    .bind(42)
    .bind(&now)
    .bind(&now)
    .execute(&pool)
    .await;
    assert!(wrong_kind.is_err());

    // A duo price above the upper bound is rejected.
    let too_expensive = sqlx::query(
        "INSERT INTO ticket_requests \
             (user_id, match_id, kind, max_price_cents, status, created_at, updated_at) \
         VALUES (?, ?, 'duo', 100001, 'pending', ?, ?)",
    )
    .bind(user)
    .bind(42)
    .bind(&now)
    .bind(&now)
    .execute(&pool)
    .await;
    assert!(too_expensive.is_err());

    // A notify subscription cannot carry any payload column.
    let notify_with_payload = sqlx::query(
        "INSERT INTO ticket_requests \
             (user_id, match_id, kind, quantity, status, created_at, updated_at) \
         VALUES (?, ?, 'notify', 3, 'pending', ?, ?)",
    )
    .bind(user)
    .bind(42)
    .bind(&now)
    .bind(&now)
    .execute(&pool)
    .await;
    assert!(notify_with_payload.is_err());

    assert!(stored(&pool, user).await.unwrap().is_empty());
}

// ============================== PENDING REQUESTERS (BOT) ==============================

/// Failure after the first batch rolls back all batches, including duplicates.
#[sqlx::test]
async fn offer_batches_preserve_first_seen_order_and_atomicity(pool: SqlitePool) {
    let mut seats: Vec<_> = (0..205).map(|i| resale_seat(7, &i.to_string())).collect();
    seats.insert(3, resale_seat(7, "1"));
    seats.push(resale_seat(7, "0"));
    sqlx::query(
        "CREATE TRIGGER late_error BEFORE INSERT ON ticket_offers
        WHEN NEW.ticket_id = '204' BEGIN SELECT RAISE(ABORT, 'fail'); END",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(record_offers(&pool, 1, "match", "date", &seats)
        .await
        .is_err());
    sqlx::query("DROP TRIGGER late_error")
        .execute(&pool)
        .await
        .unwrap();
    let fresh = record_offers(&pool, 1, "match", "date", &seats)
        .await
        .unwrap();
    assert_eq!(fresh.len(), 205);
    for (i, key) in fresh.iter().enumerate() {
        assert_eq!(key.ticket_id, i.to_string());
    }
    assert!(record_offers(&pool, 1, "match", "date", &seats)
        .await
        .unwrap()
        .is_empty());
}

/// A failed wave must leave both tickets fresh on the next scan.
#[sqlx::test]
async fn record_offers_rolls_back_partial_waves(pool: SqlitePool) {
    let seats = [resale_seat(1, "1"), resale_seat(1, "2")];
    sqlx::query(
        "CREATE TRIGGER reject_second BEFORE INSERT ON ticket_offers
        WHEN NEW.ticket_id = '2' BEGIN SELECT RAISE(ABORT, 'fail'); END",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(record_offers(&pool, 1, "match", "date", &seats)
        .await
        .is_err());
    sqlx::query("DROP TRIGGER reject_second")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        record_offers(&pool, 1, "match", "date", &seats)
            .await
            .unwrap()
            .len(),
        2
    );
}

/// `record_offers` inserts the seat rows and reports exactly this call's
/// inserts; seats already recorded by a previous call come back empty.
#[sqlx::test]
async fn record_offers_reports_only_fresh_seats(pool: SqlitePool) {
    let seats = vec![resale_seat(33727, "49255"), resale_seat(33727, "49256")];

    let fresh = record_offers(
        &pool,
        11864,
        "UNION BORDEAUX BÈGLES",
        "dimanche 25 octobre à 21h05",
        &seats,
    )
    .await
    .unwrap();
    assert_eq!(
        fresh,
        vec![
            OfferKey {
                pack_id: 33727,
                ticket_id: "49255".to_string(),
            },
            OfferKey {
                pack_id: 33727,
                ticket_id: "49256".to_string(),
            },
        ]
    );

    // Same scan on repeat: everything already recorded, nothing fresh.
    let again = record_offers(
        &pool,
        11864,
        "UNION BORDEAUX BÈGLES",
        "dimanche 25 octobre à 21h05",
        &seats,
    )
    .await
    .unwrap();
    assert!(again.is_empty());
}

/// The dedup key includes the match id: the same seat listing on another
/// match is a genuinely fresh offer (seat retrieval is per-product site).
#[sqlx::test]
async fn record_offers_dedups_per_match(pool: SqlitePool) {
    let seats = vec![resale_seat(33727, "49255")];

    record_offers(
        &pool,
        11864,
        "UNION BORDEAUX BÈGLES",
        "dimanche 25 octobre à 21h05",
        &seats,
    )
    .await
    .unwrap();

    let fresh_elsewhere = record_offers(
        &pool,
        11877,
        "AVIRON BAYONNAIS",
        "dimanche 8 novembre à 21h05",
        &seats,
    )
    .await
    .unwrap();
    assert_eq!(fresh_elsewhere.len(), 1);
}

/// An encounter with no seats records and reports nothing.
#[sqlx::test]
async fn record_offers_without_seats_is_a_noop(pool: SqlitePool) {
    let fresh = record_offers(
        &pool,
        11864,
        "UNION BORDEAUX BÈGLES",
        "dimanche 25 octobre à 21h05",
        &[],
    )
    .await
    .unwrap();
    assert!(fresh.is_empty());

    let stored: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ticket_offers")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, 0);
}

/// The resale statistics group by match: seats recorded once count exactly
/// once whatever the number of scans that re-saw them, claimed seats are
/// counted apart, and matches without any recorded offer are absent from the
/// map.
#[sqlx::test]
async fn seats_stats_counts_group_and_count_claims(pool: SqlitePool) {
    let user = insert_active_user(&pool, "claimer@example.com").await;
    let mut counts = seats_stats_counts(&pool, user).await.unwrap();
    assert!(counts.is_empty());

    let seats = vec![resale_seat(33727, "49255"), resale_seat(33728, "49256")];
    record_offers(
        &pool,
        11864,
        "UNION BORDEAUX BÈGLES",
        "dimanche 25 octobre à 21h05",
        &seats,
    )
    .await
    .unwrap();
    record_offers(
        &pool,
        11877,
        "AVIRON BAYONNAIS",
        "dimanche 8 novembre à 21h05",
        &[resale_seat(33727, "49255")],
    )
    .await
    .unwrap();

    // One of the two UBB seats goes to a user's cart.
    assert!(claim_seat(&pool, 11864, 33727, "49255", user)
        .await
        .unwrap());

    counts = seats_stats_counts(&pool, user).await.unwrap();
    let other = insert_active_user(&pool, "other@example.com").await;
    let theirs = seats_stats_counts(&pool, other).await.unwrap();
    assert_eq!(
        theirs[&11864],
        SeatCounts {
            seen: 2,
            claimed: 0
        }
    );
    assert_eq!(counts.len(), 2);
    assert_eq!(
        counts[&11864],
        SeatCounts {
            seen: 2,
            claimed: 1
        }
    );
    assert_eq!(
        counts[&11877],
        SeatCounts {
            seen: 1,
            claimed: 0
        }
    );
}

/// A notification-only subscription upserts like the other kinds, with every
/// payload column left empty.
#[sqlx::test]
async fn notify_upsert_stores_null_payload_columns(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;

    let view = upsert(&pool, user, 42, &TicketRequestInput::Notify)
        .await
        .unwrap();
    assert_eq!(view.kind, TicketKind::Notify);
    assert_eq!(view.quantity, None);
    assert_eq!(view.max_price_cents, None);
    assert_eq!(view.places, None);
    assert_eq!(view.status, TicketStatus::Pending);
    assert_eq!(stored(&pool, user).await.unwrap().len(), 1);
}

/// A notify subscription turns into a real buying request on the next upsert
/// (one row per user+match, the kind switch replaces the payload columns).
#[sqlx::test]
async fn notify_switches_to_a_buying_kind_in_place(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;

    upsert(&pool, user, 42, &TicketRequestInput::Notify)
        .await
        .unwrap();
    let view = upsert(&pool, user, 42, &duo(9000)).await.unwrap();

    assert_eq!(view.kind, TicketKind::Duo);
    assert_eq!(view.max_price_cents, Some(9000));
}

/// `pending_requesters` lists only the explicit alert subscriptions
/// (`kind = 'notify'`): buying kinds (Single/Duo/Group) are never alert
/// candidates, ordered by user id, with contact info and channel gates.
#[sqlx::test]
async fn pending_requesters_lists_only_notify_subscriptions(pool: SqlitePool) {
    let first = insert_active_user(&pool, "a@example.com").await;
    let second = insert_active_user(&pool, "b@example.com").await;
    let third = insert_active_user(&pool, "c@example.com").await;
    let fourth = insert_active_user(&pool, "d@example.com").await;

    upsert(&pool, second, 11877, &duo(9000)).await.unwrap();
    upsert(&pool, first, 11877, &single(2, 4500)).await.unwrap();
    upsert(&pool, third, 11877, &group(6)).await.unwrap();
    upsert(&pool, fourth, 11877, &TicketRequestInput::Notify)
        .await
        .unwrap();
    upsert(&pool, fourth, 42, &duo(5000)).await.unwrap();
    sqlx::query("UPDATE users SET telegram_id = '123' WHERE id = ?")
        .bind(fourth)
        .execute(&pool)
        .await
        .unwrap();

    let requesters = pending_requesters(&pool, 11877).await.unwrap();
    // Exactly one candidate: the notify subscriber. The three buying kinds on
    // the same match are excluded.
    assert_eq!(requesters.len(), 1);
    assert_eq!(requesters[0].user_id, fourth);

    assert_eq!(requesters[0].email, "d@example.com");
    assert_eq!(requesters[0].telegram_id.as_deref(), Some("123"));
    assert!(requesters[0].notify_email && requesters[0].notify_telegram);

    // A notify-only subscription is an alert candidate with no buying payload.
    assert_eq!(requesters[0].kind, TicketKind::Notify);
    assert_eq!(requesters[0].quantity, None);
    assert_eq!(requesters[0].max_price_cents, None);
    assert_eq!(requesters[0].places, None);

    // A buying request on another match (same user, match 42) never leaks in.
    assert!(pending_requesters(&pool, 42).await.unwrap().is_empty());
}

/// Non-pending notify subscriptions are not alert candidates.
#[sqlx::test]
async fn pending_requesters_skips_non_pending_requests(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(&pool, user, 11877, &TicketRequestInput::Notify)
        .await
        .unwrap();
    sqlx::query("UPDATE ticket_requests SET status = 'accepted'")
        .execute(&pool)
        .await
        .unwrap();

    assert!(pending_requesters(&pool, 11877).await.unwrap().is_empty());
}

/// Match scoping: alert subscriptions on other matches never leak in.
#[sqlx::test]
async fn pending_requesters_is_scoped_to_the_match(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(&pool, user, 42, &TicketRequestInput::Notify)
        .await
        .unwrap();
    upsert(&pool, user, 11877, &TicketRequestInput::Notify)
        .await
        .unwrap();

    let requesters = pending_requesters(&pool, 11877).await.unwrap();
    assert_eq!(requesters.len(), 1);
    assert_eq!(requesters[0].kind, TicketKind::Notify);

    // Nobody subscribed to match 999.
    assert!(pending_requesters(&pool, 999).await.unwrap().is_empty());
}

// ============================== PHASE 4B STATUS MOVES ==============================

/// `accept` moves a pending request to accepted exactly once; a second call
/// (or a request already moved) is a no-op.
#[sqlx::test]
async fn accept_moves_a_pending_request_once(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(&pool, user, 11877, &single(2, 5000)).await.unwrap();

    assert!(accept(&pool, user, 11877).await.unwrap());
    assert_eq!(
        stored(&pool, user).await.unwrap()[0].status,
        TicketStatus::Accepted
    );
    // Second close loses (the row already left pending).
    assert!(!accept(&pool, user, 11877).await.unwrap());
    assert!(!fail(&pool, user, 11877).await.unwrap());
    assert_eq!(
        stored(&pool, user).await.unwrap()[0].status,
        TicketStatus::Accepted
    );
}

/// `fail` is equally single-shot and refuses the other direction.
#[sqlx::test]
async fn fail_does_not_override_a_closed_request(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(&pool, user, 11877, &group(2)).await.unwrap();

    assert!(fail(&pool, user, 11877).await.unwrap());
    assert_eq!(
        stored(&pool, user).await.unwrap()[0].status,
        TicketStatus::Failed
    );
    assert!(!accept(&pool, user, 11877).await.unwrap());
}

/// `mark_purchased` only upgrades an accepted request and tolerates repeats.
#[sqlx::test]
async fn mark_purchased_upgrades_an_accepted_request(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(&pool, user, 11877, &single(2, 5000)).await.unwrap();

    // Pending: the bot has not added the seats yet, the user cannot confirm.
    assert!(matches!(
        mark_purchased(&pool, user, 11877).await,
        Ok(StatusOutcome::Refused)
    ));

    accept(&pool, user, 11877).await.unwrap();
    assert!(matches!(
        mark_purchased(&pool, user, 11877).await,
        Ok(StatusOutcome::Moved)
    ));
    assert_eq!(
        stored(&pool, user).await.unwrap()[0].status,
        TicketStatus::Purchased
    );

    // A double-click stays a success.
    assert!(matches!(
        mark_purchased(&pool, user, 11877).await,
        Ok(StatusOutcome::Already)
    ));

    // Purchased is terminal for the retry flow.
    assert!(matches!(
        reset(&pool, user, 11877).await,
        Ok(StatusOutcome::Refused)
    ));

    // Unknown request.
    assert!(matches!(
        mark_purchased(&pool, user, 999).await,
        Ok(StatusOutcome::NotFound)
    ));
}

/// A replacement releases holds and excludes earlier purchases from its quota.
#[sqlx::test]
async fn replacing_or_deleting_pending_orders_drops_only_unpaid_holds(pool: SqlitePool) {
    let user = insert_active_user(&pool, "change@example.com").await;
    let initial = upsert(&pool, user, 42, &single(3, 5000)).await.unwrap();
    record_offers(
        &pool,
        42,
        "SR",
        "date",
        &[resale_seat(1, "a"), resale_seat(2, "b")],
    )
    .await
    .unwrap();
    claim_seat(&pool, 42, 1, "a", user).await.unwrap();
    let id = &stored(&pool, user).await.unwrap()[0].reservations[0].id;
    ovalbot::services::tickets::confirm_pack(&pool, user, 42, id)
        .await
        .unwrap();
    claim_seat(&pool, 42, 2, "b", user).await.unwrap();
    let same = upsert(&pool, user, 42, &single(3, 5000)).await.unwrap();
    assert_eq!(initial.request_id, same.request_id);
    assert_eq!(claimed_count(&pool, 42, user).await.unwrap(), 2);
    let next = upsert(&pool, user, 42, &single(3, 6000)).await.unwrap();
    assert_ne!(next.request_id, initial.request_id);
    assert_eq!(claimed_count(&pool, 42, user).await.unwrap(), 0);
    assert!(!claim_seat(&pool, 42, 1, "a", user).await.unwrap());
    assert!(claim_seat(&pool, 42, 2, "b", user).await.unwrap());
    remove(&pool, user, 42).await.unwrap();
    let recreated = upsert(&pool, user, 42, &single(3, 6000)).await.unwrap();
    assert_ne!(next.request_id, recreated.request_id);
    assert!(claim_seat(&pool, 42, 2, "b", user).await.unwrap());
}

/// A paid first wave survives an expired second wave and an explicit retry.
#[sqlx::test]
async fn partial_payment_survives_expiry(pool: SqlitePool) {
    use ovalbot::services::tickets::{confirm_pack, expire_unpaid};
    let user = insert_active_user(&pool, "partial@example.com").await;
    upsert(&pool, user, 42, &single(2, 5000)).await.unwrap();
    record_offers(
        &pool,
        42,
        "SR",
        "date",
        &[resale_seat(1, "a"), resale_seat(2, "b")],
    )
    .await
    .unwrap();
    claim_seat(&pool, 42, 1, "a", user).await.unwrap();
    let first = &stored(&pool, user).await.unwrap()[0].reservations[0];
    assert!(matches!(
        confirm_pack(&pool, user, 42, &first.id).await.unwrap(),
        StatusOutcome::Moved
    ));
    assert!(matches!(
        confirm_pack(&pool, user, 42, &first.id).await.unwrap(),
        StatusOutcome::Already
    ));
    claim_seat(&pool, 42, 2, "b", user).await.unwrap();
    accept(&pool, user, 42).await.unwrap();
    let second = &stored(&pool, user).await.unwrap()[0].reservations[0];
    sqlx::query("UPDATE ticket_offers SET expires_at=unixepoch() WHERE purchased_at IS NULL")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(expire_unpaid(&pool).await.unwrap(), 1);
    assert_eq!(expire_unpaid(&pool).await.unwrap(), 0);
    let row = &stored(&pool, user).await.unwrap()[0];
    assert_eq!(row.status, TicketStatus::Pending);
    assert_eq!(row.paid, 1);
    assert!(row.reservations.is_empty());
    claim_seat(&pool, 42, 2, "b", user).await.unwrap();
    assert!(matches!(
        confirm_pack(&pool, user, 42, &second.id).await.unwrap(),
        StatusOutcome::Refused
    ));
    let replacement = &stored(&pool, user).await.unwrap()[0].reservations[0];
    confirm_pack(&pool, user, 42, &replacement.id)
        .await
        .unwrap();
    assert_eq!(
        stored(&pool, user).await.unwrap()[0].status,
        TicketStatus::Purchased
    );
}

/// `reset` reopens an accepted request and releases the seats it had claimed.
#[sqlx::test]
async fn reset_releases_claims_and_returns_to_pending(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(&pool, user, 11877, &single(1, 5000)).await.unwrap();
    let seats = [resale_seat(100, "1")];
    record_offers(&pool, 11877, "Stade Rochelais", "date", &seats)
        .await
        .unwrap();
    assert!(claim_seat(&pool, 11877, 100, "1", user).await.unwrap());
    accept(&pool, user, 11877).await.unwrap();
    assert_eq!(claimed_count(&pool, 11877, user).await.unwrap(), 1);

    assert!(matches!(
        reset(&pool, user, 11877).await,
        Ok(StatusOutcome::Moved)
    ));
    assert_eq!(
        stored(&pool, user).await.unwrap()[0].status,
        TicketStatus::Pending
    );
    // The claim was released: the quota is empty and the seat is free again.
    assert_eq!(claimed_count(&pool, 11877, user).await.unwrap(), 0);
    assert!(claim_seat(&pool, 11877, 100, "1", user).await.unwrap());
}

/// A pending request is left alone by `reset`; a failed one is reopened.
#[sqlx::test]
async fn reset_pending_is_a_noop_and_failed_reopens(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(&pool, user, 11877, &single(1, 5000)).await.unwrap();
    let seats = [resale_seat(100, "1")];
    record_offers(&pool, 11877, "Stade Rochelais", "date", &seats)
        .await
        .unwrap();
    assert!(claim_seat(&pool, 11877, 100, "1", user).await.unwrap());

    // Still pending: the partial claim belongs to the running wave.
    assert!(matches!(
        reset(&pool, user, 11877).await,
        Ok(StatusOutcome::Already)
    ));
    assert_eq!(claimed_count(&pool, 11877, user).await.unwrap(), 1);

    fail(&pool, user, 11877).await.unwrap();
    assert!(matches!(
        reset(&pool, user, 11877).await,
        Ok(StatusOutcome::Moved)
    ));
    assert_eq!(
        stored(&pool, user).await.unwrap()[0].status,
        TicketStatus::Pending
    );
    assert_eq!(claimed_count(&pool, 11877, user).await.unwrap(), 0);

    // Unknown request.
    assert!(matches!(
        reset(&pool, user, 999).await,
        Ok(StatusOutcome::NotFound)
    ));
}

/// Expiring a finished match moves every open request to `expired`, releases
/// the seat claims and purges the match-scheduling subscriptions; other
/// matches and terminal `purchased` rows are untouched.
#[sqlx::test]
async fn expire_stale_expires_and_releases_claims(pool: SqlitePool) {
    let finished = 11877;
    let other = 11885;
    let pending_user = insert_active_user(&pool, "pending@example.com").await;
    let accepted_user = insert_active_user(&pool, "accepted@example.com").await;
    let failed_user = insert_active_user(&pool, "failed@example.com").await;
    let purchased_user = insert_active_user(&pool, "purchased@example.com").await;
    let later_user = insert_active_user(&pool, "later@example.com").await;

    upsert(&pool, pending_user, finished, &single(1, 5000))
        .await
        .unwrap();
    // The pending user holds a claimed seat on the finished match.
    let seats = [resale_seat(100, "1")];
    record_offers(&pool, finished, "Stade Rochelais", "date", &seats)
        .await
        .unwrap();
    assert!(claim_seat(&pool, finished, 100, "1", pending_user)
        .await
        .unwrap());

    upsert(&pool, accepted_user, finished, &single(1, 5000))
        .await
        .unwrap();
    accept(&pool, accepted_user, finished).await.unwrap();
    upsert(&pool, failed_user, finished, &single(1, 5000))
        .await
        .unwrap();
    fail(&pool, failed_user, finished).await.unwrap();
    upsert(&pool, purchased_user, finished, &single(1, 5000))
        .await
        .unwrap();
    accept(&pool, purchased_user, finished).await.unwrap();
    mark_purchased(&pool, purchased_user, finished)
        .await
        .unwrap();

    // A request on a match that is not finished stays open.
    upsert(&pool, later_user, other, &single(1, 5000))
        .await
        .unwrap();
    // A scheduling subscription on the finished match must be purged.
    ovalbot::services::notifications::subscribe(&pool, pending_user, finished)
        .await
        .unwrap();

    let expired = expire_stale(&pool, &[finished]).await.unwrap();
    assert_eq!(expired, 3);

    let views = stored(&pool, pending_user).await.unwrap();
    assert_eq!(views[0].status, TicketStatus::Expired);
    assert_eq!(
        stored(&pool, accepted_user).await.unwrap()[0].status,
        TicketStatus::Expired
    );
    assert_eq!(
        stored(&pool, failed_user).await.unwrap()[0].status,
        TicketStatus::Expired
    );
    // `purchased` survives as the record of a completed buy.
    assert_eq!(
        stored(&pool, purchased_user).await.unwrap()[0].status,
        TicketStatus::Purchased
    );
    assert_eq!(
        stored(&pool, later_user).await.unwrap()[0].status,
        TicketStatus::Pending
    );

    // The claim of the expired request was released.
    assert_eq!(
        claimed_count(&pool, finished, pending_user).await.unwrap(),
        0
    );
    assert!(claim_seat(&pool, finished, 100, "1", pending_user)
        .await
        .unwrap());

    // The scheduling subscription is gone.
    let subscriptions = list_notifications(&pool, pending_user).await;
    assert!(subscriptions.is_empty());
}

/// A second pass over the same finished matches finds nothing left to expire.
#[sqlx::test]
async fn expire_stale_is_idempotent(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(&pool, user, 11877, &single(1, 5000)).await.unwrap();

    assert_eq!(expire_stale(&pool, &[11877]).await.unwrap(), 1);
    assert_eq!(expire_stale(&pool, &[11877]).await.unwrap(), 0);
    assert_eq!(expire_stale(&pool, &[]).await.unwrap(), 0);
}
