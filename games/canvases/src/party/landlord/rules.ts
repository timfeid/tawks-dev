import catalogJson from './catalog.json' with { type: 'json' };

export type Group =
  | 'docks'
  | 'cannery'
  | 'old_town'
  | 'market'
  | 'foundry'
  | 'strip'
  | 'parkside'
  | 'hilltop'
  | 'rails';

export type Kind =
  | { kind: 'cash' }
  | { kind: 'property'; group: Group }
  | { kind: 'wild'; groups: Group[] }
  | { kind: 'rent_day' }
  | { kind: 'rent_notice' }
  | { kind: 'takeover' }
  | { kind: 'lawyer_up' }
  | { kind: 'backroom_deal' }
  | { kind: 'trade_up' }
  | { kind: 'repo_man' }
  | { kind: 'fundraiser' }
  | { kind: 'renovation' }
  | { kind: 'payday' };

export type CardSpec = { id: number; kind: Kind; value: number; title: string };

export const CATALOG: CardSpec[] = catalogJson as CardSpec[];
export const card = (id: number) => CATALOG[id];

export const GROUPS: Group[] = [
  'docks',
  'cannery',
  'old_town',
  'market',
  'foundry',
  'strip',
  'parkside',
  'hilltop',
  'rails',
];

export const GROUP_INFO: Record<
  Group,
  { title: string; color: string; size: number; rents: number[] }
> = {
  docks: { title: 'The Docks', color: '#8b5a2b', size: 2, rents: [1, 3] },
  cannery: { title: 'Cannery Row', color: '#7dd3fc', size: 3, rents: [1, 2, 4] },
  old_town: { title: 'Old Town', color: '#f472b6', size: 3, rents: [1, 2, 5] },
  market: { title: 'Market Square', color: '#fb923c', size: 4, rents: [1, 2, 3, 6] },
  foundry: { title: 'Foundry District', color: '#ef4444', size: 3, rents: [2, 3, 6] },
  strip: { title: 'Sunset Strip', color: '#facc15', size: 3, rents: [2, 4, 7] },
  parkside: { title: 'Parkside', color: '#22c55e', size: 3, rents: [2, 4, 8] },
  hilltop: { title: 'Hilltop', color: '#3b82f6', size: 2, rents: [4, 9] },
  rails: { title: 'Rail Lines', color: '#1f2937', size: 4, rents: [1, 2, 4, 7] },
};

export const ACTION_TEXT: Record<string, string> = {
  rent_day: 'Pick one of your districts. Every rival pays you its rent.',
  rent_notice: 'Pick one of your districts and one rival. They pay you double its rent.',
  takeover: 'Take a full district from a rival. Its Renovation is left behind.',
  lawyer_up: 'Cancel an action a rival aims at you. Played only as an answer, when you are asked.',
  backroom_deal: 'Take one deed from a rival, who draws a card as their cut. Deeds in a full district are safe.',
  trade_up: 'Swap one of your deeds for a rival deed. Deeds in a full district are safe.',
  repo_man: 'Take the largest card in one rival bank.',
  fundraiser: 'Every rival pays you $1, plus $1 for every full district they own.',
  renovation: 'Add $2 rent to one of your districts, full or not. One for each district.',
  payday: 'Draw 2 cards.',
  cash: 'Money for your bank.',
};

export const isProperty = (spec: CardSpec) =>
  spec.kind.kind === 'property' || spec.kind.kind === 'wild';
export const groupsOf = (spec: CardSpec): Group[] => {
  const k = spec.kind;
  if (k.kind === 'property') return [k.group];
  if (k.kind === 'wild') return k.groups.length ? k.groups : GROUPS;
  return [];
};

/** Black or white, whichever reads on that colour. */
export function inkOn(hex: string): string {
  const n = parseInt(hex.slice(1), 16);
  const light = (0.299 * (n >> 16) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) / 255;
  return light > 0.58 ? '#0f172a' : '#ffffff';
}

const KIND_LABEL: Record<Kind['kind'], string> = {
  cash: 'Cash',
  property: 'Deed',
  wild: 'Deed',
  rent_day: 'Rent',
  rent_notice: 'Rent',
  takeover: 'Action',
  lawyer_up: 'Answer',
  backroom_deal: 'Action',
  trade_up: 'Action',
  repo_man: 'Action',
  fundraiser: 'Action',
  renovation: 'Building',
  payday: 'Action',
};
export const kindLabel = (spec: CardSpec) => KIND_LABEL[spec.kind.kind];

