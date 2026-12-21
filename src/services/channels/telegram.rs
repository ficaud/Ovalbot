//! Telegram integration: bot transport, account chat linking (via the deep
//! link + `/start <token>` flow on the public webhook), and access control of
//! inbound updates.
//!
//! The raw chat id is stored only in `users.telegram_id` and exposed to the
//! API as a boolean; link tokens are single-use, expire after
//! [`LINK_TTL_MINUTES`], and live in `telegram_link_tokens`.
//!
//! The admin can also configure one broadcast channel ([`broadcast_target`],
//! [`set_broadcast_target`]): alerts the owning admin is subscribed to are
//! mirrored there by `services::notifications`, in addition to the private
//! per-user sends. The channel is admin-configured from the notification
//! settings modal and stored in the single-row `telegram_broadcast` table.

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::common::error::AppError;

/// Validity window of a Telegram link token (minutes); expired tokens are
/// rejected on consume even though the row is deleted either way.
pub const LINK_TTL_MINUTES: i64 = 15;

// ============================== TELEGRAM CLIENT ==============================

/// Failures while talking to the Bot API (network vs non-2xx response).
#[derive(Debug, thiserror::Error)]
pub enum TelegramError {
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("telegram api error: {0}")]
    Api(String),
}

/// Outbound transport to the Telegram Bot API, injected into
/// [`crate::services::state::AppState`] (real client in production,
/// [`NoopTelegram`] when `TELEGRAM_ENABLED` is not `true`).
/// Fail-soft channel chosen by the caller: [`Telegram::send_message`] posts a
/// plain-text body, [`Telegram::send_message_html`] posts an HTML fragment
/// rendered with `parse_mode: "HTML"` (the caller must pre-escape the text).
#[async_trait]
pub trait Telegram: Send + Sync {
    /// Whether this transport can actually send messages.
    fn configured(&self) -> bool {
        true
    }
    /// Sends a plain-text message to one chat.
    ///
    /// # Errors
    /// [`TelegramError`] on network or Bot API failure.
    async fn send_message(&self, chat_id: &str, text: &str) -> Result<(), TelegramError>;

    /// Sends an HTML-formatted message (`parse_mode: "HTML"`) to one chat.
    ///
    /// # Arguments
    /// * `html` — an HTML fragment; Telegram rejects invalid markup, so free
    ///   text must be escaped (see `alerts::telegram_text`).
    ///
    /// # Errors
    /// [`TelegramError`] on network or Bot API failure.
    async fn send_message_html(&self, chat_id: &str, html: &str) -> Result<(), TelegramError>;
}

/// Static Telegram settings handed to handlers: the bot username (to build
/// deep links) and the webhook secret (to authenticate inbound updates).
#[derive(Clone, Debug, Default)]
pub struct TelegramConfig {
    /// Bot handle, e.g. `OvalBot` — absent when the integration is off.
    pub bot_username: Option<String>,
    /// Secret the webhook must carry in `X-Telegram-Bot-Api-Secret-Token`.
    pub webhook_secret: Option<String>,
}

/// Real [`Telegram`] backed by the Bot API over HTTPS (reqwest JSON POSTs).
#[derive(Clone)]
pub struct TelegramClient {
    client: reqwest::Client,
    token: String,
    /// Bot API origin; only the transport tests inject a mock server.
    base_url: String,
}

/// Public origin of the Bot API (unlike Resend, the token rides in the path).
const BOT_API_BASE_URL: &str = "https://api.telegram.org";

/// Upper bound on one Bot API call. Without it, an upstream `504 Gateway
/// Timeout` took ~120 s to come back and blocked the whole bot scan loop —
/// long enough for the resale seats to be sold before the checkout ran
/// (incident of 2026-11-19). No notification is worth that delay.
const API_TIMEOUT: Duration = Duration::from_secs(5);
const API_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// Builds the HTTP client shared by every Bot API call (main bot, broadcast bot
/// and webhook registration), with a bounded total and connect timeout.
fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(API_TIMEOUT)
        .connect_timeout(API_CONNECT_TIMEOUT)
        .build()
        .expect("valid Telegram HTTP client configuration")
}

/// Bot API `sendMessage` request body. `parse_mode` is omitted for plain
/// text (`Some("HTML")` switches the Bot API's inline parser on).
#[derive(Serialize)]
struct OutgoingMessage<'a> {
    chat_id: &'a str,
    text: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    parse_mode: Option<&'static str>,
}

impl TelegramClient {
    /// Builds the client around a bot token issued by @BotFather.
    pub fn new(token: String) -> Self {
        Self {
            client: http_client(),
            token,
            base_url: BOT_API_BASE_URL.to_string(),
        }
    }

