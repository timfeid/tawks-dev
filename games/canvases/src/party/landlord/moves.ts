import {
  GROUPS,
  GROUP_INFO,
  card,
  groupsOf,
  isProperty,
  type Group,
  type LandlordAction,
  type LandlordPlayer,
  type LandlordSet,
  type LandlordView,
} from './rules';

export const SETS_TO_WIN = 3;
export const HAND_LIMIT = 7;
export const PLAYS_PER_TURN = 3;
export const RENOVATION_RENT = 2;
export const FUNDRAISER_BASE = 1;

export function rentAt(group: Group, deeds: number, renovated = false): number {
  const rents = GROUP_INFO[group].rents;
  const base = rents[Math.min(Math.max(deeds, 1), rents.length) - 1];
  return base + (renovated ? RENOVATION_RENT : 0);
}

/** Deeds a rival can reach: the ones outside a full district. */
export const looseDeeds = (player: LandlordPlayer) =>
  player.sets.filter((s) => !s.complete).flatMap((s) => s.cards);

/** Everything a player could be made to hand over for a debt, in dollars. Full districts are safe. */
export function worth(player: LandlordPlayer): number {
  return player.bank_total + looseDeeds(player).reduce((sum, id) => sum + card(id).value, 0);
}

/** The largest card in a bank, which is what the Repo Man takes. */
export const topOfBank = (player: LandlordPlayer) =>
  player.bank.reduce((best, id) => Math.max(best, card(id).value), 0);

/** The set a new deed in `group` joins: the first one with room. */
function openSet(player: LandlordPlayer, group: Group): LandlordSet | undefined {
  return player.sets.find((s) => s.group === group && !s.complete);
}

/** Your districts, one entry each: the set there that earns the most. */
function dearest(player: LandlordPlayer): LandlordSet[] {
  const best = new Map<Group, LandlordSet>();
  for (const set of player.sets) {
    const held = best.get(set.group);
    if (!held || set.rent > held.rent) best.set(set.group, set);
  }
  return [...best.values()].sort((a, b) => b.rent - a.rent);
}

export const fullDistricts = (player: LandlordPlayer) =>
  new Set(player.sets.filter((s) => s.complete).map((s) => s.group)).size;

/** What a Fundraiser asks of one rival: a dollar, and a dollar more per full district. */
export const fundraiserDue = (player: LandlordPlayer) => FUNDRAISER_BASE + fullDistricts(player);

const ordinal = (n: number) => ['first', 'second', 'third'][n - 1] ?? `${n}th`;

/** What laying a deed in `group` does to that district, in a sentence. */
export function layResult(player: LandlordPlayer, group: Group): string {
  const info = GROUP_INFO[group];
  const set = openSet(player, group);
  const count = (set?.cards.length ?? 0) + 1;
  const rent = rentAt(group, count, set?.renovated);
  if (count < info.size) return `${info.title} becomes ${count} of ${info.size}. Rent there: $${rent}.`;
  const already = player.sets.some((s) => s.group === group && s.complete);
  const full = fullDistricts(player) + (already ? 0 : 1);
  if (full >= SETS_TO_WIN) return `Completes ${info.title}, your third full district. You win.`;
  return `Completes ${info.title}, your ${ordinal(full)} full district of ${SETS_TO_WIN}. Rent there: $${rent}.`;
}

/** What the next step asks the player to point at. */
export type Pick = 'rival' | 'rival_deed' | 'rival_set';

export type Choice = {
  id: string;
  label: string;
  result: string;
  tone: 'play' | 'bank';
  plays: number;
  /** Why this cannot be done right now. */
  blocked?: string;
  /** Sent as is when nothing more needs picking. */
  action?: LandlordAction;
  pick?: Pick;
  group?: Group;
  amount?: number;
};

type Table = { me: LandlordPlayer; rivals: LandlordPlayer[]; hand: number[]; plays: number };

function tableOf(view: LandlordView): Table | null {
  if (view.me === null) return null;
  const me = view.players[view.me];
  if (!me) return null;
  return {
    me,
    rivals: view.players.filter((p) => p.seat !== view.me),
    hand: view.hand ?? [],
    plays: view.phase.kind === 'turn' && view.phase.seat === view.me ? view.phase.plays_left : 0,
  };
}

function bankChoice(t: Table, id: number): Choice {
  const spec = card(id);
  const after = t.me.bank_total + spec.value;
  return {
    id: 'bank',
    label: spec.kind.kind === 'cash' ? `Bank $${spec.value}` : `Bank it as $${spec.value}`,
    result:
      spec.kind.kind === 'cash'
        ? `Your bank becomes $${after}.`
        : `Gives up its action. Your bank becomes $${after}.`,
    tone: 'bank',
    plays: 1,
    action: { type: 'bank', card: id },
  };
}

