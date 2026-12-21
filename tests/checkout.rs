//! Checkout orchestrator integration tests: flags, credentials handling,
//! progressive claims, per-wave notifications and the failure semantics — all
//! against a scripted fake shop (no network, no real billetterie).

mod common;

use std::sync::Arc;

use common::{
    insert_active_user, LoginOutcome, PackOutcome, RecordingMailer, RecordingShop,
    RecordingTelegram,
};
use ovalbot::common::crypto::SecretKey;
use ovalbot::services::accounts::shop::set_credentials;
use ovalbot::services::bot::checkout::{self, CartShop, CheckoutTarget, CART_URL};
use ovalbot::services::bot::dispatch::Dispatch;
use ovalbot::services::bot::purchases::PlanCheckout;
use ovalbot::services::calendar::CalendarService;
use ovalbot::services::channels::telegram::{RealBroadcastBotFactory, TelegramConfig};
use ovalbot::services::state::AppState;
use ovalbot::services::tickets::{
    list_for_user, upsert, TicketKind, TicketRequestInput, TicketStatus,
};
use parser::core::seat::{Seat, SeatComposition, SeatId, SeatInfo};
use sqlx::SqlitePool;

// ============================== FIXTURES ==============================

const MATCH: i64 = 11877;

/// Builds a resale seat with an explicit ticket id and category, in its own
/// 1-ticket pack (resale packs are atomic: independent test seats must not
/// share one).
fn seat(ticket_id: &str, price: &str, category: &str) -> Seat {
    seat_in(pack_of(ticket_id), ticket_id, price, category)
}

/// Builds a resale seat inside an explicit pack (pack id + ticket id).
fn seat_in(pack_id: u64, ticket_id: &str, price: &str, category: &str) -> Seat {
    Seat {
        id: SeatId {
            pack_id,
            ticket_id: ticket_id.to_string(),
        },
        seat_info: SeatInfo {
            full_name: format!("{category} Place {ticket_id}"),
            composition: SeatComposition {
                category: category.to_string(),
                bloc: "NORD".to_string(),
                row: "U".to_string(),
                seat_number: ticket_id.parse().unwrap_or(0),
            },
        },
        price: price.to_string(),
    }
}

/// Deterministic pack id for a test ticket, so each independent seat gets its
/// own pack.
fn pack_of(ticket_id: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    ticket_id.hash(&mut hasher);
    hasher.finish()
}

/// Records the seats in `ticket_offers` (the scan's `record_offers` step) so
/// `claim_seat` can win them.
async fn offered(pool: &SqlitePool, seats: &[&Seat]) {
    for seat in seats {
        sqlx::query(
            "INSERT INTO ticket_offers (match_id, title, date, pack_id, ticket_id, first_seen_at) \
             VALUES (?, 'AVIRON BAYONNAIS', 'dimanche 8 novembre à 21h05', ?, ?, ?) \
             ON CONFLICT(match_id, pack_id, ticket_id) DO NOTHING",
        )
        .bind(MATCH)
        .bind(seat.id.pack_id as i64)
        .bind(&seat.id.ticket_id)
        .bind(ovalbot::common::time::now())
        .execute(pool)
        .await
        .unwrap();
    }
}

/// A plan for one user, as the matcher would emit it.
fn plan(user_id: i64, kind: TicketKind, total: u32, seats: Vec<Seat>) -> PlanCheckout {
    PlanCheckout {
        request_id: String::new(),
        user_id,
        match_id: MATCH,
        kind,
        total,
        seats,
    }
}

/// Attach the generation that the real matcher reads when planning.
async fn execute_plans(state: &AppState, target: &CheckoutTarget, mut plans: Vec<PlanCheckout>) {
    for plan in &mut plans {
        plan.request_id = list_for_user(&state.pool, plan.user_id).await.unwrap()[0]
            .request_id
            .clone();
    }
    let alerts = Dispatch::start(state);
    checkout::execute_plans(state, target, plans, &alerts).await;
    alerts.drain().await;
}

fn target() -> CheckoutTarget {
    CheckoutTarget {
        match_id: MATCH,
        title: "AVIRON BAYONNAIS".to_string(),
        date: "dimanche 8 novembre à 21h05".to_string(),
        resale_link: "https://billetterie.staderochelais.com/fr/product/1357/revente".to_string(),
    }
}

