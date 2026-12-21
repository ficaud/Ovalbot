-- Pending deliveries only. A wave groups multiple atomic pack reservations.
CREATE TABLE cart_notifications (
    id INTEGER PRIMARY KEY,
    wave TEXT NOT NULL,
    reservation_id TEXT NOT NULL,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    match_id INTEGER NOT NULL,
    channel TEXT NOT NULL CHECK(channel IN ('email','telegram','mirror')),
    opponent TEXT NOT NULL,
    game_date TEXT NOT NULL,
    link TEXT NOT NULL,
    total INTEGER NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    due INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE(reservation_id,channel)
);
CREATE INDEX cart_due ON cart_notifications(due);
CREATE INDEX cart_wave ON cart_notifications(wave,channel);
CREATE INDEX offer_reservation ON ticket_offers(reservation_id);