const GIST: Record<string, string> = {
  rent_day: 'Every rival pays rent on one district.',
  rent_notice: 'One rival pays double rent.',
  takeover: 'Take a rival full district.',
  lawyer_up: 'Cancel an action aimed at you.',
  backroom_deal: 'Take a loose deed. They draw 1.',
  trade_up: 'Swap a deed with a rival.',
  repo_man: "Take a rival's largest bank card.",
  fundraiser: 'Rivals pay $1, +$1 per full district.',
  renovation: '+$2 rent on one district.',
  payday: 'Draw 2 cards.',
};

/** The few words that fit on a small card; `cardText` is the whole rule. */
export function cardGist(spec: CardSpec): string {
  const k = spec.kind;
  if (k.kind === 'wild')
    return k.groups.length ? k.groups.map((g) => GROUP_INFO[g].title).join(' or ') : 'Any district.';
  return GIST[k.kind] ?? cardText(spec);
}

/** Cash is titled by its value, which the card already shows, and a two-district deed by its districts. */
export const cardTitle = (spec: CardSpec) =>
  spec.kind.kind === 'cash' ? 'Cash' : spec.kind.kind === 'wild' && spec.kind.groups.length ? 'Wild Deed' : spec.title;

export function cardText(spec: CardSpec): string {
  const k = spec.kind;
  if (k.kind === 'property') {
    const info = GROUP_INFO[k.group];
    return `A deed in ${info.title}. ${info.size} make the district full. Rent by deeds held: ${info.rents.map((r) => `$${r}`).join(' / ')}.`;
  }
  if (k.kind === 'wild')
    return k.groups.length
      ? `A deed for ${k.groups.map((g) => GROUP_INFO[g].title).join(' or ')}. Move it between them for free on your turn.`
      : 'A deed for any district. Move it for free on your turn. Worth nothing as payment.';
  return ACTION_TEXT[k.kind] ?? '';
}

export type LandlordSet = {
  group: Group;
  cards: number[];
  renovated: boolean;
  complete: boolean;
  rent: number;
};
export type LandlordPlayer = {
  seat: number;
  hand_size: number;
  bank: number[];
  bank_total: number;
  sets: LandlordSet[];
  complete: number;
};
export type Effect =
  | { kind: 'charge'; from: number; to: number; amount: number; what: string }
  | { kind: 'steal'; from: number; to: number; card: number }
  | { kind: 'swap'; from: number; to: number; take: number; give: number }
  | { kind: 'takeover'; from: number; to: number; group: Group }
  | { kind: 'seize'; from: number; to: number };
export type LandlordPhase =
  | { kind: 'turn'; seat: number; plays_left: number }
  | { kind: 'respond'; target: number; effect: Effect; cancelled: boolean; can_lawyer: boolean }
  | { kind: 'pay'; from: number; to: number; amount: number; what?: string; options: number[] | null }
  | { kind: 'discard'; seat: number; over: number }
  | { kind: 'over'; winner: number };
export type LandlordSeat = {
  user_id: string | null;
  name: string;
  avatar_url: string | null;
  character: string | null;
  connected: boolean;
};
export type LandlordLog = Record<string, unknown> & { type: string };
export type LandlordView = {
  players: LandlordPlayer[];
  hand: number[] | null;
  phase: LandlordPhase;
  seconds_left: number;
  seconds_total?: number;
  deck: number;
  discard_top: number | null;
  round: number;
  queued: number;
  log: LandlordLog[];
  log_total?: number;
  seats: LandlordSeat[];
  me: number | null;
};
export type LandlordAction =
  | { type: 'bank'; card: number }
  | { type: 'place'; card: number; group?: Group }
  | { type: 'move'; card: number; group: Group }
  | { type: 'payday'; card: number }
  | { type: 'rent'; card: number; group: Group; target?: number }
  | { type: 'repo'; card: number; target: number }
  | { type: 'fundraiser'; card: number }
  | { type: 'backroom'; card: number; target: number; take: number }
  | { type: 'trade'; card: number; target: number; take: number; give: number }
  | { type: 'takeover'; card: number; target: number; group: Group }
  | { type: 'build'; card: number; group: Group }
  | { type: 'end_turn' }
  | { type: 'discard'; cards: number[] }
  | { type: 'pay'; cards: number[] }
  | { type: 'lawyer'; card: number }
  | { type: 'accept' };

/** An action on its way to someone, as the thing they are asked about. */
export function describeEffect(effect: Effect, seats: LandlordSeat[]): string {
  const who = (s: number) => seats[s]?.name ?? 'Someone';
  switch (effect.kind) {
    case 'charge':
      return `${who(effect.to)} charges ${who(effect.from)} $${effect.amount} for ${effect.what}.`;
    case 'steal':
      return `${who(effect.to)} takes ${card(effect.card).title} from ${who(effect.from)}.`;
    case 'swap':
      return `${who(effect.to)} swaps ${card(effect.give).title} for ${who(effect.from)}'s ${card(effect.take).title}.`;
    case 'takeover':
      return `${who(effect.to)} takes over ${who(effect.from)}'s ${GROUP_INFO[effect.group].title}.`;
    case 'seize':
      return `${who(effect.to)} sends the Repo Man to ${who(effect.from)}'s bank.`;
  }
}

