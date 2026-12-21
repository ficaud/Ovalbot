export type Role = 'admin' | 'user';
export type Status = 'active' | 'waiting';

export interface UserView {
  id: number;
  email: string;
  status: Status;
  role: Role;
  created_at: string;
  activated_at: string | null;
  telegram_linked: boolean;
  cart_alerts_available?: boolean;
  notify_email: boolean;
  notify_telegram: boolean;
  /** The saved billetterie email for the bot's automatic add-to-cart (null = not configured). */
  shop_email: string | null;
}

/** Admin-configured Telegram broadcast channel (the bot token is never returned). */
export interface TelegramChannelView {
  chat_id: string | null;
  has_token: boolean;
}

export interface VersionInfo {
  version: string;
}

export interface RegisterResult {
  email: string;
  status: Status;
}

export interface TeamView {
  id: string;
  name: string;
}

/** Bot resale statistics for one match (null = never seen on resale by the bot). */
export interface MatchStats {
  /** Distinct seats the bot has ever seen on this match's resale. */
  seats_seen: number;
  /** Seats of that listing already taken by a user's cart (claimed by the bot). */
  seats_claimed: number;
}

export interface MatchView {
  id: number;
  team: string;
  team_id: string;
  opponent: string;
  opponent_id: string;
  kickoff: string;
  status: string;
  stats: MatchStats | null;
}

export type TicketKind = 'single' | 'duo' | 'group' | 'notify';

export interface TicketRequestDraft {
  matchId: number;
  kind: TicketKind;
  single: { quantity: number; maxPriceCents: number | null };
  duo: { maxPriceCents: number | null };
  group: { places: number };
}

export type TicketRequestInput =
  | { kind: 'single'; quantity: number; max_price_cents: number }
  | { kind: 'duo'; max_price_cents: number }
  | { kind: 'group'; places: number }
  | { kind: 'notify' };

export type TicketRequestStatus =
  | 'pending'
  | 'accepted'
  | 'purchased'
  | 'failed'
  | 'expired'
  | 'cancelled';

export interface TicketRequestView {
  paid: number;
  reservations: { id: string; pack_id: number; seats: number; expires_at: number }[];
  match_id: number;
  kind: TicketKind;
  quantity: number | null;
  max_price_cents: number | null;
  places: number | null;
  status: TicketRequestStatus;
  created_at: string;
  updated_at: string;
}

export type FeedbackKind = 'bug' | 'suggestion';

export interface FeedbackInput {
  kind: FeedbackKind;
  message: string;
}

/** One stored feedback report, as read back on the admin page. */
export interface FeedbackReportView {
  id: number;
  kind: FeedbackKind;
  message: string;
  /** Author account email (admins only). */
  reporter_email: string;
  created_at: string;
}
