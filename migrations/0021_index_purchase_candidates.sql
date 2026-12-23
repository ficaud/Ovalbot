-- Keep the pending buyer queue in serving order without sorting notify rows.
CREATE INDEX pending_buyers ON ticket_requests(match_id, created_at, user_id)
WHERE status = 'pending' AND kind IN ('single', 'duo', 'group');

-- Cover the per-buyer count and its request-generation check. Unclaimed
-- historical offers need no index entry.
CREATE INDEX claims_by_buyer ON ticket_offers(match_id, claimed_by, claim_request_id)
WHERE claimed_by IS NOT NULL;