/// Stores the user's shop credentials (encrypted with the shared test key) and
/// the given channel preferences.
async fn profile(pool: &SqlitePool, user_id: i64, email: bool, telegram: Option<&str>) {
    let key = SecretKey::from_passphrase("test-secret");
    set_credentials(pool, user_id, "shop@example.com", "shop-pw", Some(&key))
        .await
        .unwrap();
    // notify_email = email; notify_telegram = telegram.is_some()
    sqlx::query(
        "UPDATE users SET notify_email = ?, notify_telegram = ?, telegram_id = ? WHERE id = ?",
    )
    .bind(email)
    .bind(telegram.is_some())
    .bind(telegram)
    .bind(user_id)
    .execute(pool)
    .await
    .unwrap();
}

/// State with the checkout enabled and the given dry-run flag, wired to
/// recording mails/Telegram and the scripted fake shop.
fn state(
    pool: SqlitePool,
    mailer: Arc<RecordingMailer>,
    telegram: Arc<RecordingTelegram>,
    shop: Arc<dyn CartShop>,
    dry_run: bool,
) -> AppState {
    AppState {
        orders: Default::default(),
        pool,
        mailer,
        telegram,
        telegram_config: TelegramConfig::default(),
        calendar: Arc::new(CalendarService::new()),
        shop_key: Some(SecretKey::from_passphrase("test-secret")),
        broadcast_bot_key: Some(SecretKey::for_broadcast_bot("test-secret")),
        broadcast_bot_factory: Arc::new(RealBroadcastBotFactory),
        cart_enabled: true,
        cart_dry_run: dry_run,
        cart_shop: shop,
        rate_limiter: Arc::new(ovalbot::services::rate_limit::RateLimiter::new()),
        proxy_trusted: false,
    }
}

async fn status(pool: &SqlitePool, user_id: i64) -> TicketStatus {
    list_for_user(pool, user_id)
        .await
        .unwrap()
        .into_iter()
        .find(|request| request.match_id == MATCH)
        .expect("request missing")
        .status
}

async fn claimed(pool: &SqlitePool, user_id: i64) -> i64 {
    ovalbot::services::bot::purchases::claimed_count(pool, MATCH, user_id)
        .await
        .unwrap()
}

// ============================== FLAGS & CREDENTIALS ==============================

#[sqlx::test]
async fn replaced_plan_cannot_touch_the_shop(pool: SqlitePool) {
    let user = insert_active_user(&pool, "stale@example.com").await;
    profile(&pool, user, true, None).await;
    let original = upsert(&pool, user, MATCH, &TicketRequestInput::Group { places: 4 })
        .await
        .unwrap();
    let mut stale = plan(
        user,
        TicketKind::Group,
        4,
        vec![seat("s1", "15.00", "PELOUSE")],
    );
    stale.request_id = original.request_id;
    upsert(&pool, user, MATCH, &TicketRequestInput::Group { places: 3 })
        .await
        .unwrap();
    let shop = Arc::new(RecordingShop::new());
    let state = state(
        pool.clone(),
        Arc::new(RecordingMailer::new()),
        Arc::new(RecordingTelegram::new()),
        shop.clone(),
        false,
    );
    let alerts = Dispatch::start(&state);
    checkout::execute_plans(&state, &target(), vec![stale], &alerts).await;
    alerts.drain().await;
    assert!(shop.logins.lock().unwrap().is_empty());
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
    let guard = state.orders.acquire(user, MATCH).unwrap();
    assert!(state.orders.acquire(user, MATCH).is_err());
    assert!(state.orders.acquire(user, MATCH + 1).is_ok());
    drop(guard);
    assert!(state.orders.acquire(user, MATCH).is_ok());
}

// Dry-run: the plan is logged, the shop is never contacted, nothing is
// claimed and nobody is notified — the request keeps waiting.
#[sqlx::test]
async fn dry_run_does_not_touch_the_shop(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 1,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, None).await;
    let s = seat("s1", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        true,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(user, TicketKind::Single, 1, vec![s.clone()])],
    )
    .await;

    assert!(shop.logins.lock().unwrap().is_empty());
    assert!(mailer.cart_alerts.lock().unwrap().is_empty());
    assert!(telegram.messages.lock().unwrap().is_empty());
    assert_eq!(claimed(&pool, user).await, 0);
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
}

// A user without stored credentials cannot be served: no login attempt, no
// notification, the request stays pending.
#[sqlx::test]
async fn no_credentials_skips_the_plan(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 1,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(
            user,
            TicketKind::Single,
            1,
            vec![seat("s1", "45.00", "CATÉGORIE 3")],
        )],
    )
    .await;

    assert!(shop.logins.lock().unwrap().is_empty());
    assert!(mailer.cart_alerts.lock().unwrap().is_empty());
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
}

