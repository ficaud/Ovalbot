//! Durable private cart deliveries. One worker serves the single scanner process.
use super::checkout::{CheckoutTarget, CART_URL};
use crate::services::{channels::alerts::CartAlert, notifications, state::AppState};
use sqlx::{Sqlite, Transaction};

/// Configured transports and current recipient preferences.
#[derive(sqlx::FromRow)]
struct Contact {
    email: String,
    telegram_id: Option<String>,
    notify_email: bool,
    notify_telegram: bool,
}

/// Recipient data stays in users and is refreshed before each delivery.
async fn contact(state: &AppState, user: i64) -> Result<Contact, sqlx::Error> {
    sqlx::query_as("SELECT email,telegram_id,notify_email,notify_telegram FROM users WHERE id=?")
        .bind(user)
        .fetch_one(&state.pool)
        .await
}

impl Contact {
    /// A broadcast mirror cannot substitute for a private channel.
    fn enabled(&self, state: &AppState, channel: &str) -> bool {
        match channel {
            "email" => {
                self.notify_email && !self.email.trim().is_empty() && state.mailer.configured()
            }
            "telegram" => {
                self.notify_telegram
                    && self
                        .telegram_id
                        .as_ref()
                        .is_some_and(|id| !id.trim().is_empty())
                    && state.telegram.configured()
            }
            _ => false,
        }
    }
}

/// Use the same channel rules for the home page and checkout.
pub(crate) fn reachable(state: &AppState, user: &crate::common::models::User) -> bool {
    let contact = Contact {
        email: user.email.clone(),
        telegram_id: user.telegram_id.clone(),
        notify_email: user.notify_email,
        notify_telegram: user.notify_telegram,
    };
    contact.enabled(state, "email") || contact.enabled(state, "telegram")
}

/// Delivery metadata shared by all packs of one wave.
pub(super) struct Wave<'a> {
    id: String,
    target: &'a CheckoutTarget,
    total: u32,
    user: i64,
    channels: Vec<&'static str>,
}

impl<'a> Wave<'a> {
    /// Fail closed before login when the account cannot receive alerts.
    pub(super) async fn prepare(
        state: &AppState,
        user: i64,
        target: &'a CheckoutTarget,
        total: u32,
    ) -> Option<Self> {
        let recipient = contact(state, user)
            .await
            .map_err(|e| tracing::warn!(user,%e,"cart contact lookup failed"))
            .ok()?;
        let mut channels: Vec<_> = ["email", "telegram"]
            .into_iter()
            .filter(|c| recipient.enabled(state, c))
            .collect();
        if channels.is_empty() {
            tracing::warn!(user, "checkout skipped: no configured private channel");
            return None;
        }
        channels.push("mirror");
        Some(Self {
            id: hex::encode(rand::random::<[u8; 16]>()),
            target,
            total,
            user,
            channels,
        })
    }
    /// Recheck preferences after login and between packs.
    pub(super) async fn refresh(&mut self, state: &AppState) -> bool {
        let Ok(recipient) = contact(state, self.user).await else {
            return false;
        };
        self.channels
            .retain(|channel| *channel == "mirror" || recipient.enabled(state, channel));
        self.channels.iter().any(|channel| *channel != "mirror")
    }

    /// Commit the delivery intent with the reservation itself.
    pub(super) async fn enqueue(
        &self,
        tx: &mut Transaction<'_, Sqlite>,
        reservation: &str,
    ) -> Result<(), sqlx::Error> {
        for channel in &self.channels {
            sqlx::query(
                "INSERT INTO cart_notifications
  (wave,reservation_id,user_id,match_id,channel,opponent,game_date,link,total)
  VALUES(?,?,?,?,?,?,?,?,?)",
            )
            .bind(&self.id)
            .bind(reservation)
            .bind(self.user)
            .bind(self.target.match_id)
            .bind(*channel)
            .bind(&self.target.title)
            .bind(&self.target.date)
            .bind(&self.target.resale_link)
            .bind(i64::from(self.total))
            .execute(&mut **tx)
            .await?;
        }
        Ok(())
    }
}