    /// Builds the client against a custom Bot API origin (transport tests).
    pub fn with_base_url(token: String, base_url: String) -> Self {
        Self {
            client: http_client(),
            token,
            base_url,
        }
    }

    /// Full `{base_url}/bot{token}/{method}` endpoint URL for a Bot API
    /// method name (e.g. `sendMessage`, `setWebhook`).
    fn api_url(&self, method: &str) -> String {
        format!("{}/bot{}/{method}", self.base_url, self.token)
    }
}

/// Telegram client implementation of the Telegram trait.
#[async_trait]
impl Telegram for TelegramClient {
    /// Sends a plain-text message to the specified chat.
    async fn send_message(&self, chat_id: &str, text: &str) -> Result<(), TelegramError> {
        self.post(OutgoingMessage {
            chat_id,
            text,
            parse_mode: None,
        })
        .await
    }

    /// Sends an HTML-formatted message (`parse_mode: "HTML"`) to the
    /// specified chat.
    async fn send_message_html(&self, chat_id: &str, html: &str) -> Result<(), TelegramError> {
        self.post(OutgoingMessage {
            chat_id,
            text: html,
            parse_mode: Some("HTML"),
        })
        .await
    }
}

impl TelegramClient {
    /// Posts one `sendMessage` body and maps a non-2xx response to
    /// [`TelegramError::Api`]. The request is bounded by [`API_TIMEOUT`], so a
    /// hanging Bot API can never stall the bot's scan loop for minutes; slow
    /// responses are logged with their elapsed time.
    ///
    /// # Errors
    /// [`TelegramError`] on network failure or non-2xx Bot API response.
    async fn post(&self, body: OutgoingMessage<'_>) -> Result<(), TelegramError> {
        let started = Instant::now();
        let response = self
            .client
            .post(self.api_url("sendMessage"))
            .json(&body)
            .send()
            .await?;
        let elapsed_ms = started.elapsed().as_millis();
        // A slow Bot API is the difference between an alert and a lost resale
        // window: make it visible even when the call eventually succeeds.
        if elapsed_ms > 1000 {
            tracing::warn!(elapsed_ms, "telegram: slow Bot API response");
        } else {
            tracing::debug!(elapsed_ms, "telegram: Bot API response");
        }
        if !response.status().is_success() {
            return Err(TelegramError::Api(response.status().to_string()));
        }
        Ok(())
    }
}

// ============================== TELEGRAM NOOP =================================

/// A no-op implementation of the Telegram trait.
pub struct NoopTelegram;

#[async_trait]
impl Telegram for NoopTelegram {
    /// Whether this transport can actually send messages.
    fn configured(&self) -> bool {
        false
    }
    /// No-op implementations: every send only reports success.
    async fn send_message(&self, _chat_id: &str, _text: &str) -> Result<(), TelegramError> {
        Ok(())
    }

    /// No-op implementations: every send only reports success.
    async fn send_message_html(&self, _chat_id: &str, _html: &str) -> Result<(), TelegramError> {
        Ok(())
    }
}

/// Returns true if the telegram integration is enabled by checking the environment variables.
fn enabled() -> bool {
    std::env::var("TELEGRAM_ENABLED")
        .map(|v| v == "true")
        .unwrap_or(false)
}

/// Returns a new instance of the Telegram trait based on the environment variables.
pub fn from_env() -> Arc<dyn Telegram> {
    // If the telegram integration is disabled, return a no-op implementation.
    if !enabled() {
        return Arc::new(NoopTelegram);
    }
    // Create a new TelegramClient instance with the bot token.
    let token = std::env::var("TELEGRAM_BOT_TOKEN").unwrap_or_default();
    Arc::new(TelegramClient::new(token))
}

/// Returns a TelegramConfig struct based on the environment variables.
pub fn config_from_env() -> TelegramConfig {
    // If the telegram integration is disabled, return a default config.
    if !enabled() {
        return TelegramConfig::default();
    }
    // Create a new TelegramConfig struct with the bot username and webhook secret.
    TelegramConfig {
        bot_username: std::env::var("TELEGRAM_BOT_USERNAME").ok(),
        webhook_secret: std::env::var("TELEGRAM_WEBHOOK_SECRET").ok(),
    }
}

