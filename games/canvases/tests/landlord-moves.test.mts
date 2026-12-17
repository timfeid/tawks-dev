// node --experimental-strip-types --no-warnings --import ../../../apps/tawks/tests/support/resolve-ts.mjs --test tests/landlord-moves.test.mts
import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { cheapestPayment, choicesFor, layResult, moveChoices, rentAt, topOfBank, worth } from '../src/party/landlord/moves.ts';
import { CATALOG, GROUP_INFO, cardText, type Group, type LandlordPlayer, type LandlordSet, type LandlordView } from '../src/party/landlord/rules.ts';

const taken = new Set<number>();
beforeEach(() => taken.clear());
function id(what: string, value?: number): number {
  const found = CATALOG.find(
    (c) => !taken.has(c.id) && (c.title === what || c.kind.kind === what) && (value === undefined || c.value === value),
  );
  assert.ok(found, `a ${what} is left in the catalog`);
  taken.add(found.id);
  return found.id;
}

function set(group: Group, cards: number[], renovated = false): LandlordSet {
  const info = GROUP_INFO[group];
  return { group, cards, renovated, complete: cards.length >= info.size, rent: rentAt(group, cards.length, renovated) };
}
function player(seat: number, bank: number[], sets: LandlordSet[]): LandlordPlayer {
  return {
    seat,
    hand_size: 5,
    bank,
    bank_total: bank.reduce((sum, c) => sum + CATALOG[c].value, 0),
    sets,
    complete: sets.filter((s) => s.complete).length,
  };
}
function view(me: LandlordPlayer, rival: LandlordPlayer, hand: number[], plays = 3): LandlordView {
  return {
    players: [me, rival],
    hand,
    phase: { kind: 'turn', seat: 0, plays_left: plays },
    seconds_left: 60,
    deck: 50,
    discard_top: null,
    round: 2,
    queued: 0,
    log: [],
    seats: [],
    me: 0,
  };
}
const choice = (v: LandlordView, card: number, key: string) => {
  const found = choicesFor(v, card).find((c) => c.id === key);
  assert.ok(found, `${key} is offered`);
  return found;
};

test('the catalog and the district table agree, and every card explains itself', () => {
  for (const [group, info] of Object.entries(GROUP_INFO)) {
    const deeds = CATALOG.filter((c) => c.kind.kind === 'property' && c.kind.group === group).length;
    assert.equal(deeds, info.size, `${group} has a deed for every place in it`);
    assert.equal(info.rents.length, info.size);
  }
  for (const spec of CATALOG) assert.ok(cardText(spec).length > 10, `${spec.title} has rules text`);
});

test('a deed says what laying it leads to, up to the win', () => {
  const pier = id('Pier Nine');
  const wharf = id('Salt Wharf');
  const empty = player(0, [], []);
  assert.match(layResult(empty, 'docks'), /becomes 1 of 2\. Rent there: \$1/);
  const one = player(0, [], [set('docks', [pier], true)]);
  assert.match(layResult(one, 'docks'), /Completes The Docks, your first full district of 3\. Rent there: \$5/);
  const two = player(0, [], [
    set('hilltop', [id('Hilltop Manor'), id('Crown Heights')]),
    set('cannery', [id('Cannery Row'), id('Net Loft'), id('Tide Street')]),
    set('docks', [pier]),
  ]);
  assert.match(layResult(two, 'docks'), /third full district\. You win/);
  const v = view(one, player(1, [], []), [wharf]);
  assert.deepEqual(choice(v, wharf, 'place:docks').action, { type: 'place', card: wharf, group: 'docks' });
  assert.equal(choicesFor(v, wharf).some((c) => c.tone === 'bank'), false, 'a deed cannot be banked');
});

test('Rent Day charges everyone on any district held and a Rent Notice doubles it for one rival', () => {
  const day = id('rent_day');
  const notice = id('rent_notice');
  const docks = set('docks', [id('Pier Nine'), id('Salt Wharf')], true);
  const loft = set('cannery', [id('Net Loft')]);
  const me = player(0, [], [loft, docks]);
  const rival = player(1, [], []);
  const none = choicesFor(view(player(0, [], []), rival, [day]), day).find((c) => c.tone === 'play');
  assert.match(none?.blocked ?? '', /need a deed on the table/);
  const v = view(me, rival, [day, notice]);
  assert.deepEqual(choicesFor(v, day).filter((c) => c.tone === 'play').map((c) => c.id), ['rent:docks', 'rent:cannery'], 'dearest first');
  assert.equal(choice(v, day, 'rent:docks').amount, 5);
  assert.deepEqual(choice(v, day, 'rent:docks').action, { type: 'rent', card: day, group: 'docks' });
  const served = choice(v, notice, 'rent:docks');
  assert.equal(served.amount, 10);
  assert.equal(served.pick, 'rival');
  assert.match(choice(view(me, rival, [day], 0), day, 'rent:docks').blocked ?? '', /used every play/);
});