// A rotated SECRET_KEY (stored cipher unreadable) skips the plan too.
#[sqlx::test]
async fn unreadable_credentials_skip_the_plan(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 1,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    let key = SecretKey::from_passphrase("the-key-used-to-store");
    set_credentials(&pool, user, "shop@example.com", "shop-pw", Some(&key))
        .await
        .unwrap();

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let mut state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );
    state.shop_key = Some(SecretKey::from_passphrase("a-different-key"));

    execute_plans(
        &state,
        &target(),
        vec![plan(
            user,
            TicketKind::Single,
            1,
            vec![seat("s1", "45.00", "CATÉGORIE 3")],
        )],
    )
    .await;

    assert!(shop.logins.lock().unwrap().is_empty());
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
}

// A dry run tolerates an unreadable vault (missing/rotated SECRET_KEY): it
// only reports the credential state, never touches the shop.
#[sqlx::test]
async fn dry_run_without_vault_stays_quiet(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 1,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    let key = SecretKey::from_passphrase("the-key-used-to-store");
    set_credentials(&pool, user, "shop@example.com", "shop-pw", Some(&key))
        .await
        .unwrap();

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let mut state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        true,
    );
    state.shop_key = None;

    execute_plans(
        &state,
        &target(),
        vec![plan(
            user,
            TicketKind::Single,
            1,
            vec![seat("s1", "45.00", "CATÉGORIE 3")],
        )],
    )
    .await;

    assert!(shop.logins.lock().unwrap().is_empty());
    assert!(mailer.cart_alerts.lock().unwrap().is_empty());
    assert!(telegram.messages.lock().unwrap().is_empty());
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
}

// ============================== HAPPY PATHS ==============================

// A wave that completes a Single order: claim recorded, request accepted,
// one cart notification per channel.
#[sqlx::test]
async fn blocked_mail_does_not_delay_the_second_order(pool: SqlitePool) {
    use tokio::time::{timeout, Duration};
    let mailer = Arc::new(RecordingMailer {
        cart_gate: Some(tokio::sync::Semaphore::new(0)),
        ..RecordingMailer::new()
    });
    let state = state(
        pool.clone(),
        mailer.clone(),
        Arc::new(RecordingTelegram::new()),
        Arc::new(RecordingShop::new()),
        false,
    );
    let mut plans = Vec::new();
    let mut users = Vec::new();
    for id in ["1", "2"] {
        let user = insert_active_user(&pool, &format!("u{id}@example.com")).await;
        users.push(user);
        profile(&pool, user, true, None).await;
        let order = upsert(
            &pool,
            user,
            MATCH,
            &TicketRequestInput::Single {
                quantity: 1,
                max_price_cents: 5000,
            },
        )
        .await
        .unwrap();
        let ticket = seat(id, "45.00", "A");
        offered(&pool, &[&ticket]).await;
        let mut next = plan(user, TicketKind::Single, 1, vec![ticket]);
        next.request_id = order.request_id;
        plans.push(next);
    }
    let alerts = Dispatch::start(&state);
    let limit = Duration::from_secs(3);
    timeout(
        limit,
        checkout::execute_plans(&state, &target(), plans, &alerts),
    )
    .await
    .unwrap();
    for user in users {
        assert_eq!(status(&pool, user).await, TicketStatus::Accepted);
    }
    assert!(mailer.cart_alerts.lock().unwrap().is_empty());
    let gate = mailer.cart_gate.as_ref().unwrap();
    gate.add_permits(2);
    timeout(limit, alerts.drain()).await.unwrap();
    let sent = mailer.cart_alerts.lock().unwrap();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].0, "u1@example.com");
    assert_eq!(sent[1].0, "u2@example.com");
}