/// Registers the webhook with the Telegram API.
pub async fn register_webhook() {
    // If the telegram integration is disabled, return.
    if !enabled() {
        return;
    }
    // Get the bot token and webhook URL from the environment variables.
    let token = std::env::var("TELEGRAM_BOT_TOKEN").unwrap_or_default();
    let url = match std::env::var("TELEGRAM_WEBHOOK_URL") {
        Ok(url) => url,
        Err(_) => {
            tracing::warn!("TELEGRAM_WEBHOOK_URL not set, skipping webhook registration");
            return;
        }
    };
    // Get the webhook secret from the environment variables.
    let secret = std::env::var("TELEGRAM_WEBHOOK_SECRET").unwrap_or_default();
    let client = TelegramClient::new(token);

    // Create the setWebhook request parameters.
    let mut params = vec![("url", url)];
    if !secret.is_empty() {
        params.push(("secret_token", secret));
    }

    // Send the setWebhook request to the Telegram API.
    // from doc : https://core.telegram.org/bots/api#making-requests
    match client
        .client
        .post(client.api_url("setWebhook"))
        .form(&params)
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => {
            tracing::info!("telegram webhook registered");
        }
        Ok(response) => tracing::warn!("telegram setWebhook failed: {}", response.status()),
        Err(e) => tracing::warn!("telegram setWebhook error: {e}"),
    }
}

// ============================== TELEGRAM UPDATES =============================

/// One inbound webhook update, restricted to the fields OvalBot cares about
/// (only messages are of interest — no inline queries etc.).
#[derive(Debug, Deserialize)]
pub struct Update {
    pub message: Option<Message>,
}

/// An update's message nested body.
#[derive(Debug, Deserialize)]
pub struct Message {
    pub chat: Chat,
    pub text: Option<String>,
}

/// The chat a message came from (private chats only, in practice).
#[derive(Debug, Deserialize)]
pub struct Chat {
    pub id: i64,
}

impl Update {
    /// Returns the `(chat_id, token)` pair when the update is a `/start <token>` command.
    pub fn start_token(&self) -> Option<(String, String)> {
        let message = self.message.as_ref()?;
        let text = message.text.as_deref()?;
        let mut parts = text.split_whitespace();
        let command = parts.next()?;
        if command != "/start" && !command.starts_with("/start@") {
            return None;
        }
        let token = parts.next()?.to_string();
        Some((message.chat.id.to_string(), token))
    }
}

