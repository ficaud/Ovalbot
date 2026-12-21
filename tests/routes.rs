mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::Router;
use calendar::{Event, MatchStatus, TeamType};
use common::{
    home_event, insert_active_user, insert_session, insert_user, insert_user_with_password,
    test_state, test_state_with,
};
use ovalbot::common::crypto::{decrypt, SecretKey};
use ovalbot::common::models::{Role, Status};
use ovalbot::services::bot::purchases::claim_seat;
use ovalbot::services::channels::mailer::NoopMailer;
use ovalbot::services::channels::telegram::{create_link_token, NoopTelegram, TelegramConfig};
use ovalbot::services::tickets::record_offers;
use parser::core::seat::{Seat, SeatComposition, SeatId, SeatInfo};
use serde_json::{json, Value};
use sqlx::SqlitePool;
use tower::ServiceExt;

fn app(pool: SqlitePool) -> Router {
    ovalbot::app(test_state(pool))
}

/// Builds the router over a pre-loaded calendar: `sync` fetches the live LNR
/// pages, so fixtures inject their events into the cache up front.
fn app_with_calendar(pool: SqlitePool, events: Vec<Event>) -> Router {
    let state = test_state(pool);
    state.calendar.seed_events(events);
    ovalbot::app(state)
}

fn app_with_telegram(pool: SqlitePool, config: TelegramConfig) -> Router {
    ovalbot::app(test_state_with(
        pool,
        Arc::new(NoopMailer),
        Arc::new(NoopTelegram),
        config,
    ))
}

async fn call(app: &Router, req: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, headers, bytes.to_vec())
}

fn request(method: &str, uri: &str, cookie: Option<&str>, body: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    let body = match body {
        Some(value) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(serde_json::to_vec(&value).unwrap())
        }
        None => Body::empty(),
    };
    builder.body(body).unwrap()
}

fn cookie_for(session: &str) -> String {
    format!("session={session}")
}

fn json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap()
}

async fn session_cookie(pool: &SqlitePool, status: Status, role: Role) -> String {
    let id = insert_user(pool, "user@example.com", status, role).await;
    let session = insert_session(pool, id, &ovalbot::common::time::in_days(1)).await;
    cookie_for(&session)
}

// ---- auth ----

#[sqlx::test]
async fn version_returns_package_version(pool: SqlitePool) {
    let (status, _, body) = call(&app(pool), request("GET", "/api/version", None, None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body)["version"], env!("CARGO_PKG_VERSION"));
}