#[sqlx::test]
async fn completed_wave_claims_accepts_and_notifies(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 1,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, Some("chat-42")).await;
    let s = seat("s1", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(user, TicketKind::Single, 1, vec![s.clone()])],
    )
    .await;

    // The shop was driven exactly once, with the decrypted credentials.
    assert_eq!(
        *shop.logins.lock().unwrap(),
        vec!["shop@example.com".to_string()]
    );
    assert_eq!(*shop.added.lock().unwrap(), vec!["s1".to_string()]);

    // Claim recorded and the order closed as accepted.
    assert_eq!(claimed(&pool, user).await, 1);
    assert_eq!(status(&pool, user).await, TicketStatus::Accepted);

    // One cart alert on each configured channel.
    let mails = mailer.cart_alerts.lock().unwrap();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].0, "a@example.com");
    assert_eq!(mails[0].1.added, 1);
    assert_eq!(mails[0].1.claimed, 1);
    assert_eq!(mails[0].1.total, 1);
    assert!(!mails[0].1.failed);
    assert_eq!(mails[0].1.cart_link, CART_URL);
    assert_eq!(mails[0].1.match_link, target().resale_link);
    let messages = telegram.messages.lock().unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].0, "chat-42");
    assert!(messages[0].1.contains("1/1"));
}

// A 2-ticket pack is atomic: one add-to-cart call carries both tickets and both
// claims are recorded, closing the order.
#[sqlx::test]
async fn wave_adds_a_two_ticket_pack_in_one_post(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 2,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, None).await;
    let first = seat_in(34709, "50636", "44.00", "CATÉGORIE 4");
    let second = seat_in(34709, "50639", "44.00", "CATÉGORIE 4");
    offered(&pool, &[&first, &second]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(
            user,
            TicketKind::Single,
            2,
            vec![first.clone(), second.clone()],
        )],
    )
    .await;

    // One POST for the whole pack, carrying both tickets.
    let packs = { shop.packs.lock().unwrap().clone() };
    assert_eq!(packs.len(), 1, "one add-to-cart call per pack");
    assert_eq!(packs[0].0, 34709);
    assert_eq!(packs[0].1, vec!["50636".to_string(), "50639".to_string()]);

    assert_eq!(claimed(&pool, user).await, 2);
    assert_eq!(status(&pool, user).await, TicketStatus::Accepted);
    let mails = mailer.cart_alerts.lock().unwrap();
    assert_eq!(mails.len(), 1);
    assert_eq!(
        (mails[0].1.added, mails[0].1.claimed, mails[0].1.total),
        (2, 2, 2)
    );
    assert!(!mails[0].1.failed);
}

// A progressive wave on a 4-place Group order: 2 seats claimed, request still
// pending, notification carries the 2/4 progress.
#[sqlx::test]
async fn partial_wave_stays_pending_with_progress(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(&pool, user, MATCH, &TicketRequestInput::Group { places: 4 })
        .await
        .unwrap();
    profile(&pool, user, true, None).await;
    let p1 = seat("p1", "15.00", "Pelouse");
    let p2 = seat("p2", "15.00", "Pelouse");
    offered(&pool, &[&p1, &p2]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(
            user,
            TicketKind::Group,
            4,
            vec![p1.clone(), p2.clone()],
        )],
    )
    .await;

    assert_eq!(claimed(&pool, user).await, 2);
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
    let mails = mailer.cart_alerts.lock().unwrap();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].1.added, 2);
    assert_eq!(mails[0].1.claimed, 2);
    assert_eq!(mails[0].1.total, 4);
}

// Two waves fill the order: the second one reaches 4/4 and closes it.
#[sqlx::test]
async fn progressive_waves_complete_the_order(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(&pool, user, MATCH, &TicketRequestInput::Group { places: 4 })
        .await
        .unwrap();
    profile(&pool, user, true, None).await;
    let (p1, p2) = (
        seat("p1", "15.00", "Pelouse"),
        seat("p2", "15.00", "Pelouse"),
    );
    let (p3, p4) = (
        seat("p3", "15.00", "Pelouse"),
        seat("p4", "15.00", "Pelouse"),
    );
    offered(&pool, &[&p1, &p2, &p3, &p4]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(
            user,
            TicketKind::Group,
            4,
            vec![p1.clone(), p2.clone()],
        )],
    )
    .await;
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);

    execute_plans(
        &state,
        &target(),
        vec![plan(
            user,
            TicketKind::Group,
            4,
            vec![p3.clone(), p4.clone()],
        )],
    )
    .await;
    assert_eq!(claimed(&pool, user).await, 4);
    assert_eq!(status(&pool, user).await, TicketStatus::Accepted);

    // One notification per wave.
    let mails = mailer.cart_alerts.lock().unwrap();
    assert_eq!(mails.len(), 2);
    assert_eq!(
        (mails[0].1.added, mails[0].1.claimed, mails[0].1.total),
        (2, 2, 4)
    );
    // The completing wave still reports its own delta, but the progress is the
    // cumulative cart content.
    assert_eq!(
        (mails[1].1.added, mails[1].1.claimed, mails[1].1.total),
        (2, 4, 4)
    );
}