/// Backoff is measured from the end of the last attempt.
fn delay(attempts: i64) -> i64 {
    match attempts {
        0 => 10,
        1 => 30,
        2 => 60,
        3 => 120,
        _ => 180,
    }
}

/// One pending channel for a complete checkout wave.
#[derive(sqlx::FromRow)]
struct Delivery {
    wave: String,
    channel: String,
    user_id: i64,
    match_id: i64,
    opponent: String,
    game_date: String,
    link: String,
    total: i64,
    attempts: i64,
}

/// Process due channels in insertion order. Expired and released packs are discarded.
pub(super) async fn flush(state: &AppState) -> Result<(), sqlx::Error> {
    let rows = sqlx::query_as::<_, Delivery>(
        "SELECT * FROM cart_notifications WHERE due<=unixepoch()
  GROUP BY wave,channel ORDER BY min(id)",
    )
    .fetch_all(&state.pool)
    .await?;
    for row in rows {
        if state.orders.busy(row.user_id, row.match_id) {
            continue;
        }
        if let Err(e) = row.deliver(state).await {
            tracing::error!(%e,"cart delivery database error");
        }
    }
    Ok(())
}

impl Delivery {
    /// Recompute live counts after any preceding slow transport or restart.
    async fn deliver(&self, state: &AppState) -> Result<(), sqlx::Error> {
        let user = self.user_id;
        let recipient = contact(state, user).await?;
        let (added, claimed, failed): (i64, i64, bool) = sqlx::query_as(
            "SELECT COUNT(n.id),COUNT(*),COALESCE(MAX(r.status='failed'),0)
 FROM current_ticket_claims o JOIN ticket_requests r ON r.request_id=o.claim_request_id
 LEFT JOIN cart_notifications n ON n.reservation_id=o.reservation_id AND n.wave=? AND n.channel=?
 AND o.purchased_at IS NULL AND o.expires_at>unixepoch()
 WHERE o.claimed_by=? AND o.match_id=? AND (o.expires_at IS NULL OR o.expires_at>unixepoch())",
        )
        .bind(&self.wave)
        .bind(&self.channel)
        .bind(user)
        .bind(self.match_id)
        .fetch_one(&state.pool)
        .await?;
        let alert = CartAlert {
            opponent: self.opponent.clone(),
            date: self.game_date.clone(),
            match_link: self.link.clone(),
            cart_link: CART_URL.into(),
            added: added as usize,
            claimed: claimed as usize,
            total: self.total as u32,
            failed,
        };
        let channel = self.channel.as_str();
        let done = if added == 0 {
            true
        } else if channel == "mirror" {
            notifications::mirror_to_broadcast(state, &[user], &alert.telegram_text(), true).await;
            true
        } else if !recipient.enabled(state, channel) {
            // Never send to a muted channel. A disabled transport may return on restart.
            match channel {
                "email" => !recipient.notify_email,
                _ => !recipient.notify_telegram || recipient.telegram_id.is_none(),
            }
        } else if channel == "email" {
            state
                .mailer
                .send_cart_alert(&recipient.email, &alert)
                .await
                .is_ok()
        } else {
            state
                .telegram
                .send_message_html(
                    recipient.telegram_id.as_deref().unwrap_or_default(),
                    &alert.telegram_text(),
                )
                .await
                .is_ok()
        };
        if done {
            sqlx::query("DELETE FROM cart_notifications WHERE wave=? AND channel=?")
                .bind(&self.wave)
                .bind(channel)
                .execute(&state.pool)
                .await?;
        } else {
            let seconds = delay(self.attempts);
            tracing::warn!(user, channel, seconds, "cart notification deferred");
            sqlx::query(
                "UPDATE cart_notifications SET attempts=attempts+1,due=unixepoch()+?
  WHERE wave=? AND channel=?",
            )
            .bind(seconds)
            .bind(&self.wave)
            .bind(channel)
            .execute(&state.pool)
            .await?;
        }
        Ok(())
    }
}

#[test]
fn retry_intervals_are_capped() {
    assert_eq!([0, 1, 2, 3, 4, 50].map(delay), [10, 30, 60, 120, 180, 180]);
}