function rentChoices(t: Table, id: number, notice: boolean): Choice[] {
  const mine = dearest(t.me);
  if (!mine.length) {
    return [
      {
        id: 'rent',
        label: notice ? 'Serve a notice' : 'Charge rent',
        result: notice
          ? 'One rival pays double the rent on one of your districts.'
          : 'Every rival pays the rent on one of your districts.',
        tone: 'play',
        plays: 1,
        blocked: 'You need a deed on the table first. Rent is charged on a district you hold.',
      },
    ];
  }
  return mine.map((set) => {
    const title = GROUP_INFO[set.group].title;
    const amount = set.rent * (notice ? 2 : 1);
    const base = {
      id: `rent:${set.group}`,
      tone: 'play' as const,
      plays: 1,
      group: set.group,
      amount,
    };
    return notice
      ? {
          ...base,
          label: `Serve it for ${title}: $${amount}`,
          result: `One rival pays you $${amount}, double the $${set.rent} rent.`,
          pick: 'rival' as const,
        }
      : {
          ...base,
          label: `Charge $${amount} for ${title}`,
          result: `Every rival pays you $${amount}.`,
          action: { type: 'rent' as const, card: id, group: set.group },
        };
  });
}

function buildChoices(t: Table, id: number): Choice[] {
  // The server builds on the fullest set in the district that has none yet.
  const ready = dearest({ ...t.me, sets: t.me.sets.filter((s) => !s.renovated) });
  if (!ready.length) {
    return [
      {
        id: 'build',
        label: 'Build a Renovation',
        result: `Adds $${RENOVATION_RENT} to the rent of one of your districts.`,
        tone: 'play',
        plays: 1,
        blocked: t.me.sets.length
          ? 'Every district you hold already has a Renovation.'
          : 'You need a deed on the table first. It is built on a district you hold.',
      },
    ];
  }
  return ready.map((set) => ({
    id: `build:${set.group}`,
    label: `Build in ${GROUP_INFO[set.group].title}`,
    result: `Rent there rises from $${set.rent} to $${set.rent + RENOVATION_RENT}, and stays up as the district grows.`,
    tone: 'play' as const,
    plays: 1,
    action: { type: 'build' as const, card: id, group: set.group },
  }));
}

/** Everything the card can do from your hand, each with what it leads to. */
export function choicesFor(view: LandlordView, id: number): Choice[] {
  const t = tableOf(view);
  if (!t) return [];
  const spec = card(id);
  const kind = spec.kind;
  let choices: Choice[];
  if (isProperty(spec)) {
    const options = groupsOf(spec);
    // A deed for any district lists the ones you are already building first.
    const held = (g: Group) => (openSet(t.me, g) ? 0 : 1);
    const ordered = options.length > 2 ? [...options].sort((a, b) => held(a) - held(b)) : options;
    choices = ordered.map((group) => ({
      id: `place:${group}`,
      label: `Lay in ${GROUP_INFO[group].title}`,
      result: layResult(t.me, group),
      tone: 'play' as const,
      plays: 1,
      group,
      action: { type: 'place' as const, card: id, group },
    }));
  } else {
    switch (kind.kind) {
      case 'cash':
        choices = [];
        break;
      case 'payday':
        choices = [
          {
            id: 'play',
            label: 'Draw 2 cards',
            result: 'Two more cards from the deck, right now.',
            tone: 'play',
            plays: 1,
            action: { type: 'payday', card: id },
          },
        ];
        break;
      case 'fundraiser': {
        const due = t.rivals.reduce((sum, p) => sum + fundraiserDue(p), 0);
        choices = [
          {
            id: 'play',
            label: 'Collect from every rival',
            result: `Each rival pays $1, plus $1 for every full district they own. Right now that is up to $${due} in all.`,
            tone: 'play',
            plays: 1,
            action: { type: 'fundraiser', card: id },
          },
        ];
        break;
      }
      case 'repo_man': {
        const best = Math.max(0, ...t.rivals.map(topOfBank));
        choices = [
          {
            id: 'play',
            label: 'Take the largest card in a rival bank',
            result: best ? `The best on the table right now is a $${best} card.` : 'It goes straight to your bank.',
            tone: 'play',
            plays: 1,
            pick: 'rival',
            blocked: best ? undefined : 'No rival has anything in the bank.',
          },
        ];
        break;
      }
      case 'rent_day':
        choices = rentChoices(t, id, false);
        break;
      case 'rent_notice':
        choices = rentChoices(t, id, true);
        break;
      case 'backroom_deal':
        choices = [
          {
            id: 'play',
            label: 'Take a rival deed',
            result: 'You take one deed from a district a rival has not finished. They draw a card as their cut.',
            tone: 'play',
            plays: 1,
            pick: 'rival_deed',
            blocked: t.rivals.some((p) => looseDeeds(p).length)
              ? undefined
              : 'No rival has a deed outside a full district.',
          },
        ];
        break;
      case 'trade_up':
        choices = [
          {
            id: 'play',
            label: 'Swap deeds with a rival',
            result: 'You take one of their loose deeds and give one of yours back.',
            tone: 'play',
            plays: 1,
            pick: 'rival_deed',
            blocked: !t.me.sets.length
              ? 'You need a deed of your own on the table to give.'
              : t.rivals.some((p) => looseDeeds(p).length)
                ? undefined
                : 'No rival has a deed outside a full district.',
          },
        ];
        break;
      case 'takeover':
        choices = [
          {
            id: 'play',
            label: 'Take a full district',
            result: 'You take a rival full district whole. Its Renovation is left behind.',
            tone: 'play',
            plays: 1,
            pick: 'rival_set',
            blocked: t.rivals.some((p) => p.sets.some((s) => s.complete))
              ? undefined
              : 'No rival has a full district yet.',
          },
        ];
        break;
      case 'renovation':
        choices = buildChoices(t, id);
        break;
      case 'lawyer_up':
        choices = [
          {
            id: 'play',
            label: 'Cancel an action',
            result: 'Cancels a rent, charge, steal or takeover aimed at you.',
            tone: 'play',
            plays: 0,
            blocked: 'Kept for when a rival acts against you. You are asked then.',
          },
        ];
        break;
      default:
        choices = [];
    }
    choices.push(bankChoice(t, id));
  }
  return choices.map((choice) =>
    !choice.blocked && choice.plays > t.plays
      ? { ...choice, blocked: 'You have used every play this turn.' }
      : choice,
  );
}

