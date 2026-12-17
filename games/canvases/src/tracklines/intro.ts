// The playable introduction: a few guided turns on the real board, run entirely
// in the browser. It builds the same view the server sends, so the board and
// the HUD draw it like any game, and nothing reaches the table other people
// are sitting at.

import type { Act, Card, CityView, Game, LogLine, Payment, RouteOffer, RouteView, TicketView } from './types';
import { CARD_LABEL } from './symbols';

export const INTRO_OPPONENT = 'intro-opponent';
const TICKET = { id: 1, from: 'glassmoor', to: 'thornfield', points: 4, path: [15, 21] };
const BLUE_ROUTE = 21;
const GREY_ROUTE = 15;
const OPPONENT_ROUTE = 43;
/** The intro plays on the two-player board. */
const WEST_EDGE = -96;
const CARS = 22;
const ROUTE_POINTS = [0, 1, 2, 4, 7, 11, 17];

export type IntroStepId = 'ticket' | 'stake' | 'take_blue' | 'take_deck' | 'opponent' | 'build_blue' | 'opponent_cards' | 'build_grey' | 'done';

export type IntroStep = {
  id: IntroStepId;
  title: string;
  body: string;
  /** What moves the intro on: something the player does on the board, or the Next button. */
  wants: 'ticket' | 'read' | 'card' | 'deck' | 'build' | 'wait' | 'next';
  /** The route the board should point at. */
  route?: number;
  /** The face-up card to point at. */
  card?: Card;
};

const STEPS: IntroStep[] = [
  {
    id: 'ticket',
    title: 'Your ticket is your goal',
    body: 'This ticket asks you to join Chicago and Kansas City with your own track. Select the ticket to see the way on the map.',
    wants: 'ticket',
  },
  {
    id: 'stake',
    title: 'Tickets are secret, and they are a stake',
    body: 'Nobody else sees your tickets, only how many you hold. At the end a joined ticket adds its points and one still open takes the same points away. This one is +4 or -4. Your panel shows where you would finish if the game ended now.',
    wants: 'read',
  },
  {
    id: 'take_blue',
    title: 'Routes cost cards',
    body: 'The way there is two routes. Omaha to Kansas City is blue and 2 long, so it costs 2 blue cards. You hold 1. Take the blue card from the face-up row.',
    wants: 'card',
    card: 'blue',
  },
  {
    id: 'take_deck',
    title: 'Two cards make a turn',
    body: 'You take 2 cards on a turn. Take the second from the deck. Deck cards are a surprise.',
    wants: 'deck',
  },
  {
    id: 'opponent',
    title: 'Everyone builds on the same map',
    body: 'Now the practice opponent takes a turn. A route someone builds is closed to everyone else, and there are fewer routes than players need. Wait too long and a route can be gone. Cutting a rival off is part of the game; the answer is a longer way round, or once a game, paying for running rights over their track.',
    wants: 'wait',
  },
  {
    id: 'build_blue',
    title: 'Build your first route',
    body: 'You hold 2 blue cards now. Select the glowing route between Omaha and Kansas City, then press Build.',
    wants: 'build',
    route: BLUE_ROUTE,
  },
  {
    id: 'opponent_cards',
    title: 'You scored',
    body: 'That was 2 points, and 2 of your cars are on the board. Building is a whole turn, so the practice opponent goes again.',
    wants: 'wait',
  },
  {
    id: 'build_grey',
    title: 'Grey routes take any one color',
    body: 'Chicago to Omaha is grey: pay with 2 cards of the same color, whichever you like. A wild card stands in for any color. Select the route and build it to finish your ticket.',
    wants: 'build',
    route: GREY_ROUTE,
  },
  {
    id: 'done',
    title: 'Ticket finished. That is the game',
    body: 'Each turn you take 2 cards, build a route, or take new tickets. The game ends one round after someone is down to 2 cars or fewer, so running a rival out of time is a real plan. Then every ticket is shown: joined ones add, open ones cost. The longest line and the most tickets joined earn 10 more each. Most points wins.',
    wants: 'next',
  },
];