/// Constant-time comparison of the webhook secret token.
pub fn secret_matches(expected: &str, provided: &str) -> bool {
    if expected.is_empty() || expected.len() != provided.len() {
        return false;
    }
    expected
        .bytes()
        .zip(provided.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

/// Creates a new link token for the given user.
pub async fn create_link_token(pool: &SqlitePool, user_id: i64) -> Result<String, AppError> {
    let token = crate::services::accounts::auth::generate_session_token();
    let now = crate::common::time::now();
    let expires_at = crate::common::time::in_minutes(LINK_TTL_MINUTES);

    sqlx::query("DELETE FROM telegram_link_tokens WHERE user_id = ?")
        .bind(user_id)
        .execute(pool)
        .await?;
    sqlx::query(
        "INSERT INTO telegram_link_tokens (token, user_id, created_at, expires_at) \
         VALUES (?, ?, ?, ?)",
    )
    .bind(&token)
    .bind(user_id)
    .bind(&now)
    .bind(&expires_at)
    .execute(pool)
    .await?;

    Ok(token)
}

/// Consumes a link token and binds the chat to the user. Returns `false` when the
/// token is unknown, expired, or already bound to another chat.
pub async fn consume_link_token(
    pool: &SqlitePool,
    token: &str,
    chat_id: &str,
) -> Result<bool, AppError> {
    let row = sqlx::query_as::<_, (i64, String)>(
        "SELECT user_id, expires_at FROM telegram_link_tokens WHERE token = ?",
    )
    .bind(token)
    .fetch_optional(pool)
    .await?;

    let Some((user_id, expires_at)) = row else {
        return Ok(false);
    };

    // Unlink the chat from the user.
    sqlx::query("DELETE FROM telegram_link_tokens WHERE token = ?")
        .bind(token)
        .execute(pool)
        .await?;

    if crate::common::time::is_past(&expires_at) {
        return Ok(false);
    }

    // Update the user's telegram id.
    match sqlx::query("UPDATE users SET telegram_id = ? WHERE id = ?")
        .bind(chat_id)
        .bind(user_id)
        .execute(pool)
        .await
    {
        Ok(_) => Ok(true),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Unlinks the chat from the user.
pub async fn unlink(pool: &SqlitePool, user_id: i64) -> Result<(), AppError> {
    sqlx::query("UPDATE users SET telegram_id = NULL WHERE id = ?")
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

// ============================== BROADCAST BOT ==============================

/// Builds the Telegram transport used to publish the admin's broadcasts.
///
/// The broadcast bot is independent of the app's main bot: its token is stored
/// by the admin and a fresh client is built for each publication. Injected in
/// [`crate::services::state::AppState`] so tests can capture the token used
/// without talking to the Bot API.
pub trait BroadcastBotFactory: Send + Sync {
    /// Builds a Telegram client authenticated with `token`.
    fn create(&self, token: &str) -> Arc<dyn Telegram>;
}

/// Production [`BroadcastBotFactory`]: a real [`TelegramClient`] per send.
pub struct RealBroadcastBotFactory;

impl BroadcastBotFactory for RealBroadcastBotFactory {
    /// Builds a real client from the admin-provided bot token.
    fn create(&self, token: &str) -> Arc<dyn Telegram> {
        Arc::new(TelegramClient::new(token.to_string()))
    }
}

/// The admin's broadcast channel: the chat id, the admin whose alerts are
/// mirrored there, and the encrypted token of the bot that publishes them.
/// Stored as the single row of `telegram_broadcast`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BroadcastTarget {
    /// Telegram chat id pasted by the admin (numeric id or `@username`).
    pub chat_id: String,
    /// Admin whose subscribed alerts are mirrored to the channel.
    pub admin_user_id: i64,
    /// Encrypted token of the dedicated broadcast bot (`None` until provided).
    pub bot_token_cipher: Option<String>,
}

/// Validates and normalizes a broadcast chat id pasted by the admin.
///
/// Accepts a numeric chat id (optionally negative, e.g. `-1001234567890`) or a
/// public `@username` (5+ alphanumerics/underscores). Whitespace is trimmed;
/// blank or malformed values return `None` so the caller can reject them.
#[must_use]
pub fn normalize_chat_id(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty() || value.len() > 64 {
        return None;
    }
    let digits = value.strip_prefix('-').unwrap_or(value);
    if digits.len() >= 5 && digits.bytes().all(|b| b.is_ascii_digit()) {
        return Some(value.to_string());
    }
    let username = value.strip_prefix('@')?;
    if username.len() >= 5
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Some(value.to_string());
    }
    None
}

/// Validates and normalizes a Telegram bot token pasted by the admin.
///
/// Telegram tokens look like `<bot id>:<secret>` (e.g. `123456789:AA…`). This
/// checks the shape only — no call to the Bot API — and trims whitespace.
#[must_use]
pub fn normalize_bot_token(raw: &str) -> Option<String> {
    let value = raw.trim();
    let (id, secret) = value.split_once(':')?;
    if id.len() < 5
        || !id.bytes().all(|b| b.is_ascii_digit())
        || secret.len() < 20
        || !secret
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return None;
    }
    Some(value.to_string())
}

/// Reads the admin's broadcast channel, if one is configured.
///
/// # Returns
/// The chat id, its owning admin and the encrypted bot token, or `None` when
/// no channel was set.
///
/// # Errors
/// [`AppError::Sqlx`] on query failure.
pub async fn broadcast_target(pool: &SqlitePool) -> Result<Option<BroadcastTarget>, AppError> {
    let row = sqlx::query_as::<_, (String, i64, Option<String>)>(
        "SELECT chat_id, admin_user_id, bot_token_cipher \
         FROM telegram_broadcast WHERE id = 1",
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(chat_id, admin_user_id, bot_token_cipher)| BroadcastTarget {
            chat_id,
            admin_user_id,
            bot_token_cipher,
        },
    ))
}

/// Sets or clears the admin's broadcast channel (single global row).
///
/// A `None` chat id removes the row, disabling the broadcast. Otherwise the
/// chat id and owner are replaced; a `None` token cipher keeps the previously
/// stored one (so changing the channel does not require retyping the token).
///
/// # Errors
/// [`AppError::Sqlx`] on query failure.
pub async fn set_broadcast_target(
    pool: &SqlitePool,
    chat_id: Option<&str>,
    admin_user_id: i64,
    bot_token_cipher: Option<&str>,
) -> Result<(), AppError> {
    match chat_id {
        Some(chat_id) => {
            let now = crate::common::time::now();
            sqlx::query(
                "INSERT INTO telegram_broadcast \
                 (id, chat_id, admin_user_id, bot_token_cipher, updated_at) \
                 VALUES (1, ?, ?, ?, ?) \
                 ON CONFLICT(id) DO UPDATE SET chat_id = excluded.chat_id, \
                 admin_user_id = excluded.admin_user_id, \
                 bot_token_cipher = COALESCE(excluded.bot_token_cipher, \
                 telegram_broadcast.bot_token_cipher), \
                 updated_at = excluded.updated_at",
            )
            .bind(chat_id)
            .bind(admin_user_id)
            .bind(bot_token_cipher)
            .bind(&now)
            .execute(pool)
            .await?;
        }
        None => {
            sqlx::query("DELETE FROM telegram_broadcast WHERE id = 1")
                .execute(pool)
                .await?;
        }
    }
    Ok(())
}

/// Returns a deep link to the bot with the given username and token.
pub fn deep_link(bot_username: &str, token: &str) -> String {
    format!("https://t.me/{bot_username}?start={token}")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Builds an [`Update`] whose message is `text` posted by chat `chat_id`.
    fn update(text: &str, chat_id: i64) -> Update {
        Update {
            message: Some(Message {
                chat: Chat { id: chat_id },
                text: Some(text.to_string()),
            }),
        }
    }

    /// `/start <token>` yields the chat id and the token.
    #[test]
    fn start_command_extracts_token() {
        let (chat_id, token) = update("/start abc123", 42).start_token().unwrap();
        assert_eq!(chat_id, "42");
        assert_eq!(token, "abc123");
    }

    /// A bare `/start` without a token yields nothing.
    #[test]
    fn bare_start_has_no_token() {
        assert!(update("/start", 42).start_token().is_none());
    }

    /// The `@BotName` suffix on the command is tolerated.
    #[test]
    fn start_command_with_bot_suffix() {
        let (_, token) = update("/start@OvalBot abc123", 42).start_token().unwrap();
        assert_eq!(token, "abc123");
    }

    /// Non-command messages are ignored.
    #[test]
    fn non_start_message_is_ignored() {
        assert!(update("/help", 42).start_token().is_none());
        assert!(Update { message: None }.start_token().is_none());
    }

    /// `secret_matches` accepts the exact secret and rejects everything else.
    #[test]
    fn secret_comparison() {
        assert!(secret_matches("s3cr3t", "s3cr3t"));
        assert!(!secret_matches("s3cr3t", "s3cr3T"));
        assert!(!secret_matches("s3cr3t", "short"));
        assert!(!secret_matches("", ""));
        assert!(!secret_matches("s3cr3t", ""));
    }

    /// The deep link embeds the bot username and the token.
    #[test]
    fn deep_link_contains_username_and_token() {
        assert_eq!(
            deep_link("OvalBot", "tok"),
            "https://t.me/OvalBot?start=tok"
        );
    }

    /// Numeric chat ids (private and group/channel) and public usernames are
    /// accepted, with surrounding whitespace trimmed.
    #[test]
    fn normalize_chat_id_accepts_ids_and_usernames() {
        assert_eq!(
            normalize_chat_id("  -1001234567890  ").as_deref(),
            Some("-1001234567890")
        );
        assert_eq!(normalize_chat_id("1234567").as_deref(), Some("1234567"));
        assert_eq!(
            normalize_chat_id("@mon_canal").as_deref(),
            Some("@mon_canal")
        );
    }

    /// Blank, malformed or oversized ids are rejected.
    #[test]
    fn normalize_chat_id_rejects_garbage() {
        assert_eq!(normalize_chat_id("   "), None);
        assert_eq!(normalize_chat_id(""), None);
        assert_eq!(normalize_chat_id("-"), None);
        assert_eq!(normalize_chat_id("123"), None);
        assert_eq!(normalize_chat_id("@ab"), None);
        assert_eq!(normalize_chat_id("@bad-name"), None);
        assert_eq!(normalize_chat_id(&"1".repeat(65)), None);
    }

    /// A realistic `<id>:<secret>` token is accepted, with whitespace trimmed.
    #[test]
    fn normalize_bot_token_accepts_a_botfather_token() {
        let token = "123456789:AAF-3xY_z9Bq2LmN4pQrS8tUvWxYz012345";
        assert_eq!(
            normalize_bot_token(&format!("  {token}  ")).as_deref(),
            Some(token)
        );
    }

    /// Missing separator, short/invalid id or secret, and whitespace are rejected.
    #[test]
    fn normalize_bot_token_rejects_garbage() {
        for bad in [
            "",
            "123456789",
            "abc:AAF-3xY_z9Bq2LmN4pQrS8tUvWxYz012345",
            "123:AAF-3xY_z9Bq2LmN4pQrS8tUvWxYz012345",
            "123456789:short",
            "123456789:bad secret with spaces",
            "123456789:AAF-3xY_z9Bq2LmN4pQrS8tUvWxYz012345 extra",
        ] {
            assert_eq!(normalize_bot_token(bad), None, "accepted: {bad}");
        }
    }
}