/** The seats a log line is about, for marking the ones that touch you. */
export function seatsIn(entry: LandlordLog): number[] {
  const effect = (entry.effect ?? {}) as Record<string, unknown>;
  return [entry.seat, entry.target, entry.from, entry.to, entry.winner, effect.from, effect.to].filter(
    (s): s is number => typeof s === 'number',
  );
}

export function describe(entry: LandlordLog, seats: LandlordSeat[]): string {
  const who = (s: unknown) => (typeof s === 'number' ? (seats[s]?.name ?? 'Someone') : 'Someone');
  const title = (id: unknown) => (typeof id === 'number' ? cardTitle(card(id)) : '');
  const group = (g: unknown) => GROUP_INFO[g as Group]?.title ?? '';
  switch (entry.type) {
    case 'turn':
      return `${who(entry.seat)} starts a turn and draws ${entry.drew}.`;
    case 'bank': {
      const spec = typeof entry.card === 'number' ? card(entry.card) : null;
      return spec && spec.kind.kind !== 'cash'
        ? `${who(entry.seat)} banked ${spec.title} as $${spec.value}.`
        : `${who(entry.seat)} banked $${spec?.value ?? 0}.`;
    }
    case 'place':
      return `${who(entry.seat)} laid ${title(entry.card)} in ${group(entry.group)}.`;
    case 'move':
      return `${who(entry.seat)} moved ${title(entry.card)} to ${group(entry.group)}.`;
    case 'payday':
      return `${who(entry.seat)} played Payday and drew 2.`;
    case 'rent':
      return entry.everyone
        ? `${who(entry.seat)} played Rent Day: everyone owes $${entry.amount} for ${group(entry.group)}.`
        : `${who(entry.seat)} served a Rent Notice on ${who(entry.target)}: $${entry.amount}, double the rent for ${group(entry.group)}.`;
    case 'repo':
      return `${who(entry.seat)} sent the Repo Man to ${who(entry.target)}'s bank.`;
    case 'seized':
      return `${who(entry.to)} took $${typeof entry.card === 'number' ? card(entry.card).value : 0} from ${who(entry.from)}'s bank.`;
    case 'fundraiser':
      return `${who(entry.seat)} played Fundraiser: every rival owes $1 and $1 more for each full district.`;
    case 'backroom':
      return `${who(entry.seat)} played Backroom Deal for ${who(entry.target)}'s ${title(entry.card)}.`;
    case 'trade':
      return `${who(entry.seat)} played Trade Up: ${title(entry.give)} for ${who(entry.target)}'s ${title(entry.take)}.`;
    case 'takeover':
      return `${who(entry.seat)} played Hostile Takeover on ${who(entry.target)}'s ${group(entry.group)}.`;
    case 'build':
      return `${who(entry.seat)} built a Renovation in ${group(entry.group)}.`;
    case 'owes':
      return `${who(entry.from)} owes ${who(entry.to)} $${entry.amount} for ${entry.what ?? 'a charge'}.`;
    case 'paid': {
      const cards = Array.isArray(entry.cards) ? (entry.cards as number[]) : [];
      const deeds = cards.filter((id) => isProperty(card(id))).map((id) => card(id).title);
      const cash = cards.filter((id) => !isProperty(card(id))).reduce((sum, id) => sum + card(id).value, 0);
      const parts = [cash ? `$${cash} from the bank` : '', ...deeds].filter(Boolean);
      const how = deeds.length ? `: ${parts.join(', ')}` : '';
      return `${who(entry.from)} paid ${who(entry.to)} $${entry.amount}${entry.everything ? ', all they had to' : ''}${how}.`;
    }
    case 'broke':
      return `${who(entry.seat)} had nothing to pay with.`;
    case 'discarded':
      return `${who(entry.seat)} discarded ${entry.count} to get down to seven.`;
    case 'lawyer':
      return `${who(entry.seat)} answered with Lawyer Up.`;
    case 'blocked':
      return `Cancelled by Lawyer Up: ${describeEffect(entry.effect as Effect, seats)}`;
    case 'stolen':
      return `${who(entry.to)} took ${title(entry.card)} from ${who(entry.from)}, who drew a card as their cut.`;
    case 'swapped':
      return `${who(entry.to)} got ${title(entry.take)} and ${who(entry.from)} got ${title(entry.give)}.`;
    case 'taken_over':
      return `${who(entry.to)} took over ${group(entry.group)} from ${who(entry.from)}.`;
    case 'over':
      return `${who(entry.winner)} owns three full districts and wins.`;
    default:
      return '';
  }
}