// A later wave only adds one seat: the alert must show the cart content (2/4),
// never the wave delta as the progress.
#[sqlx::test]
async fn second_wave_reports_the_cart_content(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(&pool, user, MATCH, &TicketRequestInput::Group { places: 4 })
        .await
        .unwrap();
    profile(&pool, user, true, None).await;
    let (p1, p2, p3) = (
        seat("p1", "15.00", "Pelouse"),
        seat("p2", "15.00", "Pelouse"),
        seat("p3", "15.00", "Pelouse"),
    );
    offered(&pool, &[&p1, &p2, &p3]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(user, TicketKind::Group, 4, vec![p1.clone()])],
    )
    .await;
    execute_plans(
        &state,
        &target(),
        vec![plan(
            user,
            TicketKind::Group,
            4,
            vec![p2.clone(), p3.clone()],
        )],
    )
    .await;

    assert_eq!(claimed(&pool, user).await, 3);
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
    let mails = mailer.cart_alerts.lock().unwrap();
    assert_eq!(mails.len(), 2);
    assert_eq!(
        (mails[0].1.added, mails[0].1.claimed, mails[0].1.total),
        (1, 1, 4)
    );
    assert_eq!(
        (mails[1].1.added, mails[1].1.claimed, mails[1].1.total),
        (2, 3, 4)
    );
    assert_eq!(mails[1].1.progress(), "3/4");
}

// ============================== FAILURES ==============================

// SeatGone is resale churn: the seat is skipped, the others are added and the
// request stays pending for the next wave.
#[sqlx::test]
async fn seat_gone_is_tolerated(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 2,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, None).await;
    let s1 = seat("s1", "45.00", "CATÉGORIE 3");
    let s2 = seat("s2", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s1, &s2]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(
        RecordingShop::new().with_outcomes(vec![PackOutcome::Added, PackOutcome::SeatGone]),
    );
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(
            user,
            TicketKind::Single,
            2,
            vec![s1.clone(), s2.clone()],
        )],
    )
    .await;

    assert_eq!(claimed(&pool, user).await, 1);
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
    let mails = mailer.cart_alerts.lock().unwrap();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].1.added, 1);
    assert_eq!(mails[0].1.claimed, 1);
    assert!(!mails[0].1.failed);
}

// A missing add-to-cart context (BigPipe page without its machinery) is churn:
// what was already added is reported and the request keeps waiting.
#[sqlx::test]
async fn missing_context_keeps_request_pending(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 2,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, None).await;
    let s1 = seat("s1", "45.00", "CATÉGORIE 3");
    let s2 = seat("s2", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s1, &s2]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(
        RecordingShop::new().with_outcomes(vec![PackOutcome::Added, PackOutcome::MissingContext]),
    );
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(
            user,
            TicketKind::Single,
            2,
            vec![s1.clone(), s2.clone()],
        )],
    )
    .await;

    assert_eq!(claimed(&pool, user).await, 1);
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
    let mails = mailer.cart_alerts.lock().unwrap();
    assert_eq!(mails.len(), 1);
    assert!(!mails[0].1.failed);
    assert_eq!(mails[0].1.added, 1);
    assert_eq!(mails[0].1.claimed, 1);
}

// An expired form mid-wave postpones the rest: what was added is reported and
// the request keeps waiting (no terminal failure).
#[sqlx::test]
async fn expired_form_keeps_request_pending(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 2,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, None).await;
    let s1 = seat("s1", "45.00", "CATÉGORIE 3");
    let s2 = seat("s2", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s1, &s2]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(
        RecordingShop::new().with_outcomes(vec![PackOutcome::Added, PackOutcome::ExpiredForm]),
    );
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(
            user,
            TicketKind::Single,
            2,
            vec![s1.clone(), s2.clone()],
        )],
    )
    .await;

    assert_eq!(claimed(&pool, user).await, 1);
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
    let mails = mailer.cart_alerts.lock().unwrap();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].1.added, 1);
    assert_eq!(mails[0].1.claimed, 1);
    assert!(!mails[0].1.failed);
}

