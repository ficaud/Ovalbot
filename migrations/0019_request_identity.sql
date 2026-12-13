-- A generation must not be reused, even after deleting and recreating a row.
ALTER TABLE ticket_requests ADD COLUMN request_id TEXT;
UPDATE ticket_requests SET request_id = lower(hex(randomblob(16)));
CREATE UNIQUE INDEX idx_ticket_request_identity ON ticket_requests(request_id);
CREATE TRIGGER identify_manual_request AFTER INSERT ON ticket_requests
WHEN NEW.request_id IS NULL
BEGIN
    UPDATE ticket_requests SET request_id=lower(hex(randomblob(16)))
    WHERE user_id=NEW.user_id AND match_id=NEW.match_id;
END;
ALTER TABLE ticket_offers ADD COLUMN claim_request_id TEXT;
UPDATE ticket_offers AS o SET claim_request_id = (
    SELECT request_id FROM ticket_requests r
    WHERE r.user_id = o.claimed_by AND r.match_id = o.match_id
) WHERE o.claimed_by IS NOT NULL;
UPDATE ticket_offers SET claimed_by=NULL, reservation_id=NULL, expires_at=NULL
WHERE claimed_by IS NOT NULL AND claim_request_id IS NULL AND purchased_at IS NULL;

-- A paid seat stays unavailable on the market but belongs only to its
-- original order. Unlinked claims are possible for standalone scanner users.
CREATE VIEW current_ticket_claims AS
SELECT o.* FROM ticket_offers o
WHERE o.claimed_by IS NOT NULL AND (o.claim_request_id IS NULL OR EXISTS (
    SELECT 1 FROM ticket_requests r WHERE r.request_id=o.claim_request_id
    AND r.user_id=o.claimed_by AND r.match_id=o.match_id
));