/** Whether the card has something to do right now besides going in the bank. */
export const hasPlay = (view: LandlordView, id: number) =>
  choicesFor(view, id).some((c) => c.tone === 'play' && !c.blocked);

/** Where a deed already on your table could move, free of charge. */
export function moveChoices(view: LandlordView, id: number): { group: Group; result: string }[] {
  const t = tableOf(view);
  if (!t || card(id).kind.kind !== 'wild') return [];
  const from = t.me.sets.find((s) => s.cards.includes(id));
  if (!from) return [];
  const all = groupsOf(card(id)).filter((g) => g !== from.group);
  const useful = all.length > 2 ? all.filter((g) => openSet(t.me, g)) : all;
  return useful.map((group) => ({ group, result: layResult(t.me, group) }));
}

/** What a rival would hand over for a charge, in a sentence. */
export function chargeOutlook(rival: LandlordPlayer, amount: number): string {
  const total = worth(rival);
  if (total === 0) return 'Has nothing they can be made to pay with.';
  if (total <= amount) return `Only has $${total} outside full districts, so you take all of that.`;
  if (rival.bank_total >= amount) return `Has $${rival.bank_total} banked.`;
  return `Has $${rival.bank_total} banked, so loose deeds will have to cover the rest.`;
}

/** The least a debtor can hand over: bank first, then the cheapest loose deeds. */
export function cheapestPayment(player: LandlordPlayer, amount: number): number[] {
  const bank = [...player.bank].sort((a, b) => card(a).value - card(b).value);
  const bankTotal = bank.reduce((sum, id) => sum + card(id).value, 0);
  if (bankTotal >= amount) {
    // The subset of bank cards that covers the debt with the least left over.
    let best: number[] | null = null;
    let bestTotal = Infinity;
    const visit = (i: number, chosen: number[], total: number) => {
      if (total >= amount) {
        if (total < bestTotal || (total === bestTotal && best && chosen.length < best.length)) {
          best = [...chosen];
          bestTotal = total;
        }
        return;
      }
      if (i >= bank.length || total >= bestTotal) return;
      chosen.push(bank[i]);
      visit(i + 1, chosen, total + card(bank[i]).value);
      chosen.pop();
      visit(i + 1, chosen, total);
    };
    visit(0, [], 0);
    return best ?? bank;
  }
  const chosen = [...bank];
  let total = bankTotal;
  const deeds = looseDeeds(player)
    .filter((id) => card(id).value > 0)
    .sort((a, b) => card(a).value - card(b).value);
  for (const deed of deeds) {
    if (total >= amount) break;
    chosen.push(deed);
    total += card(deed).value;
  }
  return chosen;
}

/** Every district, with how far along a player is in each they have started. */
export function progress(player: LandlordPlayer): { group: Group; set: LandlordSet }[] {
  const order = new Map(GROUPS.map((g, i) => [g, i]));
  return player.sets
    .map((set) => ({ group: set.group, set }))
    .sort(
      (a, b) =>
        Number(b.set.complete) - Number(a.set.complete) ||
        (order.get(a.group) ?? 0) - (order.get(b.group) ?? 0),
    );
}