// A transport error mid-wave is retried later too: same silent postponement.
#[sqlx::test]
async fn network_error_keeps_request_pending(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 2,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, None).await;
    let s1 = seat("s1", "45.00", "CATÉGORIE 3");
    let s2 = seat("s2", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s1, &s2]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(
        RecordingShop::new().with_outcomes(vec![PackOutcome::Added, PackOutcome::Network]),
    );
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(
            user,
            TicketKind::Single,
            2,
            vec![s1.clone(), s2.clone()],
        )],
    )
    .await;

    assert_eq!(claimed(&pool, user).await, 1);
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
    let mails = mailer.cart_alerts.lock().unwrap();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].1.added, 1);
    assert_eq!(mails[0].1.claimed, 1);
    assert!(!mails[0].1.failed);
}

// A refused login is terminal: the request fails and the user is told.
#[sqlx::test]
async fn login_failure_marks_failed(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 1,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, Some("chat-7")).await;
    let s1 = seat("s1", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s1]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new().refusing());
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(user, TicketKind::Single, 1, vec![s1.clone()])],
    )
    .await;

    assert_eq!(
        *shop.logins.lock().unwrap(),
        vec!["shop@example.com".to_string()]
    );
    assert_eq!(status(&pool, user).await, TicketStatus::Failed);
    let mails = mailer.cart_alerts.lock().unwrap();
    assert_eq!(mails.len(), 1);
    assert!(mails[0].1.failed);
    assert_eq!(mails[0].1.added, 0);
    assert_eq!(mails[0].1.claimed, 0);
    assert_eq!(telegram.messages.lock().unwrap().len(), 1);
}

// A refused login after a successful wave reports the cart content, not the
// zero delta of the failed run.
#[sqlx::test]
async fn refused_login_reports_the_cart_content(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(&pool, user, MATCH, &TicketRequestInput::Group { places: 4 })
        .await
        .unwrap();
    profile(&pool, user, true, None).await;
    let (p1, p2, p3) = (
        seat("p1", "15.00", "Pelouse"),
        seat("p2", "15.00", "Pelouse"),
        seat("p3", "15.00", "Pelouse"),
    );
    offered(&pool, &[&p1, &p2, &p3]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());

    // First wave: two seats land in the cart.
    let working = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        Arc::new(RecordingShop::new()),
        false,
    );
    execute_plans(
        &working,
        &target(),
        vec![plan(
            user,
            TicketKind::Group,
            4,
            vec![p1.clone(), p2.clone()],
        )],
    )
    .await;

    // Second wave: the shop refuses the login, the request is closed failed.
    let refusing = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        Arc::new(RecordingShop::new().refusing()),
        false,
    );
    execute_plans(
        &refusing,
        &target(),
        vec![plan(user, TicketKind::Group, 4, vec![p3.clone()])],
    )
    .await;

    assert_eq!(status(&pool, user).await, TicketStatus::Failed);
    assert_eq!(claimed(&pool, user).await, 2);
    let mails = mailer.cart_alerts.lock().unwrap();
    assert_eq!(mails.len(), 2);
    assert!(mails[1].1.failed);
    assert_eq!(
        (mails[1].1.added, mails[1].1.claimed, mails[1].1.total),
        (0, 2, 4)
    );
    assert_eq!(mails[1].1.progress(), "2/4");
}

// A waiting queue at login is site churn: the wave gives up quietly, nothing is
// claimed, nobody is notified, and the request stays pending.
#[sqlx::test]
async fn login_waiting_queue_keeps_request_pending(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 1,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, Some("chat-7")).await;
    let s1 = seat("s1", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s1]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new().unavailable(LoginOutcome::Queue));
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(user, TicketKind::Single, 1, vec![s1.clone()])],
    )
    .await;

    assert_eq!(shop.logins.lock().unwrap().len(), 1);
    assert_eq!(claimed(&pool, user).await, 0);
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
    assert!(mailer.cart_alerts.lock().unwrap().is_empty());
    assert!(telegram.messages.lock().unwrap().is_empty());
}

// A network error at login is retried later too: same pending, same silence.
#[sqlx::test]
async fn login_network_error_keeps_request_pending(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 1,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, Some("chat-7")).await;
    let s1 = seat("s1", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s1]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new().unavailable(LoginOutcome::Network));
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(user, TicketKind::Single, 1, vec![s1.clone()])],
    )
    .await;

    assert_eq!(shop.logins.lock().unwrap().len(), 1);
    assert_eq!(claimed(&pool, user).await, 0);
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
    assert!(mailer.cart_alerts.lock().unwrap().is_empty());
    assert!(telegram.messages.lock().unwrap().is_empty());
}

