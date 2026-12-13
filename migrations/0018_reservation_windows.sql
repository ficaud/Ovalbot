-- UTC Unix seconds. Existing carts get a full grace window at upgrade;
-- first_seen_at is not evidence of when the user obtained the seat.
ALTER TABLE ticket_offers ADD COLUMN reservation_id TEXT;
ALTER TABLE ticket_offers ADD COLUMN expires_at INTEGER;
ALTER TABLE ticket_offers ADD COLUMN purchased_at INTEGER;

UPDATE ticket_offers SET purchased_at = unixepoch()
WHERE EXISTS (SELECT 1 FROM ticket_requests r WHERE r.user_id = claimed_by
              AND r.match_id = ticket_offers.match_id AND r.status = 'purchased');

UPDATE ticket_offers SET reservation_id = lower(hex(randomblob(16))), expires_at = unixepoch() + 1200
WHERE claimed_by IS NOT NULL AND purchased_at IS NULL;

-- A pack is indivisible, including for payment of pre-upgrade reservations.
UPDATE ticket_offers AS t SET reservation_id = (
    SELECT min(o.reservation_id) FROM ticket_offers o
    WHERE o.match_id = t.match_id AND o.pack_id = t.pack_id AND o.claimed_by = t.claimed_by
) WHERE reservation_id IS NOT NULL;

CREATE INDEX idx_pending_expiry ON ticket_offers(expires_at) WHERE expires_at IS NOT NULL;