test('actions that need something on the table say what is missing', () => {
  const takeover = id('takeover');
  const deal = id('backroom_deal');
  const trade = id('trade_up');
  const reno = id('renovation');
  const repo = id('repo_man');
  const lawyer = id('lawyer_up');
  const bare = view(player(0, [], []), player(1, [], []), [takeover, deal, trade, reno, repo, lawyer]);
  assert.match(choice(bare, takeover, 'play').blocked ?? '', /No rival has a full district/);
  assert.match(choice(bare, deal, 'play').blocked ?? '', /outside a full district/);
  assert.match(choice(bare, trade, 'play').blocked ?? '', /deed of your own/);
  assert.match(choice(bare, reno, 'build').blocked ?? '', /need a deed on the table/);
  assert.match(choice(bare, repo, 'play').blocked ?? '', /anything in the bank/);
  assert.match(choice(bare, lawyer, 'play').blocked ?? '', /asked then/);
  assert.equal(choice(bare, lawyer, 'bank').blocked, undefined);

  const rails = set('rails', [id('North Line')]);
  const hilltop = set('hilltop', [id('Hilltop Manor'), id('Crown Heights')], true);
  const five = id('cash', 5);
  const built = view(player(0, [], [hilltop, rails]), player(1, [id('cash', 2), five], [set('cannery', [id('Net Loft')])]), [deal, reno, repo]);
  assert.equal(choice(built, deal, 'play').pick, 'rival_deed');
  assert.deepEqual(choicesFor(built, reno).filter((c) => c.tone === 'play').map((c) => c.id), ['build:rails'], 'any district without one, full or not');
  assert.match(choice(built, reno, 'build:rails').result, /from \$1 to \$3/);
  assert.equal(choice(built, repo, 'play').pick, 'rival');
  assert.equal(topOfBank(built.players[1]), 5);
  const all = view(player(0, [], [hilltop]), player(1, [], []), [reno]);
  assert.match(choice(all, reno, 'build').blocked ?? '', /already has a Renovation/);
});

test('a two-district deed can move to its other district for free', () => {
  const wild = id('Deed: Foundry District or Rail Lines');
  const me = player(0, [], [set('rails', [wild])]);
  const v = view(me, player(1, [], []), []);
  assert.deepEqual(moveChoices(v, wild).map((m) => m.group), ['foundry']);
  assert.deepEqual(moveChoices(v, id('Pier Nine')), []);
});

test('the suggested payment overpays least and never touches a full district', () => {
  const [five, three, oneA, oneB] = [id('cash', 5), id('cash', 3), id('cash', 1), id('cash', 1)];
  const rich = player(1, [five, three, oneA, oneB], []);
  assert.deepEqual(cheapestPayment(rich, 4).sort(), [three, oneA].sort());
  assert.deepEqual(cheapestPayment(rich, 6).sort(), [five, oneA].sort());
  const tide = id('Tide Street');
  const poor = player(1, [oneA], [set('hilltop', [id('Hilltop Manor'), id('Crown Heights')]), set('cannery', [tide])]);
  assert.deepEqual(cheapestPayment(poor, 2), [oneA, tide]);
  assert.deepEqual(cheapestPayment(poor, 9), [oneA, tide], 'the full district stays out of it');
  assert.equal(worth(poor), 2);
  assert.equal(rentAt('hilltop', 2, true), 11);
});

test('a fundraiser asks more of a rival with full districts, and a backroom deal pays the rival a card', () => {
  const fund = id('fundraiser');
  const deal = id('backroom_deal');
  const hilltop = set('hilltop', [id('Hilltop Manor'), id('Crown Heights')]);
  const fresh = view(player(0, [], []), player(1, [], [set('cannery', [id('Net Loft')])]), [fund, deal]);
  assert.match(choice(fresh, fund, 'play').result, /up to \$1 in all/);
  const ahead = view(player(0, [], []), player(1, [], [hilltop]), [fund]);
  assert.match(choice(ahead, fund, 'play').result, /up to \$2 in all/);
  assert.match(choice(fresh, deal, 'play').result, /draw a card as their cut/);
});