// A wave where every seat vanished sends nothing (nothing to pay).
#[sqlx::test]
async fn all_seats_gone_sends_no_notification(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 1,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, Some("chat-7")).await;
    let s1 = seat("s1", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s1]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new().with_outcomes(vec![PackOutcome::SeatGone]));
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(user, TicketKind::Single, 1, vec![s1.clone()])],
    )
    .await;

    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
    assert!(mailer.cart_alerts.lock().unwrap().is_empty());
    assert!(telegram.messages.lock().unwrap().is_empty());
}

// Both channels muted: leave the order pending without logging in.
#[sqlx::test]
async fn muted_channels_receive_nothing(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 1,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, false, None).await;
    let s1 = seat("s1", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s1]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(user, TicketKind::Single, 1, vec![s1.clone()])],
    )
    .await;

    assert_eq!(claimed(&pool, user).await, 0);
    assert!(shop.logins.lock().unwrap().is_empty());
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
    assert!(mailer.cart_alerts.lock().unwrap().is_empty());
    assert!(telegram.messages.lock().unwrap().is_empty());
}

// A duo plan is one atomic pack: a single add-to-cart call adds both tickets,
// the request closes as accepted (2/2) and the wave alert reports the pair.
#[sqlx::test]
async fn a_duo_plan_adds_the_whole_pack(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Duo {
            max_price_cents: 4900,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, None).await;
    let a = seat_in(9100, "19", "49.00", "CATÉGORIE 3");
    let b = seat_in(9100, "21", "49.00", "CATÉGORIE 3");
    offered(&pool, &[&a, &b]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(user, TicketKind::Duo, 2, vec![a.clone(), b.clone()])],
    )
    .await;

    assert_eq!(claimed(&pool, user).await, 2);
    assert_eq!(status(&pool, user).await, TicketStatus::Accepted);

    let packs = shop.packs.lock().unwrap();
    assert_eq!(packs.len(), 1, "one POST for the whole pack");
    assert_eq!(packs[0].0, 9100);
    assert_eq!(packs[0].1, vec!["19".to_string(), "21".to_string()]);

    let mails = mailer.cart_alerts.lock().unwrap();
    assert_eq!(mails.len(), 1);
    assert_eq!(
        (mails[0].1.added, mails[0].1.claimed, mails[0].1.total),
        (2, 2, 2)
    );
}

#[sqlx::test]
async fn second_ticket_sql_error_rolls_back_duo(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Duo {
            max_price_cents: 4900,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, None).await;
    let a = seat_in(9100, "19", "49.00", "CATÉGORIE 3");
    let b = seat_in(9100, "21", "49.00", "CATÉGORIE 3");
    offered(&pool, &[&a, &b]).await;

    sqlx::query("CREATE TRIGGER reject_second BEFORE UPDATE OF claimed_by ON ticket_offers WHEN NEW.ticket_id='21' AND NEW.claimed_by IS NOT NULL BEGIN SELECT RAISE(ABORT,'second ticket'); END").execute(&pool).await.unwrap();
    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(user, TicketKind::Duo, 2, vec![a.clone(), b.clone()])],
    )
    .await;

    assert_eq!(claimed(&pool, user).await, 0);
    assert_eq!(shop.packs.lock().unwrap()[0].1, ["19", "21"]);
    assert_eq!(status(&pool, user).await, TicketStatus::Failed);
}

#[sqlx::test]
async fn unknown_verdict_stops_wave_without_claims(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 2,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, None).await;
    let s1 = seat("s1", "45.00", "CATÉGORIE 3");
    let s2 = seat("s2", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s1, &s2]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(
        RecordingShop::new().with_outcomes(vec![PackOutcome::UnknownVerdict, PackOutcome::Added]),
    );
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(
            user,
            TicketKind::Single,
            2,
            vec![s1.clone(), s2.clone()],
        )],
    )
    .await;

    assert_eq!(claimed(&pool, user).await, 0);
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
    assert!(mailer.cart_alerts.lock().unwrap().is_empty());
    assert_eq!(shop.packs.lock().unwrap().len(), 1);
}