#[sqlx::test]
async fn register_creates_active_user(pool: SqlitePool) {
    let (status, _, body) = call(
        &app(pool.clone()),
        request(
            "POST",
            "/api/register",
            None,
            Some(json!({ "email": "a@example.com", "password": "password123" })),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(json(&body)["status"], "active");
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE email = ?")
        .bind("a@example.com")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[sqlx::test]
async fn register_rejects_invalid_email(pool: SqlitePool) {
    let (status, _, body) = call(
        &app(pool),
        request(
            "POST",
            "/api/register",
            None,
            Some(json!({ "email": "nope", "password": "password123" })),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json(&body)["error"], "invalid_email");
}

#[sqlx::test]
async fn register_rejects_short_password(pool: SqlitePool) {
    let (status, _, body) = call(
        &app(pool),
        request(
            "POST",
            "/api/register",
            None,
            Some(json!({ "email": "a@example.com", "password": "short" })),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json(&body)["error"], "invalid_password");
}

#[sqlx::test]
async fn register_rejects_duplicate_email(pool: SqlitePool) {
    common::insert_active_user(&pool, "a@example.com").await;
    let (status, _, body) = call(
        &app(pool),
        request(
            "POST",
            "/api/register",
            None,
            Some(json!({ "email": "a@example.com", "password": "password123" })),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&body)["error"], "email_taken");
}

#[sqlx::test]
async fn register_waitlists_after_limit(pool: SqlitePool) {
    for i in 0..ovalbot::services::accounts::waitlist::ACTIVE_LIMIT {
        common::insert_active_user(&pool, &format!("a{i}@example.com")).await;
    }

    let (status, _, body) = call(
        &app(pool),
        request(
            "POST",
            "/api/register",
            None,
            Some(json!({ "email": "late@example.com", "password": "password123" })),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(json(&body)["status"], "waiting");
}

#[sqlx::test]
async fn login_sets_session_cookie(pool: SqlitePool) {
    insert_user_with_password(&pool, "a@example.com", "password123").await;

    let (status, headers, _) = call(
        &app(pool),
        request(
            "POST",
            "/api/login",
            None,
            Some(json!({ "email": "a@example.com", "password": "password123" })),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let set_cookie = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(set_cookie.starts_with("session="));
}

#[sqlx::test]
async fn login_rejects_bad_credentials(pool: SqlitePool) {
    insert_user_with_password(&pool, "a@example.com", "password123").await;

    let (status, _, body) = call(
        &app(pool),
        request(
            "POST",
            "/api/login",
            None,
            Some(json!({ "email": "a@example.com", "password": "wrongpass" })),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(json(&body)["error"], "invalid_credentials");
}

#[sqlx::test]
async fn register_is_rate_limited_per_ip(pool: SqlitePool) {
    let router = app(pool);
    let attempt = |email: &str| {
        request(
            "POST",
            "/api/register",
            None,
            Some(json!({ "email": email, "password": "password123" })),
        )
    };

    // Three attempts exhaust the register quota (outcomes do not matter).
    for email in ["a@example.com", "b@example.com", "c@example.com"] {
        let (status, _, _) = call(&router, attempt(email)).await;
        assert_ne!(status, StatusCode::TOO_MANY_REQUESTS, "{email}");
    }

    let (status, headers, body) = call(&router, attempt("d@example.com")).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(json(&body)["error"], "too_many_attempts");
    let retry_after = headers.get(header::RETRY_AFTER).unwrap().to_str().unwrap();
    assert!(retry_after.parse::<u64>().unwrap() > 0);
}

#[sqlx::test]
async fn login_is_rate_limited_after_five_refusals(pool: SqlitePool) {
    insert_user_with_password(&pool, "a@example.com", "password123").await;
    let router = app(pool);
    let attempt = || {
        request(
            "POST",
            "/api/login",
            None,
            Some(json!({ "email": "a@example.com", "password": "wrongpass" })),
        )
    };

    // Five refusals are still answered 401; the sixth is answered 429 before
    // any credential check.
    for _ in 0..5 {
        let (status, _, _) = call(&router, attempt()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, headers, body) = call(&router, attempt()).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(json(&body)["error"], "too_many_attempts");
    let retry_after = headers.get(header::RETRY_AFTER).unwrap().to_str().unwrap();
    assert!(retry_after.parse::<u64>().unwrap() > 0);
}

#[sqlx::test]
async fn a_successful_login_resets_the_refusal_count(pool: SqlitePool) {
    insert_user_with_password(&pool, "a@example.com", "password123").await;
    let router = app(pool);
    let refused = || {
        request(
            "POST",
            "/api/login",
            None,
            Some(json!({ "email": "a@example.com", "password": "wrongpass" })),
        )
    };
    let accepted = || {
        request(
            "POST",
            "/api/login",
            None,
            Some(json!({ "email": "a@example.com", "password": "password123" })),
        )
    };

    // Four refusals, then a success clears the count: the next four refusals
    // stay 401 instead of tripping the 5-in-a-window lockout.
    for _ in 0..4 {
        let (status, _, _) = call(&router, refused()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, _, _) = call(&router, accepted()).await;
    assert_eq!(status, StatusCode::OK);
    for _ in 0..4 {
        let (status, _, _) = call(&router, refused()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}

#[sqlx::test]
async fn trusted_proxy_keys_the_limiter_on_forwarded_for(pool: SqlitePool) {
    // With a trusted proxy each X-Forwarded-For value keeps its own quota:
    // exhausting one IP's register window still leaves the other free,
    // although the socket key is the same ("unknown") for both.
    let mut state = test_state(pool);
    state.proxy_trusted = true;
    let router = ovalbot::app(state);
    let attempt = |email: &str, ip: &str| {
        Request::builder()
            .method("POST")
            .uri("/api/register")
            .header(header::CONTENT_TYPE, "application/json")
            .header("X-Forwarded-For", ip)
            .body(Body::from(
                serde_json::to_vec(&json!({ "email": email, "password": "password123" })).unwrap(),
            ))
            .unwrap()
    };

    for email in ["a@example.com", "b@example.com", "c@example.com"] {
        let (status, _, _) = call(&router, attempt(email, "198.51.100.7")).await;
        assert_eq!(status, StatusCode::CREATED, "{email}");
    }
    let (status, _, _) = call(&router, attempt("d@example.com", "198.51.100.7")).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let (status, _, _) = call(&router, attempt("e@example.com", "198.51.100.9")).await;
    assert_eq!(status, StatusCode::CREATED);
}

#[sqlx::test]
async fn forged_forwarded_for_loses_to_connecting_ip(pool: SqlitePool) {
    // Behind Cloudflare, the edge appends the real visitor IP to the END of
    // X-Forwarded-For (the client-supplied first entry is forgeable) but
    // overwrites CF-Connecting-IP: the limiter must key on the latter. Both
    // requests below carry the SAME forged X-Forwarded-For, yet the two
    // CF-Connecting-IP values keep separate quotas.
    let mut state = test_state(pool);
    state.proxy_trusted = true;
    let router = ovalbot::app(state);
    let attempt = |email: &str, cf_ip: &str| {
        Request::builder()
            .method("POST")
            .uri("/api/register")
            .header(header::CONTENT_TYPE, "application/json")
            .header("X-Forwarded-For", "9.9.9.9")
            .header("CF-Connecting-IP", cf_ip)
            .body(Body::from(
                serde_json::to_vec(&json!({ "email": email, "password": "password123" })).unwrap(),
            ))
            .unwrap()
    };

    for email in ["a@example.com", "b@example.com", "c@example.com"] {
        let (status, _, _) = call(&router, attempt(email, "198.51.100.7")).await;
        assert_eq!(status, StatusCode::CREATED, "{email}");
    }
    // The forged header would have shared one bucket with everyone: instead,
    // CF-IP 198.51.100.7 is exhausted while 198.51.100.9 is still free.
    let (status, _, _) = call(&router, attempt("d@example.com", "198.51.100.7")).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    let (status, _, _) = call(&router, attempt("e@example.com", "198.51.100.9")).await;
    assert_eq!(status, StatusCode::CREATED);
}

#[sqlx::test]
async fn me_requires_session(pool: SqlitePool) {
    let (status, _, _) = call(&app(pool), request("GET", "/api/me", None, None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn me_returns_user_with_valid_session(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;

    let (status, _, body) = call(&app(pool), request("GET", "/api/me", Some(&cookie), None)).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body)["email"], "user@example.com");
    assert_eq!(json(&body)["telegram_linked"], false);
}

#[sqlx::test]
async fn me_rejects_unknown_session(pool: SqlitePool) {
    let cookie = cookie_for("deadbeef");
    let (status, _, _) = call(&app(pool), request("GET", "/api/me", Some(&cookie), None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn me_rejects_expired_session(pool: SqlitePool) {
    let id = insert_user(&pool, "a@example.com", Status::Active, Role::User).await;
    let session = insert_session(&pool, id, "2000-01-01T00:00:00Z").await;

    let (status, _, _) = call(
        &app(pool),
        request("GET", "/api/me", Some(&cookie_for(&session)), None),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn me_rejects_when_user_deleted(pool: SqlitePool) {
    let id = insert_user(&pool, "a@example.com", Status::Active, Role::User).await;
    let session = insert_session(&pool, id, &ovalbot::common::time::in_days(1)).await;

    // Orphan the session: sqlx enables foreign keys by default, so disable them on
    // a dedicated connection to delete the user while the session remains.
    let mut conn = pool.acquire().await.unwrap();
    sqlx::query("PRAGMA foreign_keys = OFF")
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(id)
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);

    let (status, _, _) = call(
        &app(pool),
        request("GET", "/api/me", Some(&cookie_for(&session)), None),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn logout_invalidates_session(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;

    let (status, _, _) = call(
        &app(pool.clone()),
        request("POST", "/api/logout", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let remaining: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(remaining, 0);

    let (status, _, _) = call(&app(pool), request("GET", "/api/me", Some(&cookie), None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

// ---- admin ----

#[sqlx::test]
async fn admin_routes_reject_regular_user(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let (status, _, _) = call(
        &app(pool),
        request("GET", "/api/admin/users", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// Realistic bot token used by the broadcast route tests.
const BROADCAST_BOT_TOKEN: &str = "123456789:AAF-3xY_z9Bq2LmN4pQrS8tUvWxYz012345";

#[sqlx::test]
async fn admin_can_set_and_clear_the_broadcast_channel(pool: SqlitePool) {
    let admin = session_cookie(&pool, Status::Active, Role::Admin).await;
    let app = app(pool.clone());
    let uri = "/api/admin/notifications/channel";

    let (status, _, body) = call(&app, request("GET", uri, Some(&admin), None)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(json(&body)["chat_id"].is_null());
    assert_eq!(json(&body)["has_token"], false);

    let (status, _, body) = call(
        &app,
        request(
            "PUT",
            uri,
            Some(&admin),
            Some(json!({ "chat_id": "  -1001234567890  ", "bot_token": BROADCAST_BOT_TOKEN })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body)["chat_id"], "-1001234567890");
    assert_eq!(json(&body)["has_token"], true);
    let body_text = String::from_utf8(body).unwrap();
    assert!(
        !body_text.contains(BROADCAST_BOT_TOKEN),
        "token leaked in the API response"
    );

    // The channel belongs to the admin who set it, and the token is encrypted.
    let (owner, cipher): (i64, String) = sqlx::query_as(
        "SELECT admin_user_id, bot_token_cipher FROM telegram_broadcast WHERE id = 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let admin_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = 'user@example.com'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(owner, admin_id);
    assert_ne!(cipher, BROADCAST_BOT_TOKEN);
    assert_eq!(
        decrypt(&SecretKey::for_broadcast_bot("test-secret"), &cipher).unwrap(),
        BROADCAST_BOT_TOKEN
    );

    let (status, _, body) = call(&app, request("GET", uri, Some(&admin), None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body)["chat_id"], "-1001234567890");
    assert_eq!(json(&body)["has_token"], true);
    let body_text = String::from_utf8(body).unwrap();
    assert!(!body_text.contains(BROADCAST_BOT_TOKEN));

    // Changing only the chat keeps the stored token.
    let (status, _, body) = call(
        &app,
        request(
            "PUT",
            uri,
            Some(&admin),
            Some(json!({ "chat_id": "@ovalbot_channel" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body)["chat_id"], "@ovalbot_channel");
    assert_eq!(json(&body)["has_token"], true);
    let cipher_after: String =
        sqlx::query_scalar("SELECT bot_token_cipher FROM telegram_broadcast WHERE id = 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(cipher_after, cipher);

    let (status, _, body) = call(
        &app,
        request("PUT", uri, Some(&admin), Some(json!({ "chat_id": "" }))),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(json(&body)["chat_id"].is_null());
    assert_eq!(json(&body)["has_token"], false);
    let (_, _, body) = call(&app, request("GET", uri, Some(&admin), None)).await;
    assert!(json(&body)["chat_id"].is_null());
    assert_eq!(json(&body)["has_token"], false);
}

#[sqlx::test]
async fn broadcast_channel_is_admin_only(pool: SqlitePool) {
    let app = app(pool.clone());
    let user = session_cookie(&pool, Status::Active, Role::User).await;
    let uri = "/api/admin/notifications/channel";

    for (method, body) in [
        (None, None),
        (
            Some("PUT"),
            Some(json!({ "chat_id": "-100123", "bot_token": BROADCAST_BOT_TOKEN })),
        ),
    ] {
        let method = method.unwrap_or("GET");
        let (status, _, _) = call(&app, request(method, uri, Some(&user), body.clone())).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _, _) = call(&app, request(method, uri, None, body)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}

#[sqlx::test]
async fn broadcast_channel_rejects_invalid_chat_ids(pool: SqlitePool) {
    let admin = session_cookie(&pool, Status::Active, Role::Admin).await;
    let app = app(pool);

    for bad in ["abc", "123", "@ab", "-"] {
        let (status, _, body) = call(
            &app,
            request(
                "PUT",
                "/api/admin/notifications/channel",
                Some(&admin),
                Some(json!({ "chat_id": bad, "bot_token": BROADCAST_BOT_TOKEN })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json(&body)["error"], "invalid_telegram_chat_id");
    }
}

#[sqlx::test]
async fn broadcast_channel_rejects_invalid_bot_tokens(pool: SqlitePool) {
    let admin = session_cookie(&pool, Status::Active, Role::Admin).await;
    let app = app(pool);

    for bad in [
        "",
        "abc",
        "123:short",
        "abc:AAF-3xY_z9Bq2LmN4pQrS8tUvWxYz012345",
        "123456789:bad secret with spaces",
    ] {
        let (status, _, body) = call(
            &app,
            request(
                "PUT",
                "/api/admin/notifications/channel",
                Some(&admin),
                Some(json!({ "chat_id": "-1001234567890", "bot_token": bad })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json(&body)["error"], "invalid_telegram_bot_token");
    }
}

#[sqlx::test]
async fn broadcast_channel_needs_a_token_on_first_configuration(pool: SqlitePool) {
    let admin = session_cookie(&pool, Status::Active, Role::Admin).await;
    let app = app(pool);

    let (status, _, body) = call(
        &app,
        request(
            "PUT",
            "/api/admin/notifications/channel",
            Some(&admin),
            Some(json!({ "chat_id": "-1001234567890" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json(&body)["error"], "invalid_telegram_bot_token");
}

#[sqlx::test]
async fn broadcast_channel_needs_the_secret_key(pool: SqlitePool) {
    let admin = session_cookie(&pool, Status::Active, Role::Admin).await;
    let mut state = test_state(pool);
    state.broadcast_bot_key = None;
    let app = ovalbot::app(state);

    let (status, _, body) = call(
        &app,
        request(
            "PUT",
            "/api/admin/notifications/channel",
            Some(&admin),
            Some(json!({ "chat_id": "-1001234567890", "bot_token": BROADCAST_BOT_TOKEN })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(json(&body)["error"], "broadcast_bot_unavailable");
}

#[sqlx::test]
async fn admin_lists_users(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::Admin).await;
    insert_user(&pool, "b@example.com", Status::Active, Role::User).await;

    let (status, _, body) = call(
        &app(pool),
        request("GET", "/api/admin/users", Some(&cookie), None),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body).as_array().unwrap().len(), 2);
}

#[sqlx::test]
async fn admin_activates_user(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::Admin).await;
    let waiting = insert_user(&pool, "w@example.com", Status::Waiting, Role::User).await;

    let (status, _, _) = call(
        &app(pool.clone()),
        request(
            "POST",
            &format!("/api/admin/users/{waiting}/activate"),
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let status: String = sqlx::query_scalar("SELECT status FROM users WHERE id = ?")
        .bind(waiting)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "active");

    let (missing, _, _) = call(
        &app(pool),
        request(
            "POST",
            "/api/admin/users/99999/activate",
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(missing, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn admin_deletes_user(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::Admin).await;
    let target = insert_user(&pool, "t@example.com", Status::Active, Role::User).await;

    let (status, _, _) = call(
        &app(pool.clone()),
        request(
            "DELETE",
            &format!("/api/admin/users/{target}"),
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE id = ?")
        .bind(target)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);

    let other_admin = insert_user(&pool, "admin2@example.com", Status::Active, Role::Admin).await;
    let (forbidden, _, _) = call(
        &app(pool),
        request(
            "DELETE",
            &format!("/api/admin/users/{other_admin}"),
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
}

// ---- calendar ----

#[sqlx::test]
async fn teams_requires_active(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Waiting, Role::User).await;
    let (status, _, _) = call(
        &app(pool),
        request("GET", "/api/teams", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn teams_lists_the_fourteen_clubs(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let (status, _, body) = call(
        &app(pool),
        request("GET", "/api/teams", Some(&cookie), None),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let teams = json(&body);
    assert_eq!(teams.as_array().unwrap().len(), 14);
    assert!(teams
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["id"] == "stade-rochelais"));
}

#[sqlx::test]
async fn team_matches_returns_empty_then_404(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;

    let (status, _, body) = call(
        &app(pool.clone()),
        request(
            "GET",
            "/api/teams/stade-rochelais/matches",
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body).as_array().unwrap().len(), 0);

    let (missing, _, _) = call(
        &app(pool),
        request("GET", "/api/teams/unknown/matches", Some(&cookie), None),
    )
    .await;
    assert_eq!(missing, StatusCode::NOT_FOUND);
}

/// A minimal resale seat fixture for the statistics seeding (shape mirrors the
/// parser's output; only the ids reach the statistic).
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

/// The matches response carries the bot's resale statistics: matches with
/// recorded offers expose `seats_seen` and `seats_claimed`, the others expose
/// `stats: null`.
#[sqlx::test]
async fn team_matches_reports_the_bot_seats_seen(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let claimer = insert_active_user(&pool, "claimer@example.com").await;
    let app = app_with_calendar(
        pool.clone(),
        vec![
            home_event(
                TeamType::StadeRochelais,
                TeamType::UnionBordeauxBegles,
                11864,
                MatchStatus::Scheduled,
            ),
            home_event(
                TeamType::StadeRochelais,
                TeamType::AvironBayonnais,
                11877,
                MatchStatus::Scheduled,
            ),
        ],
    );

    // Two distinct seats seen on the UBB resale, one of them claimed; the
    // Bayonne match stays unseen.
    record_offers(
        &pool,
        11864,
        "UNION BORDEAUX BÈGLES",
        "dimanche 25 octobre à 21h05",
        &[resale_seat(33727, "49255"), resale_seat(33728, "49256")],
    )
    .await
    .unwrap();
    assert!(claim_seat(&pool, 11864, 33727, "49255", claimer)
        .await
        .unwrap());

    let (status, _, body) = call(
        &app,
        request(
            "GET",
            "/api/teams/stade-rochelais/matches",
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let matches = json(&body).as_array().unwrap().to_vec();
    assert_eq!(matches.len(), 2);
    assert_eq!(matches[0]["id"], 11864);
    assert_eq!(matches[0]["stats"]["seats_seen"], 2);
    assert_eq!(matches[0]["stats"]["seats_claimed"], 0);
    assert_eq!(matches[1]["id"], 11877);
    assert_eq!(matches[1]["stats"], serde_json::Value::Null);
}

// ---- notifications ----

#[sqlx::test]
async fn notifications_require_active(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Waiting, Role::User).await;
    let (status, _, _) = call(
        &app(pool),
        request("GET", "/api/notifications", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn subscribe_list_unsubscribe_roundtrip(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let app = app(pool);

    let (subscribed, _, _) = call(
        &app,
        request("POST", "/api/notifications/7", Some(&cookie), None),
    )
    .await;
    assert_eq!(subscribed, StatusCode::NO_CONTENT);

    let (status, _, body) = call(
        &app,
        request("GET", "/api/notifications", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body), json!([7]));

    let (unsubscribed, _, _) = call(
        &app,
        request("DELETE", "/api/notifications/7", Some(&cookie), None),
    )
    .await;
    assert_eq!(unsubscribed, StatusCode::NO_CONTENT);

    let (_, _, body) = call(
        &app,
        request("GET", "/api/notifications", Some(&cookie), None),
    )
    .await;
    assert_eq!(json(&body), json!([]));
}

#[sqlx::test]
async fn update_notification_settings_persists(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let app = app(pool);

    let (status, _, _) = call(
        &app,
        request(
            "PUT",
            "/api/notifications/settings",
            Some(&cookie),
            Some(json!({ "email_enabled": false, "telegram_enabled": true })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (_, _, body) = call(&app, request("GET", "/api/me", Some(&cookie), None)).await;
    assert_eq!(json(&body)["notify_email"], false);
    assert_eq!(json(&body)["notify_telegram"], true);
}

// ---- telegram ----

#[sqlx::test]
async fn telegram_link_unavailable_when_disabled(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let (status, _, _) = call(
        &app(pool),
        request("POST", "/api/telegram/link", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[sqlx::test]
async fn telegram_link_returns_deep_link(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let config = TelegramConfig {
        bot_username: Some("OvalBotBot".to_string()),
        webhook_secret: Some("secret".to_string()),
    };

    let (status, _, body) = call(
        &app_with_telegram(pool, config),
        request("POST", "/api/telegram/link", Some(&cookie), None),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let url = json(&body)["url"].as_str().unwrap().to_string();
    assert!(url.starts_with("https://t.me/OvalBotBot?start="));
}

#[sqlx::test]
async fn telegram_unlink_clears_chat(pool: SqlitePool) {
    let id = insert_user(&pool, "a@example.com", Status::Active, Role::User).await;
    let session = insert_session(&pool, id, &ovalbot::common::time::in_days(1)).await;
    sqlx::query("UPDATE users SET telegram_id = '123' WHERE id = ?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();

    let (status, _, _) = call(
        &app(pool.clone()),
        request(
            "DELETE",
            "/api/telegram/link",
            Some(&cookie_for(&session)),
            None,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let telegram_id: Option<String> =
        sqlx::query_scalar("SELECT telegram_id FROM users WHERE id = ?")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(telegram_id.is_none());
}

fn webhook_request(secret: &str, body: Value) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri("/api/telegram/webhook")
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-telegram-bot-api-secret-token", secret)
        .body(Body::from(serde_json::to_vec(&body).unwrap()))
        .unwrap()
}

#[sqlx::test]
async fn telegram_webhook_rejects_bad_secret(pool: SqlitePool) {
    let config = TelegramConfig {
        bot_username: Some("OvalBotBot".to_string()),
        webhook_secret: Some("secret".to_string()),
    };

    let (status, _, _) = call(
        &app_with_telegram(pool, config),
        webhook_request(
            "wrong",
            json!({ "message": { "chat": { "id": 1 }, "text": "/start abc" } }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn telegram_webhook_links_chat(pool: SqlitePool) {
    let id = insert_user(&pool, "a@example.com", Status::Active, Role::User).await;
    let token = create_link_token(&pool, id).await.unwrap();
    let config = TelegramConfig {
        bot_username: Some("OvalBotBot".to_string()),
        webhook_secret: Some("secret".to_string()),
    };

    let (status, _, _) = call(
        &app_with_telegram(pool.clone(), config),
        webhook_request(
            "secret",
            json!({ "message": { "chat": { "id": 12345 }, "text": format!("/start {token}") } }),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let telegram_id: Option<String> =
        sqlx::query_scalar("SELECT telegram_id FROM users WHERE id = ?")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(telegram_id.as_deref(), Some("12345"));
}

// ---- tickets ----

#[sqlx::test]
async fn ticket_request_accepts_every_kind(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let app = app_with_calendar(
        pool,
        vec![
            home_event(
                TeamType::StadeRochelais,
                TeamType::UnionBordeauxBegles,
                7,
                MatchStatus::Scheduled,
            ),
            home_event(
                TeamType::StadeRochelais,
                TeamType::AvironBayonnais,
                8,
                MatchStatus::Scheduled,
            ),
            home_event(
                TeamType::StadeRochelais,
                TeamType::Usap,
                9,
                MatchStatus::Tbd,
            ),
        ],
    );

    let payloads = [
        (
            7,
            json!({ "kind": "single", "quantity": 3, "max_price_cents": 4500 }),
        ),
        (8, json!({ "kind": "duo", "max_price_cents": 9000 })),
        (9, json!({ "kind": "group", "places": 4 })),
    ];

    for (match_id, body) in payloads {
        let (status, _, _) = call(
            &app,
            request(
                "PUT",
                &format!("/api/requests/{match_id}"),
                Some(&cookie),
                Some(body),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
}

#[sqlx::test]
async fn ticket_request_rejects_invalid_values(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let app = app_with_calendar(
        pool,
        vec![home_event(
            TeamType::StadeRochelais,
            TeamType::UnionBordeauxBegles,
            7,
            MatchStatus::Scheduled,
        )],
    );

    let payloads = [
        json!({ "kind": "single", "quantity": 0, "max_price_cents": 4500 }),
        json!({ "kind": "single", "quantity": 11, "max_price_cents": 4500 }),
        json!({ "kind": "single", "quantity": 2, "max_price_cents": 0 }),
        json!({ "kind": "duo", "max_price_cents": 0 }),
        json!({ "kind": "group", "places": 1 }),
        json!({ "kind": "group", "places": 11 }),
    ];

    for body in payloads {
        let (status, _, response) = call(
            &app,
            request("PUT", "/api/requests/7", Some(&cookie), Some(body)),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json(&response)["error"], "invalid_ticket_request");
    }
}

#[sqlx::test]
async fn ticket_request_remove_requires_active_account(pool: SqlitePool) {
    let (anonymous, _, _) = call(
        &app(pool.clone()),
        request("DELETE", "/api/requests/7", None, None),
    )
    .await;
    assert_eq!(anonymous, StatusCode::UNAUTHORIZED);

    let cookie = session_cookie(&pool, Status::Waiting, Role::User).await;
    let (waiting, _, _) = call(
        &app(pool),
        request("DELETE", "/api/requests/7", Some(&cookie), None),
    )
    .await;
    assert_eq!(waiting, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn ticket_request_remove_is_idempotent(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let app = app(pool);

    for _ in 0..2 {
        let (status, _, _) = call(
            &app,
            request("DELETE", "/api/requests/7", Some(&cookie), None),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
}

#[sqlx::test]
async fn ticket_request_requires_active_account(pool: SqlitePool) {
    let body = json!({ "kind": "duo", "max_price_cents": 9000 });

    let (anonymous, _, _) = call(
        &app(pool.clone()),
        request("PUT", "/api/requests/7", None, Some(body.clone())),
    )
    .await;
    assert_eq!(anonymous, StatusCode::UNAUTHORIZED);

    let cookie = session_cookie(&pool, Status::Waiting, Role::User).await;
    let (waiting, _, _) = call(
        &app(pool),
        request("PUT", "/api/requests/7", Some(&cookie), Some(body)),
    )
    .await;
    assert_eq!(waiting, StatusCode::FORBIDDEN);
}

// ---- ticket requests: persistence ----

// Stade Rochelais home fixture the persistence tests store against.
fn rochelais_home_42() -> Vec<Event> {
    vec![home_event(
        TeamType::StadeRochelais,
        TeamType::UnionBordeauxBegles,
        42,
        MatchStatus::Scheduled,
    )]
}

#[sqlx::test]
async fn ticket_request_is_persisted_and_listed(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let app = app_with_calendar(pool.clone(), rochelais_home_42());

    let body = json!({ "kind": "duo", "max_price_cents": 9000 });
    let (put, _, _) = call(
        &app,
        request("PUT", "/api/requests/42", Some(&cookie), Some(body)),
    )
    .await;
    assert_eq!(put, StatusCode::NO_CONTENT);

    let (status, _, bytes) = call(&app, request("GET", "/api/requests", Some(&cookie), None)).await;
    assert_eq!(status, StatusCode::OK);
    let requests = json(&bytes).as_array().unwrap().to_vec();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["match_id"], 42);
    assert_eq!(requests[0]["kind"], "duo");
    assert_eq!(requests[0]["max_price_cents"], 9000);
    assert_eq!(requests[0]["quantity"], serde_json::Value::Null);
    assert_eq!(requests[0]["status"], "pending");
}

/// A notification-only request is stored with every payload column empty.
#[sqlx::test]
async fn ticket_request_notify_is_persisted_and_listed(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let app = app_with_calendar(pool, rochelais_home_42());

    let body = json!({ "kind": "notify" });
    let (put, _, _) = call(
        &app,
        request("PUT", "/api/requests/42", Some(&cookie), Some(body)),
    )
    .await;
    assert_eq!(put, StatusCode::NO_CONTENT);

    let (status, _, bytes) = call(&app, request("GET", "/api/requests", Some(&cookie), None)).await;
    assert_eq!(status, StatusCode::OK);
    let requests = json(&bytes).as_array().unwrap().to_vec();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["match_id"], 42);
    assert_eq!(requests[0]["kind"], "notify");
    assert_eq!(requests[0]["quantity"], serde_json::Value::Null);
    assert_eq!(requests[0]["max_price_cents"], serde_json::Value::Null);
    assert_eq!(requests[0]["places"], serde_json::Value::Null);
    assert_eq!(requests[0]["status"], "pending");
}

#[sqlx::test]
async fn ticket_request_put_twice_updates_in_place(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let app = app_with_calendar(pool, rochelais_home_42());

    let duo = json!({ "kind": "duo", "max_price_cents": 9000 });
    let (first, _, _) = call(
        &app,
        request("PUT", "/api/requests/42", Some(&cookie), Some(duo)),
    )
    .await;
    assert_eq!(first, StatusCode::NO_CONTENT);

    let single = json!({ "kind": "single", "quantity": 3, "max_price_cents": 4500 });
    let (second, _, _) = call(
        &app,
        request("PUT", "/api/requests/42", Some(&cookie), Some(single)),
    )
    .await;
    assert_eq!(second, StatusCode::NO_CONTENT);

    let (status, _, bytes) = call(&app, request("GET", "/api/requests", Some(&cookie), None)).await;
    assert_eq!(status, StatusCode::OK);
    let requests = json(&bytes).as_array().unwrap().to_vec();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["kind"], "single");
    assert_eq!(requests[0]["quantity"], 3);
    assert_eq!(requests[0]["max_price_cents"], 4500);
}

#[sqlx::test]
async fn ticket_request_survives_a_new_app(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let first_app = app_with_calendar(pool.clone(), rochelais_home_42());

    let body = json!({ "kind": "group", "places": 4 });
    let (put, _, _) = call(
        &first_app,
        request("PUT", "/api/requests/42", Some(&cookie), Some(body)),
    )
    .await;
    assert_eq!(put, StatusCode::NO_CONTENT);

    // A brand-new router over the same database still sees the request.
    let second_app = app(pool);
    let (status, _, bytes) = call(
        &second_app,
        request("GET", "/api/requests", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&bytes).as_array().unwrap().len(), 1);
}

#[sqlx::test]
async fn ticket_request_delete_removes_it_from_list(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let app = app_with_calendar(pool, rochelais_home_42());

    let body = json!({ "kind": "duo", "max_price_cents": 9000 });
    let (_, _, _) = call(
        &app,
        request("PUT", "/api/requests/42", Some(&cookie), Some(body)),
    )
    .await;

    let (deleted, _, _) = call(
        &app,
        request("DELETE", "/api/requests/42", Some(&cookie), None),
    )
    .await;
    assert_eq!(deleted, StatusCode::NO_CONTENT);

    let (status, _, bytes) = call(&app, request("GET", "/api/requests", Some(&cookie), None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&bytes).as_array().unwrap().len(), 0);
}

#[sqlx::test]
async fn ticket_request_list_is_scoped_to_user(pool: SqlitePool) {
    let first_user = insert_active_user(&pool, "first@example.com").await;
    let first_session = insert_session(&pool, first_user, &ovalbot::common::time::in_days(1)).await;
    let first_cookie = cookie_for(&first_session);

    let second_user = insert_active_user(&pool, "second@example.com").await;
    let second_session =
        insert_session(&pool, second_user, &ovalbot::common::time::in_days(1)).await;
    let second_cookie = cookie_for(&second_session);

    let app = app_with_calendar(
        pool,
        vec![
            home_event(
                TeamType::StadeRochelais,
                TeamType::AvironBayonnais,
                9000,
                MatchStatus::Scheduled,
            ),
            home_event(
                TeamType::StadeRochelais,
                TeamType::UnionBordeauxBegles,
                42,
                MatchStatus::Scheduled,
            ),
        ],
    );

    let (first, _, _) = call(
        &app,
        request(
            "PUT",
            "/api/requests/9000",
            Some(&first_cookie),
            Some(json!({ "kind": "duo", "max_price_cents": 9000 })),
        ),
    )
    .await;
    assert_eq!(first, StatusCode::NO_CONTENT);

    let (second, _, _) = call(
        &app,
        request(
            "PUT",
            "/api/requests/42",
            Some(&second_cookie),
            Some(json!({ "kind": "group", "places": 4 })),
        ),
    )
    .await;
    assert_eq!(second, StatusCode::NO_CONTENT);

    let (status, _, bytes) = call(
        &app,
        request("GET", "/api/requests", Some(&first_cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let requests = json(&bytes).as_array().unwrap().to_vec();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["match_id"], 9000);
    assert_eq!(requests[0]["kind"], "duo");

    let (status, _, bytes) = call(
        &app,
        request("GET", "/api/requests", Some(&second_cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let requests = json(&bytes).as_array().unwrap().to_vec();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["match_id"], 42);
    assert_eq!(requests[0]["kind"], "group");
}

#[sqlx::test]
async fn ticket_request_list_requires_active_account(pool: SqlitePool) {
    let (anonymous, _, _) = call(
        &app(pool.clone()),
        request("GET", "/api/requests", None, None),
    )
    .await;
    assert_eq!(anonymous, StatusCode::UNAUTHORIZED);

    let cookie = session_cookie(&pool, Status::Waiting, Role::User).await;
    let (waiting, _, _) = call(
        &app(pool),
        request("GET", "/api/requests", Some(&cookie), None),
    )
    .await;
    assert_eq!(waiting, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn ticket_request_delete_locked_returns_conflict(pool: SqlitePool) {
    let user = insert_active_user(&pool, "locked@example.com").await;
    let session = insert_session(&pool, user, &ovalbot::common::time::in_days(1)).await;
    let cookie = cookie_for(&session);

    let now = ovalbot::common::time::now();
    sqlx::query(
        "INSERT INTO ticket_requests \
             (user_id, match_id, kind, max_price_cents, status, created_at, updated_at) \
         VALUES (?, ?, 'duo', 9000, 'accepted', ?, ?)",
    )
    .bind(user)
    .bind(42)
    .bind(&now)
    .bind(&now)
    .execute(&pool)
    .await
    .unwrap();

    let (status, _, response) = call(
        &app(pool.clone()),
        request("DELETE", "/api/requests/42", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&response)["error"], "ticket_request_locked");

    let (put_status, _, _) = call(
        &app_with_calendar(pool, rochelais_home_42()),
        request(
            "PUT",
            "/api/requests/42",
            Some(&cookie),
            Some(json!({ "kind": "duo", "max_price_cents": 9000 })),
        ),
    )
    .await;
    assert_eq!(put_status, StatusCode::CONFLICT);
}

// ---- ticket requests: purchase confirmation and retry ----

/// Inserts one `single` request for `match_id` in the given status.
async fn seed_request(pool: &SqlitePool, user: i64, match_id: i64, status: &str) {
    let now = ovalbot::common::time::now();
    sqlx::query(
        "INSERT INTO ticket_requests \
             (user_id, match_id, kind, quantity, max_price_cents, status, created_at, updated_at) \
         VALUES (?, ?, 'single', 1, 5000, ?, ?, ?)",
    )
    .bind(user)
    .bind(match_id)
    .bind(status)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test]
async fn ticket_request_purchased_confirms_an_accepted_request(pool: SqlitePool) {
    let user = insert_active_user(&pool, "paid@example.com").await;
    let session = insert_session(&pool, user, &ovalbot::common::time::in_days(1)).await;
    let cookie = cookie_for(&session);
    seed_request(&pool, user, 42, "accepted").await;

    let (status, _, _) = call(
        &app(pool.clone()),
        request("POST", "/api/requests/42/purchased", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (_, _, bytes) = call(
        &app(pool.clone()),
        request("GET", "/api/requests", Some(&cookie), None),
    )
    .await;
    assert_eq!(json(&bytes)[0]["status"], "purchased");

    // A second confirmation is a success, not a conflict.
    let (status, _, _) = call(
        &app(pool.clone()),
        request("POST", "/api/requests/42/purchased", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Anonymous is refused before the handler runs.
    let (anonymous, _, _) = call(
        &app(pool.clone()),
        request("POST", "/api/requests/42/purchased", None, None),
    )
    .await;
    assert_eq!(anonymous, StatusCode::UNAUTHORIZED);

    // Unknown match.
    let (status, _, response) = call(
        &app(pool),
        request("POST", "/api/requests/999/purchased", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json(&response)["error"], "not_found");
}

#[sqlx::test]
async fn ticket_request_purchased_refuses_a_pending_request(pool: SqlitePool) {
    let user = insert_active_user(&pool, "pending@example.com").await;
    let session = insert_session(&pool, user, &ovalbot::common::time::in_days(1)).await;
    let cookie = cookie_for(&session);
    seed_request(&pool, user, 42, "pending").await;

    let (status, _, response) = call(
        &app(pool),
        request("POST", "/api/requests/42/purchased", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&response)["error"], "ticket_request_locked");
}

#[sqlx::test]
async fn ticket_request_reset_reopens_a_failed_request(pool: SqlitePool) {
    let user = insert_active_user(&pool, "retry@example.com").await;
    let session = insert_session(&pool, user, &ovalbot::common::time::in_days(1)).await;
    let cookie = cookie_for(&session);
    seed_request(&pool, user, 42, "failed").await;

    let now = ovalbot::common::time::now();
    sqlx::query(
        "INSERT INTO ticket_offers \
             (match_id, title, date, pack_id, ticket_id, first_seen_at, claimed_by) \
         VALUES (42, 'Stade Rochelais', 'date', 100, '1', ?, ?)",
    )
    .bind(&now)
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();

    let (status, _, _) = call(
        &app(pool.clone()),
        request("POST", "/api/requests/42/reset", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (_, _, bytes) = call(
        &app(pool.clone()),
        request("GET", "/api/requests", Some(&cookie), None),
    )
    .await;
    assert_eq!(json(&bytes)[0]["status"], "pending");

    // The seat claim was released: the matcher can plan it again.
    let claimed: Option<i64> = sqlx::query_scalar(
        "SELECT claimed_by FROM ticket_offers WHERE match_id = 42 AND pack_id = 100 AND ticket_id = '1'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(claimed, None);

    // Already pending stays a success (idempotent).
    let (status, _, _) = call(
        &app(pool.clone()),
        request("POST", "/api/requests/42/reset", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // A purchased request is terminal.
    sqlx::query(
        "UPDATE ticket_requests SET status = 'purchased' WHERE user_id = ? AND match_id = 42",
    )
    .bind(user)
    .execute(&pool)
    .await
    .unwrap();
    let (status, _, response) = call(
        &app(pool.clone()),
        request("POST", "/api/requests/42/reset", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json(&response)["error"], "ticket_request_locked");

    // Unknown match.
    let (status, _, response) = call(
        &app(pool),
        request("POST", "/api/requests/999/reset", Some(&cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json(&response)["error"], "not_found");
}

// ---- ticket requests: bot coverage guard ----

#[sqlx::test]
async fn ticket_request_rejects_matches_not_covered_by_the_bot(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    // Both fixtures exist in the calendar, yet neither is a Stade Rochelais
    // home game: another club's fixture and an away game.
    let app = app_with_calendar(
        pool,
        vec![
            home_event(
                TeamType::RcToulon,
                TeamType::StadeToulousain,
                7,
                MatchStatus::Scheduled,
            ),
            home_event(
                TeamType::UnionBordeauxBegles,
                TeamType::StadeRochelais,
                8,
                MatchStatus::Scheduled,
            ),
        ],
    );
    let body = json!({ "kind": "duo", "max_price_cents": 9000 });

    for match_id in [7, 8] {
        let (status, _, response) = call(
            &app,
            request(
                "PUT",
                &format!("/api/requests/{match_id}"),
                Some(&cookie),
                Some(body.clone()),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json(&response)["error"], "unsupported_ticket_request");
    }
}

#[sqlx::test]
async fn ticket_request_rejects_ids_unknown_to_the_calendar(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    // Fail-closed even with a non-empty cache: ids it does not carry are
    // refused, they could point at a yet-unknown fixture.
    let app = app_with_calendar(
        pool,
        vec![home_event(
            TeamType::StadeRochelais,
            TeamType::UnionBordeauxBegles,
            7,
            MatchStatus::Scheduled,
        )],
    );
    let (status, _, response) = call(
        &app,
        request(
            "PUT",
            "/api/requests/42",
            Some(&cookie),
            Some(json!({ "kind": "duo", "max_price_cents": 9000 })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json(&response)["error"], "unsupported_ticket_request");
}

#[sqlx::test]
async fn ticket_request_rejected_while_calendar_is_empty(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let app = app(pool);
    let (status, _, response) = call(
        &app,
        request(
            "PUT",
            "/api/requests/7",
            Some(&cookie),
            Some(json!({ "kind": "duo", "max_price_cents": 9000 })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json(&response)["error"], "unsupported_ticket_request");
}

// ---- feedback ----

#[sqlx::test]
async fn feedback_accepts_a_report_and_notifies_the_admins(pool: SqlitePool) {
    // The reporting user is active but is not an admin; the admin is a second
    // account — the report must be emailed to them and to them only.
    let reporter = insert_user(&pool, "reporter@example.com", Status::Active, Role::User).await;
    insert_user(&pool, "admin@example.com", Status::Active, Role::Admin).await;
    let session = insert_session(&pool, reporter, &ovalbot::common::time::in_days(1)).await;
    let mailer = Arc::new(common::RecordingMailer::new());
    let app = ovalbot::app(test_state_with(
        pool,
        mailer.clone(),
        Arc::new(NoopTelegram),
        TelegramConfig::default(),
    ));

    let (status, _, body) = call(
        &app,
        request(
            "POST",
            "/api/feedback",
            Some(&cookie_for(&session)),
            Some(json!({ "kind": "bug", "message": "The bell icon does nothing" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let created = json(&body);
    assert_eq!(created["kind"], "bug");
    assert_eq!(created["message"], "The bell icon does nothing");
    assert_eq!(created["reporter_email"], "reporter@example.com");

    let sent = mailer.report_alerts.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "admin@example.com");
    assert_eq!(sent[0].1.kind, "bug");
    assert_eq!(sent[0].1.message, "The bell icon does nothing");
}

#[sqlx::test]
async fn feedback_requires_an_active_account(pool: SqlitePool) {
    let app = app(pool.clone());
    let waiting = session_cookie(&pool, Status::Waiting, Role::User).await;

    let (status, _, _) = call(
        &app,
        request(
            "POST",
            "/api/feedback",
            Some(&waiting),
            Some(json!({ "kind": "bug", "message": "waiting" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _, _) = call(
        &app,
        request(
            "POST",
            "/api/feedback",
            None,
            Some(json!({ "kind": "bug", "message": "anonymous" })),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn feedback_rejects_blank_and_oversized_messages(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::User).await;
    let app = app(pool.clone());

    for message in ["   ", &"x".repeat(4_001)] {
        let (status, _, response) = call(
            &app,
            request(
                "POST",
                "/api/feedback",
                Some(&cookie),
                Some(json!({ "kind": "bug", "message": message })),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json(&response)["error"], "invalid_feedback");
    }
}

#[sqlx::test]
async fn admin_feedback_is_admin_only(pool: SqlitePool) {
    let app = app(pool.clone());
    let user = session_cookie(&pool, Status::Active, Role::User).await;

    let (status, _, _) = call(
        &app,
        request("GET", "/api/admin/feedback", Some(&user), None),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _, _) = call(&app, request("GET", "/api/admin/feedback", None, None)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn admin_lists_feedback_reports_newest_first(pool: SqlitePool) {
    let reporter = insert_user(&pool, "reporter@example.com", Status::Active, Role::User).await;
    let admin_cookie = session_cookie(&pool, Status::Active, Role::Admin).await;
    let session = insert_session(&pool, reporter, &ovalbot::common::time::in_days(1)).await;
    let app = app(pool.clone());

    call(
        &app,
        request(
            "POST",
            "/api/feedback",
            Some(&cookie_for(&session)),
            Some(json!({ "kind": "suggestion", "message": "older suggestion" })),
        ),
    )
    .await;
    sqlx::query("UPDATE feedback_reports SET created_at = '2000-01-01T00:00:00Z'")
        .execute(&pool)
        .await
        .unwrap();
    call(
        &app,
        request(
            "POST",
            "/api/feedback",
            Some(&cookie_for(&session)),
            Some(json!({ "kind": "bug", "message": "newer bug" })),
        ),
    )
    .await;

    let (status, _, body) = call(
        &app,
        request("GET", "/api/admin/feedback", Some(&admin_cookie), None),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let reports = json(&body);
    assert_eq!(reports.as_array().unwrap().len(), 2);
    assert_eq!(reports[0]["message"], "newer bug");
    assert_eq!(reports[0]["reporter_email"], "reporter@example.com");
    assert_eq!(reports[1]["message"], "older suggestion");
}

#[sqlx::test]
async fn only_active_deletions_promote(pool: SqlitePool) {
    let cookie = session_cookie(&pool, Status::Active, Role::Admin).await;
    let next = insert_user(&pool, "next@example.com", Status::Waiting, Role::User).await;
    for (email, initial, expected) in [
        ("w@example.com", Status::Waiting, "waiting"),
        ("a@example.com", Status::Active, "active"),
    ] {
        let target = insert_user(&pool, email, initial, Role::User).await;
        let (status, _, _) = call(
            &app(pool.clone()),
            request(
                "DELETE",
                &format!("/api/admin/users/{target}"),
                Some(&cookie),
                None,
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK);

        let actual: String = sqlx::query_scalar("SELECT status FROM users WHERE id=?")
            .bind(next)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(actual, expected);
    }
}
