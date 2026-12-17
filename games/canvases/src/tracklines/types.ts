import type { MapCity } from './board';

export type Card = 'red' | 'orange' | 'yellow' | 'green' | 'blue' | 'purple' | 'wild';
export type RouteColor = Card | 'any';
export type AiLevel = 'easy' | 'steady' | 'sharp';

export type CityView = MapCity & { in_play: boolean };

export type RouteView = {
  id: number;
  from: string;
  to: string;
  length: number;
  color: Exclude<RouteColor, 'wild'>;
  twin: number | null;
  owner: string | null;
  points: number;
  /** Closed at this table size. */
  in_play: boolean;
  /** Who washed this unbuilt route out. */
  washed_by: string | null;
};

export type TicketReveal = { from_name: string; to_name: string; points: number; done: boolean };

export type PlayerView = {
  id: string;
  name: string;
  avatar_url: string;
  is_ai: boolean;
  level: AiLevel;
  is_host: boolean;
  is_active: boolean;
  away: boolean;
  /** Still choosing which opening tickets to keep. */
  choosing: boolean;
  seat: number;
  cars: number;
  hand_size: number;
  /** How many tickets they hold; which ones stays hidden until the end. */
  tickets: number;
  rights_left: number;
  washouts_left: number;
  rights: number[];
  /** Built points during the game, the full score once it is over. */
  score: number;
  route_points: number;
  ticket_points: number;
  tickets_done: number;
  tickets_failed: number;
  bonus_points: number;
  longest_bonus: number;
  most_tickets_bonus: number;
  rights_bonus: number;
  longest: number;
  claimed: number[];
  revealed: TicketReveal[];
};

export type Payment = { card: Card; count: number; wilds: number; extra: number };
export type RouteOffer = {
  route: number;
  payments: Payment[];
  refusal: string | null;
  /** Ways to pay for running rights over a rival's route. */
  rights: Payment[];
  rights_refusal: string | null;
  can_wash: boolean;
  wash_refusal: string | null;
};

export type TicketView = {
  id: number;
  from: string;
  to: string;
  from_name: string;
  to_name: string;
  points: number;
  done: boolean;
  path: number[];
  missing: number[];
  /** Rival routes on the way, which need running rights. */
  rights: number[];
  cars_needed: number;
  /** Cars of the way shared with the player's other tickets. */
  shared_cars: number;
  out_of_reach: boolean;
  blocked: boolean;
  /** When and why it could no longer be finished. */
  lost: string | null;
};

export type Suggestion =
  | { kind: 'build'; route: number }
  | { kind: 'buy_rights'; route: number }
  | { kind: 'washout'; route: number }
  | { kind: 'take_card'; slot: number | null }
  | { kind: 'take_tickets' }
  | { kind: 'keep_tickets'; keep: number[] };

export type LogLine = { seq: number } & (
  | { kind: 'joined'; player: string }
  | { kind: 'took_card'; player: string; card: Card | null }
  | { kind: 'market_cleared' }
  | { kind: 'built'; player: string; route: number; points: number; repaired: boolean }
  | { kind: 'rights'; player: string; route: number; owner: string; points: number }
  | { kind: 'washout'; player: string; route: number }
  | { kind: 'took_tickets'; player: string; kept: number }
  | { kind: 'skipped'; player: string }
  | { kind: 'autoplayed'; player: string }
  | { kind: 'last_round'; player: string }
  | { kind: 'finished'; winner: string }
);

export type Projection = { routes: number; tickets_joined: number; tickets_open: number; longest: number; total: number };

export type Viewer = {
  id: string;
  seated: boolean;
  is_host: boolean;
  is_active: boolean;
  hand: { card: Card; count: number }[];
  tickets: TicketView[];
  ticket_offer: TicketView[];
  must_keep: number;
  offers: RouteOffer[];
  cards_to_take: number;
  market_open: boolean[];
  can_build: boolean;
  can_take_tickets: boolean;
  ticket_refusal: string | null;
  projection: Projection;
  suggestion: Suggestion | null;
  refusal: { seq: number; text: string } | null;
};

export type Game = {
  stage: 'lobby' | 'playing' | 'finished';
  phase: 'start' | 'drew_one' | 'choosing_tickets';
  turn: number;
  length: 'quick' | 'full';
  ai_level: AiLevel;
  seats: number;
  /** The table size whose part of the map is in play: a full game plays one size up. */
  region: number;
  /** Cities west of this longitude are out of play at this table size. */
  west_edge: number;
  cars_per_player: number;
  last_round_cars: number;
  longest_line_bonus: number;
  most_tickets_bonus: number;
  unused_rights_points: number;
  washout_repair: number;
  host_id: string | null;
  active_player_id: string | null;
  last_round: { by: string; turns_left: number } | null;
  turn_seconds_left: number | null;
  players: PlayerView[];
  viewer: Viewer;
  market: Card[];
  deck_count: number;
  ticket_deck_count: number;
  cities: CityView[];
  routes: RouteView[];
  winner_id: string | null;
  longest_line: string[];
  log: LogLine[];
};

/** What the HUD and the board ask the table to do; the canvas sends each to the server, or to the intro. */
export type Act =
  | { kind: 'join' }
  | { kind: 'add_ai' }
  | { kind: 'remove_ai' }
  | { kind: 'leave' }
  | { kind: 'set_length'; length: Game['length'] }
  | { kind: 'set_ai_level'; level: AiLevel }
  | { kind: 'start' }
  | { kind: 'draw_card'; slot: number | null }
  | { kind: 'claim_route'; route: number; color: Card }
  | { kind: 'buy_rights'; route: number; color: Card }
  | { kind: 'washout'; route: number }
  | { kind: 'draw_tickets' }
  | { kind: 'keep_tickets'; keep: number[] }
  | { kind: 'reset' };