/// Complete one reservation with email accepted and Telegram unavailable.
async fn interrupted_delivery(pool: &SqlitePool) -> (AppState, i64, Arc<RecordingMailer>) {
    let user = insert_active_user(pool, "a@example.com").await;
    upsert(
        pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 1,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(pool, user, true, Some("chat-42")).await;
    let s = seat("s1", "45.00", "CATÉGORIE 3");
    offered(pool, &[&s]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram {
        fail_html: true,
        ..RecordingTelegram::new()
    });
    let shop = Arc::new(RecordingShop::new());
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    execute_plans(
        &state,
        &target(),
        vec![plan(user, TicketKind::Single, 1, vec![s.clone()])],
    )
    .await;

    assert_eq!(mailer.cart_alerts.lock().unwrap().len(), 1);
    let pending: Vec<(String, i64)> =
        sqlx::query_as("SELECT channel,attempts FROM cart_notifications")
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(pending, vec![("telegram".into(), 1)]);
    (state, user, mailer)
}

/// Restart the worker after advancing the persisted retry deadline.
async fn recover(mut state: AppState) -> usize {
    let telegram = Arc::new(RecordingTelegram::new());
    state.telegram = telegram.clone();
    sqlx::query("UPDATE cart_notifications SET due=0")
        .execute(&state.pool)
        .await
        .unwrap();
    Dispatch::start(&state).drain().await;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cart_notifications")
        .fetch_one(&state.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    let sent = telegram.messages.lock().unwrap().len();
    sent
}

#[sqlx::test]
async fn restart_retries_only_failed_channel(pool: SqlitePool) {
    let (state, _, mailer) = interrupted_delivery(&pool).await;
    assert_eq!(recover(state).await, 1);
    assert_eq!(mailer.cart_alerts.lock().unwrap().len(), 1);
}

#[sqlx::test]
async fn expired_cart_is_not_replayed(pool: SqlitePool) {
    let (state, _, _) = interrupted_delivery(&pool).await;
    sqlx::query("UPDATE ticket_offers SET expires_at=unixepoch()")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(recover(state).await, 0);
}

#[sqlx::test]
async fn paid_cart_is_not_replayed(pool: SqlitePool) {
    let (state, user, _) = interrupted_delivery(&pool).await;
    let id: String = sqlx::query_scalar("SELECT reservation_id FROM cart_notifications")
        .fetch_one(&pool)
        .await
        .unwrap();
    ovalbot::services::tickets::confirm_pack(&pool, user, MATCH, &id)
        .await
        .unwrap();
    assert_eq!(recover(state).await, 0);
}

#[sqlx::test]
async fn disabled_transport_cannot_authorize_checkout(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 1,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, None).await;
    let s1 = seat("s1", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s1]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let mut state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    state.mailer = Arc::new(ovalbot::services::channels::mailer::NoopMailer);
    execute_plans(
        &state,
        &target(),
        vec![plan(user, TicketKind::Single, 1, vec![s1.clone()])],
    )
    .await;

    assert_eq!(claimed(&pool, user).await, 0);
    assert!(shop.logins.lock().unwrap().is_empty());
    assert_eq!(status(&pool, user).await, TicketStatus::Pending);
    assert!(mailer.cart_alerts.lock().unwrap().is_empty());
    assert!(telegram.messages.lock().unwrap().is_empty());
}

#[sqlx::test]
async fn outbox_failure_rolls_back_local_claim(pool: SqlitePool) {
    let user = insert_active_user(&pool, "a@example.com").await;
    upsert(
        &pool,
        user,
        MATCH,
        &TicketRequestInput::Single {
            quantity: 1,
            max_price_cents: 5000,
        },
    )
    .await
    .unwrap();
    profile(&pool, user, true, None).await;
    let s1 = seat("s1", "45.00", "CATÉGORIE 3");
    offered(&pool, &[&s1]).await;

    let mailer = Arc::new(RecordingMailer::new());
    let telegram = Arc::new(RecordingTelegram::new());
    let shop = Arc::new(RecordingShop::new());
    let state = state(
        pool.clone(),
        mailer.clone(),
        telegram.clone(),
        shop.clone(),
        false,
    );

    sqlx::query("CREATE TRIGGER reject_delivery BEFORE INSERT ON cart_notifications BEGIN SELECT RAISE(ABORT,'offline'); END").execute(&pool).await.unwrap();
    execute_plans(
        &state,
        &target(),
        vec![plan(user, TicketKind::Single, 1, vec![s1.clone()])],
    )
    .await;

    assert_eq!(claimed(&pool, user).await, 0);
    assert_eq!(status(&pool, user).await, TicketStatus::Failed);
    assert_eq!(shop.packs.lock().unwrap().len(), 1);
}
