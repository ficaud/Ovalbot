//! SQLite-backed cart delivery with best-effort resale and failure alerts. Independent queues keep
//! a slow resale fan-out from delaying actionable cart alerts.

use crate::services::channels::alerts::{CartAlert, SeatAlert};
use crate::services::{notifications, state::AppState};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// One FIFO worker per channel, owned by the scanner for its whole lifetime.
pub struct Dispatch {
    carts: mpsc::Sender<Option<(i64, CartAlert)>>,
    seats: mpsc::Sender<(u32, SeatAlert)>,
    workers: [JoinHandle<()>; 2],
}

impl Dispatch {
    /// Spawn the supervisors. Closing the senders drains pending events.
    pub fn start(state: &AppState) -> Self {
        let (carts, mut events) = mpsc::channel::<Option<(i64, CartAlert)>>(64);
        let app = state.clone();
        let cart_worker = tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(2));
            loop {
                let event = tokio::select! {event=events.recv()=>event,_=tick.tick()=>Some(None)};
                let closing = event.is_none();
                let state = app.clone();
                if let Err(e) = tokio::spawn(async move {
                    if let Some(Some((user, alert))) = event {
                        notifications::notify_cart_ready(&state, user, &alert).await;
                    }
                    if let Err(e) = super::outbox::flush(&state).await {
                        tracing::error!(%e,"cart outbox read failed");
                    }
                })
                .await
                {
                    tracing::error!(%e,"cart worker failed");
                }
                if closing {
                    break;
                }
            }
        });
        let (seats, seat_worker) = worker(state, |state, (game, alert)| async move {
            notifications::notify_new_seats(&state, game, &alert).await;
        });
        Self {
            carts,
            seats,
            workers: [cart_worker, seat_worker],
        }
    }

    /// Wake the worker early. A full queue is covered by periodic polling.
    pub(super) fn wake(&self) {
        let _ = self.carts.try_send(None);
    }
    /// Never wait for a transport or queue slot on the purchase path.
    pub(super) fn cart(&self, user: i64, alert: CartAlert) {
        if let Err(error) = self.carts.try_send(Some((user, alert))) {
            tracing::error!(user, %error, "cart notification dropped");
        }
    }

    /// Submit one resale event, regardless of subscriber count.
    pub(super) fn seats(&self, game: u32, alert: SeatAlert) {
        if let Err(error) = self.seats.try_send((game, alert)) {
            tracing::error!(game, %error, "resale notification dropped");
        }
    }

    /// Stop accepting work and wait for both queues to finish.
    pub async fn drain(self) {
        drop((self.carts, self.seats));
        for task in self.workers {
            if let Err(error) = task.await {
                tracing::error!(%error, "notification supervisor stopped");
            }
        }
    }
}

/// Isolate a panic in a single event without losing the remaining queue.
fn worker<T, F, Fut>(state: &AppState, deliver: F) -> (mpsc::Sender<T>, JoinHandle<()>)
where
    T: Send + 'static,
    F: Fn(AppState, T) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let (sender, mut events) = mpsc::channel(64);
    let state = state.clone();
    let task = tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            if let Err(error) = tokio::spawn(deliver(state.clone(), event)).await {
                tracing::error!(%error, "notification delivery task failed");
            }
        }
    });
    (sender, task)
}