function payments(route: RouteView, hand: Map<Card, number>): Payment[] {
  const wilds = hand.get('wild') ?? 0;
  const colors: Card[] = route.color === 'any' ? ['red', 'orange', 'yellow', 'green', 'blue', 'purple'] : [route.color];
  const out: Payment[] = [];
  for (const card of colors) {
    const have = hand.get(card) ?? 0;
    if (have > 0 && have + wilds >= route.length) out.push({ card, count: Math.min(have, route.length), wilds: Math.max(0, route.length - have), extra: 0 });
  }
  if (wilds >= route.length) out.push({ card: 'wild', count: 0, wilds: route.length, extra: 0 });
  return out.sort((a, b) => a.wilds - b.wilds || (hand.get(a.card) ?? 0) - (hand.get(b.card) ?? 0));
}

export class Intro {
  private index = 0;
  private hand = new Map<Card, number>([['blue', 1], ['red', 2], ['green', 1]]);
  private market: Card[] = ['yellow', 'blue', 'red', 'purple', 'green'];
  private owners = new Map<number, string>();
  private log: LogLine[] = [];
  private drew = 0;
  private yourTurn = true;
  private timers: ReturnType<typeof setTimeout>[] = [];
  /** A gentle correction when the player tries something the step is not about. */
  nudge: string | null = null;

  constructor(
    private board: Pick<Game, 'cities' | 'routes'>,
    private me: { id: string; name: string },
    private changed: () => void,
  ) {}

  get step(): IntroStep {
    return STEPS[this.index];
  }

  get progress() {
    return { at: this.index + 1, of: STEPS.length };
  }

  stop() {
    this.timers.forEach(clearTimeout);
    this.timers = [];
  }

  private later(ms: number, run: () => void) {
    this.timers.push(setTimeout(() => {
      run();
      this.changed();
    }, ms));
  }

  private advance() {
    this.index = Math.min(this.index + 1, STEPS.length - 1);
    this.nudge = null;
    if (this.step.id === 'opponent') {
      this.later(1600, () => this.opponentBuilds());
      this.later(3400, () => this.backToYou());
    }
    if (this.step.id === 'opponent_cards') {
      this.later(1500, () => this.note({ kind: 'took_card', player: INTRO_OPPONENT, card: 'yellow' }));
      this.later(2500, () => this.note({ kind: 'took_card', player: INTRO_OPPONENT, card: null }));
      this.later(3600, () => this.backToYou());
    }
  }

  private note(line: Record<string, unknown>) {
    this.log.push({ seq: this.log.length, ...line } as LogLine);
  }

  private opponentBuilds() {
    this.owners.set(OPPONENT_ROUTE, INTRO_OPPONENT);
    this.note({ kind: 'built', player: INTRO_OPPONENT, route: OPPONENT_ROUTE, points: 2 });
  }

  private backToYou() {
    this.yourTurn = true;
    this.drew = 0;
    this.advance();
  }

  private take(card: Card) {
    this.hand.set(card, (this.hand.get(card) ?? 0) + 1);
    this.drew += 1;
  }

  private routeName(id: number) {
    const route = this.board.routes.find((r) => r.id === id);
    const city = (cityId?: string) => this.board.cities.find((c) => c.id === cityId)?.name ?? '';
    return `${city(route?.from)} to ${city(route?.to)}`;
  }

  /** The Next button on a step that only explains. */
  next() {
    if (this.step.wants === 'read') {
      this.advance();
      this.changed();
    }
  }

  /** The ticket was selected in the list or on the board. */
  ticketShown() {
    if (this.step.wants === 'ticket') {
      this.advance();
      this.changed();
    }
  }

  act(action: Act) {
    const step = this.step;
    this.nudge = null;
    if (action.kind === 'draw_card') {
      if (step.wants === 'card' && action.slot !== null && this.market[action.slot] === step.card) {
        this.take(this.market[action.slot]);
        this.note({ kind: 'took_card', player: this.me.id, card: step.card });
        this.market[action.slot] = 'orange';
        this.advance();
      } else if (step.wants === 'deck' && action.slot === null) {
        this.take('wild');
        this.note({ kind: 'took_card', player: this.me.id, card: null });
        this.yourTurn = false;
        this.advance();
      } else if (step.wants === 'card') {
        this.nudge = `For this step, take the ${CARD_LABEL[step.card!].toLowerCase()} card from the face-up row.`;
      } else if (step.wants === 'deck') {
        this.nudge = 'For this step, take your second card from the deck.';
      } else {
        this.nudge = 'You have the cards you need. Build the glowing route.';
      }
    } else if (action.kind === 'claim_route') {
      const route = this.board.routes.find((r) => r.id === action.route);
      const payment = route && payments(route, this.hand).find((p) => p.card === action.color);
      if (step.wants === 'build' && route && route.id === step.route && payment) {
        this.hand.set(payment.card, (this.hand.get(payment.card) ?? 0) - payment.count);
        this.hand.set('wild', (this.hand.get('wild') ?? 0) - payment.wilds);
        this.owners.set(route.id, this.me.id);
        this.note({ kind: 'built', player: this.me.id, route: route.id, points: ROUTE_POINTS[route.length] });
        if (TICKET.path.every((id) => this.owners.get(id) === this.me.id)) {
          this.note({ kind: 'ticket_done', player: this.me.id, from: TICKET.from, to: TICKET.to, points: TICKET.points });
        }
        this.yourTurn = step.id === 'build_grey';
        this.advance();
      } else {
        this.nudge = 'For this step, build the glowing route.';
      }
    } else if (action.kind === 'draw_tickets' || action.kind === 'keep_tickets') {
      this.nudge = 'You will take new tickets in a real game. For now, follow the step above.';
    } else if (action.kind === 'buy_rights' || action.kind === 'washout') {
      this.nudge = 'Running rights and washouts come later in a real game. For now, follow the step above.';
    }
    this.changed();
  }

  /** The intro as a game view, shaped exactly like the one the server sends. */
  view(): Game {
    const step = this.step;
    const cities: CityView[] = this.board.cities.map((city) => ({ ...city, in_play: city.longitude > WEST_EDGE }));
    const open = new Set(cities.filter((city) => city.in_play).map((city) => city.id));
    const routes: RouteView[] = this.board.routes.map((route) => ({
      ...route, owner: this.owners.get(route.id) ?? null, washed_by: null, in_play: open.has(route.from) && open.has(route.to),
    }));
    const mine = routes.filter((route) => route.owner === this.me.id);
    const ticketDone = TICKET.path.every((id) => this.owners.get(id) === this.me.id);
    const cityName = (id: string) => this.board.cities.find((city) => city.id === id)?.name ?? id;
    const missing = TICKET.path.filter((id) => this.owners.get(id) !== this.me.id);
    const ticket: TicketView = {
      id: TICKET.id,
      from: TICKET.from,
      to: TICKET.to,
      from_name: cityName(TICKET.from),
      to_name: cityName(TICKET.to),
      points: TICKET.points,
      out_of_reach: false,
      blocked: false,
      lost: null,
      done: ticketDone,
      path: ticketDone ? [] : TICKET.path,
      missing,
      rights: [],
      cars_needed: missing.length * 2,
      shared_cars: 0,
    };
    const acting = this.yourTurn && step.id !== 'done';
    const buildNow = acting && step.wants === 'build';
    // Only the step's own route can be built, so a stray click cannot take the intro off its rails.
    const offers: RouteOffer[] = routes
      .filter((route) => !route.owner && route.in_play)
      .map((route) => {
        const ways = payments(route, this.hand);
        const quiet = { rights: [], rights_refusal: null, can_wash: false, wash_refusal: 'Washouts come later in a real game.' };
        if (buildNow && route.id !== step.route) {
          return { route: route.id, payments: [], refusal: `For this step, build the glowing route: ${this.routeName(step.route!)}.`, ...quiet };
        }
        return {
          route: route.id,
          payments: ways,
          refusal: ways.length ? null : `This route costs ${route.length} ${route.color === 'any' ? 'cards of one color' : `${route.color} cards`}. Take cards first.`,
          ...quiet,
        };
      });
    const opponentRoutes = routes.filter((route) => route.owner === INTRO_OPPONENT);
    const player = (id: string, name: string, seat: number, isAi: boolean, built: RouteView[], tickets: number) => {
      const points = built.reduce((sum, route) => sum + route.points, 0);
      const cars = CARS - built.reduce((sum, route) => sum + route.length, 0);
      return {
        id, name, avatar_url: '', is_ai: isAi, level: 'steady' as const, is_host: false,
        is_active: isAi ? !acting && step.id !== 'done' : acting, away: false, choosing: false, seat, cars,
        hand_size: isAi ? 5 : [...this.hand.values()].reduce((sum, n) => sum + n, 0),
        tickets: isAi ? 2 : 1, rights_left: 1, washouts_left: 1, rights: [],
        score: points, route_points: points, ticket_points: 0, tickets_done: tickets, tickets_failed: 0,
        bonus_points: 0, longest_bonus: 0, most_tickets_bonus: 0, rights_bonus: 0,
        longest: built.reduce((sum, route) => sum + route.length, 0), claimed: built.map((route) => route.id), revealed: [],
      };
    };
    return {
      stage: 'playing',
      phase: this.drew === 1 ? 'drew_one' : 'start',
      turn: this.log.length,
      length: 'quick',
      ai_level: 'steady',
      seats: 2,
      region: 2,
      west_edge: WEST_EDGE,
      cars_per_player: CARS,
      last_round_cars: 2,
      longest_line_bonus: 10,
      most_tickets_bonus: 10,
      unused_rights_points: 3,
      washout_repair: 2,
      host_id: null,
      active_player_id: step.id === 'done' ? null : acting ? this.me.id : INTRO_OPPONENT,
      last_round: null,
      turn_seconds_left: null,
      players: [
        player(this.me.id, this.me.name, 0, false, mine, ticketDone ? 1 : 0),
        player(INTRO_OPPONENT, 'Practice AI', 1, true, opponentRoutes, 0),
      ],
      viewer: {
        id: this.me.id,
        seated: true,
        is_host: false,
        is_active: acting,
        hand: [...this.hand.entries()].filter(([, count]) => count > 0).map(([card, count]) => ({ card, count })),
        tickets: [ticket],
        ticket_offer: [],
        must_keep: 0,
        offers,
        cards_to_take: acting && (step.wants === 'card' || step.wants === 'deck') ? 2 - this.drew : 0,
        market_open: this.market.map(() => acting && (step.wants === 'card' || step.wants === 'deck')),
        can_build: buildNow,
        can_take_tickets: false,
        ticket_refusal: 'You will take new tickets in a real game.',
        projection: {
          routes: mine.reduce((sum, route) => sum + route.points, 0),
          tickets_joined: ticketDone ? TICKET.points : 0,
          tickets_open: ticketDone ? 0 : TICKET.points,
          longest: mine.length ? 10 : 0,
          total: mine.reduce((sum, route) => sum + route.points, 0) + (ticketDone ? TICKET.points : -TICKET.points) + (mine.length ? 10 : 0),
        },
        suggestion: buildNow && step.route ? { kind: 'build', route: step.route }
          : step.wants === 'card' ? { kind: 'take_card', slot: this.market.indexOf(step.card!) }
          : step.wants === 'deck' ? { kind: 'take_card', slot: null }
          : null,
        refusal: null,
      },
      market: [...this.market],
      deck_count: 52,
      ticket_deck_count: 30,
      cities,
      routes,
      winner_id: null,
      longest_line: [],
      log: this.log.slice(-20),
    };
  }
}

const key = (userId: string) => `tracklines.intro.${userId}`;

/** Whether this person has finished or skipped the intro on this device. */
export function introSeen(userId: string): boolean {
  try {
    return localStorage.getItem(key(userId)) !== null;
  } catch {
    return true;
  }
}

export function rememberIntro(userId: string, how: 'done' | 'skipped') {
  try {
    localStorage.setItem(key(userId), how);
  } catch {
    // Storage can be refused in a private window; introSeen then stays quiet rather than ask every visit.
  }
}
