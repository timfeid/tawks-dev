<script lang="ts">
  import { BookOpen, Coins, Crown, Eye, History, Layers, Scale, TriangleAlert, Undo2, X } from '@lucide/svelte';
  import type { CharacterDef, ClientMsg, RoomView } from '../protocol';
  import Countdown from '../table/countdown.svelte';
  import { fitVisible } from '../table/fit';
  import SeatPortrait from '../table/seat-portrait.svelte';
  import CardFace from './card-face.svelte';
  import District from './district.svelte';
  import EndScreen from './end-screen.svelte';
  import {
    HAND_LIMIT,
    PLAYS_PER_TURN,
    SETS_TO_WIN,
    chargeOutlook,
    choicesFor,
    fullDistricts,
    hasPlay,
    layResult,
    looseDeeds,
    moveChoices,
    progress,
    topOfBank,
    type Choice,
    type Pick,
  } from './moves';
  import PaySheet from './pay-sheet.svelte';
  import {
    GROUP_INFO,
    card,
    cardText,
    cardTitle,
    describe,
    describeEffect,
    kindLabel,
    seatsIn,
    type Group,
    type LandlordAction,
    type LandlordPlayer,
    type LandlordView,
  } from './rules';
  import RulesSheet from './rules-sheet.svelte';

  let {
    view,
    room,
    roster,
    errorMessage = null,
    oncue,
    send,
  }: {
    view: LandlordView | null;
    room: RoomView | null;
    roster: Map<string, CharacterDef>;
    /** The sentence the server refused the last move with, while it is fresh. */
    errorMessage?: string | null;
    /** A moment worth a sound: your turn, something aimed at you, the result. */
    oncue?: (cue: 'turn' | 'alert' | 'win' | 'lose') => void;
    send: (msg: ClientMsg) => void;
  } = $props();

  const act = (action: LandlordAction) => send({ type: 'table', action });

  // The result stays on screen after the room has gone back to its lobby.
  let ended = $state.raw<LandlordView | null>(null);
  let endHidden = $state(false);
  $effect(() => {
    if (view?.phase.kind === 'over') ended = view;
    else if (view) {
      ended = null;
      endHidden = false;
    }
  });
  const v = $derived(view ?? ended);
  const live = $derived(!!view && !!room && room.phase.name !== 'lobby');
  const shown = $derived(!!v && !!room && (live || !!ended));

  const mySeat = $derived(v?.me ?? null);
  const me = $derived(mySeat !== null && v ? (v.players[mySeat] ?? null) : null);
  const rivals = $derived((v?.players ?? []).filter((p) => p.seat !== mySeat));
  const phase = $derived(v?.phase ?? null);
  const over = $derived(phase?.kind === 'over');
  const myTurn = $derived(phase?.kind === 'turn' && phase.seat === mySeat);
  const plays = $derived(phase?.kind === 'turn' ? phase.plays_left : 0);
  const hand = $derived(v?.hand ?? []);
  const lawyer = $derived(hand.find((id) => card(id).kind.kind === 'lawyer_up'));
  const discarding = $derived(phase?.kind === 'discard' && phase.seat === mySeat);
  /** The seat everyone is waiting on. */
  const actor = $derived(
    !phase || phase.kind === 'over'
      ? null
      : phase.kind === 'turn' || phase.kind === 'discard'
        ? phase.seat
        : phase.kind === 'respond'
          ? phase.target
          : phase.from,
  );

  let heard = '';
  $effect(() => {
    if (!live || !phase || mySeat === null) return;
    const moment =
      phase.kind === 'turn'
        ? `turn:${phase.seat}:${v?.round}`
        : phase.kind === 'respond'
          ? `respond:${phase.target}:${phase.cancelled}`
          : phase.kind === 'pay'
            ? `pay:${phase.from}:${phase.amount}`
            : phase.kind;
    if (moment === heard) return;
    // Arriving in the middle of something is not news.
    const arriving = heard === '';
    heard = moment;
    if (arriving) return;
    if (phase.kind === 'over') oncue?.(phase.winner === mySeat ? 'win' : 'lose');
    else if (actor !== mySeat) return;
    else oncue?.(phase.kind === 'turn' ? 'turn' : 'alert');
  });

  const nameOf = (seat: number | null | undefined) =>
    seat === null || seat === undefined ? 'Someone' : (v?.seats[seat]?.name ?? 'Someone');
  const lookOf = (seat: number) => roster.get(v?.seats[seat]?.character ?? '');

  let width = $state(0);
  let height = $state(0);
  const unit = $derived(Math.max(12, Math.min(17, width / 80, height / 50)));
  const roomy = $derived(width >= 900 && height >= 640);
  const sideLog = $derived(width >= 1180 && height >= 560);
  const narrow = $derived(width < 600);
  /** Where there is no room for both, picking a target shows only the tables it can be on. */
  const cramped = $derived(narrow || height < 620);
  const tight = $derived(width < 900);

  type Flow =
    | { step: 'sheet'; id: number }
    | { step: 'pick'; id: number; choice: Choice; pick: Pick }
    | { step: 'give'; id: number; target: number; take: number }
    | { step: 'confirm'; id: number; action: LandlordAction; lines: string[] }
    | { step: 'move'; deed: number };
  let flow = $state<Flow | null>(null);
  let discards = $state<number[]>([]);
  let endArmed = $state(false);
  let showRules = $state(false);
  let showLog = $state(false);

  $effect(() => {
    // Someone else's clock ran out, or the card left the hand some other way.
    if (!flow) return;
    if (flow.step === 'move') {
      if (!myTurn) flow = null;
    } else if (!hand.includes(flow.id) || (flow.step !== 'sheet' && !myTurn)) {
      flow = null;
    }
  });
  $effect(() => {
    if (!discarding) discards = [];
  });
  $effect(() => {
    if (!myTurn || flow) endArmed = false;
  });

  const selected = $derived(flow && flow.step !== 'move' ? flow.id : null);
  const choices = $derived(v && flow?.step === 'sheet' ? choicesFor(v, flow.id) : []);
  const picking = $derived(flow?.step === 'pick' ? flow.pick : null);
  const moves = $derived(v && flow?.step === 'move' ? moveChoices(v, flow.deed) : []);
  const movable = $derived(
    v && me && myTurn && !flow ? me.sets.flatMap((s) => s.cards).filter((id) => moveChoices(v, id).length) : [],
  );
  const playable = $derived(new Set(v && myTurn ? hand.filter((id) => hasPlay(v, id)) : []));

  function select(id: number) {
    if (discarding) {
      discards = discards.includes(id) ? discards.filter((c) => c !== id) : [...discards, id];
      return;
    }
    flow = flow?.step === 'sheet' && flow.id === id ? null : { step: 'sheet', id };
  }

  function back() {
    if (!flow) return;
    if (flow.step === 'sheet' || flow.step === 'move') flow = null;
    else flow = { step: 'sheet', id: flow.id };
  }

  function choose(choice: Choice) {
    if (!v || !flow || flow.step !== 'sheet' || choice.blocked) return;
    if (choice.action) {
      act(choice.action);
      flow = null;
      return;
    }
    if (!choice.pick) return;
    const id = flow.id;
    // With one rival there is nobody to choose between.
    if (choice.pick === 'rival' && rivals.length === 1) {
      flow = { step: 'pick', id, choice, pick: 'rival' };
      pickRival(rivals[0].seat);
      return;
    }
    flow = { step: 'pick', id, choice, pick: choice.pick };
  }

  const answerNote = 'They can cancel it if they hold Lawyer Up.';

  function pickRival(seat: number) {
    if (!v || flow?.step !== 'pick' || flow.pick !== 'rival') return;
    const { id, choice } = flow;
    const spec = card(id);
    const rival = v.players[seat];
    if (spec.kind.kind === 'repo_man') {
      if (!rival.bank.length) return;
      flow = {
        step: 'confirm',
        id,
        action: { type: 'repo', card: id, target: seat },
        lines: [
          `You take the $${topOfBank(rival)} card from ${nameOf(seat)}'s bank.`,
          `It goes to your bank, which becomes $${(me?.bank_total ?? 0) + topOfBank(rival)}.`,
          answerNote,
        ],
      };
      return;
    }
    const amount = choice.amount ?? 0;
    flow = {
      step: 'confirm',
      id,
      action: { type: 'rent', card: id, group: choice.group as Group, target: seat },
      lines: [
        `${nameOf(seat)} pays you $${amount}, double the rent on ${GROUP_INFO[choice.group as Group].title}.`,
        chargeOutlook(rival, amount),
        answerNote,
      ],
    };
  }

  function pickDeed(seat: number, take: number) {
    if (!v || !me || flow?.step !== 'pick' || flow.pick !== 'rival_deed') return;
    const id = flow.id;
    if (card(id).kind.kind === 'trade_up') {
      flow = { step: 'give', id, target: seat, take };
      return;
    }
    const group = v.players[seat].sets.find((s) => s.cards.includes(take))?.group;
    flow = {
      step: 'confirm',
      id,
      action: { type: 'backroom', card: id, target: seat, take },
      lines: [
        `You take ${card(take).title} from ${nameOf(seat)}, who draws a card as their cut.`,
        group ? layResult(me, group) : '',
        answerNote,
      ],
    };
  }

  function pickGive(give: number) {
    if (!v || !me || flow?.step !== 'give') return;
    const { id, target, take } = flow;
    const lost = me.sets.find((s) => s.cards.includes(give));
    flow = {
      step: 'confirm',
      id,
      action: { type: 'trade', card: id, target, take, give },
      lines: [
        `You take ${card(take).title} from ${nameOf(target)} and give them your ${card(give).title}.`,
        lost?.complete ? `That breaks up your full ${GROUP_INFO[lost.group].title}.` : '',
        answerNote,
      ],
    };
  }

  function pickSet(seat: number, group: Group) {
    if (!v || !me || flow?.step !== 'pick' || flow.pick !== 'rival_set') return;
    const id = flow.id;
    const after = fullDistricts(me) + (me.sets.some((s) => s.group === group && s.complete) ? 0 : 1);
    flow = {
      step: 'confirm',
      id,
      action: { type: 'takeover', card: id, target: seat, group },
      lines: [
        `You take ${nameOf(seat)}'s full ${GROUP_INFO[group].title}.${
          v.players[seat].sets.some((s) => s.group === group && s.complete && s.renovated)
            ? ' Its Renovation is left behind.'
            : ''
        }`,
        after >= SETS_TO_WIN
          ? 'That is your third full district. You win.'
          : `You will have ${after} of ${SETS_TO_WIN} full districts.`,
        answerNote,
      ],
    };
  }

  function confirm() {
    if (flow?.step !== 'confirm') return;
    act(flow.action);
    flow = null;
  }

  function endTurn() {
    if (!myTurn) return;
    const wasted = plays > 0 && playable.size > 0;
    if (wasted && !endArmed) {
      endArmed = true;
      return;
    }
    endArmed = false;
    flow = null;
    act({ type: 'end_turn' });
  }

  /** On the first round the first seat gets one play and the second two. */
  const openingPlays = $derived(Math.min(PLAYS_PER_TURN, (mySeat ?? 0) + 1));

  const pickPrompt = $derived.by(() => {
    if (!flow) return '';
    if (flow.step === 'give') return `Now pick one of your own deeds to give ${nameOf(flow.target)} in return.`;
    if (flow.step !== 'pick') return '';
    const title = cardTitle(card(flow.id));
    if (flow.pick === 'rival')
      return card(flow.id).kind.kind === 'repo_man'
        ? `${title}: pick whose bank to take the largest card from.`
        : `${title}: pick who pays you $${flow.choice.amount ?? 0}.`;
    if (flow.pick === 'rival_deed') return `${title}: pick a rival deed to take. Full districts are safe.`;
    return `${title}: pick a rival full district to take.`;
  });

  const status = $derived.by(() => {
    if (!v || !phase) return '';
    switch (phase.kind) {
      case 'turn':
        if (phase.seat !== mySeat) return `${nameOf(phase.seat)} is playing.`;
        if (phase.plays_left === 0) return 'No plays left. End your turn.';
        if (v.round === 1 && phase.plays_left < PLAYS_PER_TURN && openingPlays === phase.plays_left)
          return `Opening round: you get ${openingPlays} ${openingPlays === 1 ? 'play' : 'plays'} this turn. Pick a card.`;
        return hand.length ? 'Pick a card to see what it can do.' : 'Your hand is empty. End your turn to draw 5 next time.';
      case 'respond':
        return phase.target === mySeat
          ? phase.cancelled
            ? 'Your action was answered with Lawyer Up.'
            : 'An action is aimed at you.'
          : `${nameOf(phase.target)} is deciding whether to answer: ${describeEffect(phase.effect, v.seats)}`;
      case 'pay':
        return phase.from === mySeat
          ? `You owe ${nameOf(phase.to)} $${phase.amount}.`
          : `${nameOf(phase.from)} is paying ${phase.to === mySeat ? 'you' : nameOf(phase.to)} $${phase.amount}.`;
      case 'discard':
        return phase.seat === mySeat
          ? `Too many cards. Pick ${phase.over} in your hand to discard.`
          : `${nameOf(phase.seat)} is discarding down to ${HAND_LIMIT}.`;
      case 'over':
        return `${nameOf(phase.winner)} owns three full districts and wins.`;
    }
  });

  /** What an action on its way to you does, said to you. */
  const aimedAtMe = $derived.by(() => {
    if (!v || phase?.kind !== 'respond' || phase.target !== mySeat) return '';
    const effect = phase.effect;
    if (phase.cancelled) {
      const thing =
        effect.kind === 'charge'
          ? `$${effect.amount} charge for ${effect.what}`
          : effect.kind === 'steal'
            ? `move on ${card(effect.card).title}`
            : effect.kind === 'swap'
              ? `swap for ${card(effect.take).title}`
              : effect.kind === 'seize'
                ? 'Repo Man'
                : `takeover of ${GROUP_INFO[effect.group].title}`;
      return `${nameOf(effect.from)} answered your ${thing} with Lawyer Up.`;
    }
    const rival = nameOf(effect.to);
    switch (effect.kind) {
      case 'charge':
        return `${rival} is charging you $${effect.amount} for ${effect.what}.`;
      case 'steal':
        return `${rival} is taking your ${card(effect.card).title}. If you let it go, you draw a card as your cut.`;
      case 'swap':
        return `${rival} is swapping their ${card(effect.give).title} for your ${card(effect.take).title}.`;
      case 'takeover':
        return `${rival} is taking over your full ${GROUP_INFO[effect.group].title}.`;
      case 'seize':
        return `${rival} is sending the Repo Man for the largest card in your bank, the $${me ? topOfBank(me) : 0}.`;
    }
  });

  const logLines = $derived(
    (v?.log ?? [])
      // A debt is worth a line only until it is paid; the payment says the rest.
      .filter((entry, i) => entry.type !== 'owes' || i === 0)
      .map((entry, i) => ({
        key: (v?.log_total ?? v?.log.length ?? 0) - i,
        text: v ? describe(entry, v.seats) : '',
        turn: entry.type === 'turn',
        mine: mySeat !== null && seatsIn(entry).includes(mySeat),
      }))
      .filter((line) => line.text),
  );
  const latest = $derived(logLines.find((line) => !line.turn) ?? logLines[0] ?? null);

  let handWidth = $state(0);
  /** Card width and cards per row: one row while they stay readable, two when they would not. */
  const fan = $derived.by(() => {
    const n = Math.max(1, hand.length);
    const gap = unit * 0.45;
    const most = Math.min(unit * 9.4, (height * 0.27) / 1.4);
    const least = unit * 5.6;
    const one = Math.min(most, (handWidth - gap * (n - 1)) / n);
    if (one >= least || n < 4) return { cw: Math.max(one, least * 0.7), per: n, gap };
    const per = Math.ceil(n / 2);
    const two = Math.min(most, (height * 0.4) / 2.8, (handWidth - gap * (per - 1)) / per);
    return { cw: Math.max(two, least * 0.7), per, gap };
  });
  const handRows = $derived.by(() => {
    const rows: number[][] = [];
    for (let i = 0; i < hand.length; i += fan.per) rows.push(hand.slice(i, i + fan.per));
    return rows;
  });

  let root = $state<HTMLElement | null>(null);
  let peek = $state<{ id: number; left: number; bottom: number } | null>(null);
  const canHover = typeof matchMedia === 'function' && matchMedia('(hover: hover)').matches;
  function showPeek(id: number, event: Event) {
    const held = event.currentTarget as HTMLElement;
    if (!root || (event.type === 'pointerenter' ? !canHover : !held.matches(':focus-visible'))) return;
    const box = held.getBoundingClientRect();
    const frame = root.getBoundingClientRect();
    const wide = unit * 13;
    const centre = box.left + box.width / 2 - frame.left;
    peek = {
      id,
      left: Math.max(8, Math.min(frame.width - wide - 8, centre - wide / 2)),
      bottom: frame.bottom - box.top + 8,
    };
  }

  function onKey(event: KeyboardEvent) {
    if (!shown || !live || over) return;
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if ((event.target as HTMLElement | null)?.closest('input, textarea, select, [contenteditable]')) return;
    const key = event.key;
    if (key === 'Escape') {
      if (showRules || showLog) {
        showRules = false;
        showLog = false;
      } else back();
      return;
    }
    if (showRules) return;
    if (phase?.kind === 'respond' && phase.target === mySeat) {
      if (key.toLowerCase() === 'l' && lawyer !== undefined) act({ type: 'lawyer', card: lawyer });
      else if (key.toLowerCase() === 'a') act({ type: 'accept' });
      return;
    }
    if (/^[0-9]$/.test(key)) {
      const n = key === '0' ? 9 : Number(key) - 1;
      if (flow?.step === 'sheet') {
        if (choices[n]) choose(choices[n]);
      } else if (!flow && hand[n] !== undefined) select(hand[n]);
      return;
    }
    if ((key === 'ArrowLeft' || key === 'ArrowRight') && hand.length && (!flow || flow.step === 'sheet')) {
      const at = flow?.step === 'sheet' ? hand.indexOf(flow.id) : key === 'ArrowRight' ? -1 : 0;
      const next = (at + (key === 'ArrowRight' ? 1 : -1) + hand.length) % hand.length;
      event.preventDefault();
      if (!discarding) flow = { step: 'sheet', id: hand[next] };
      root?.querySelector<HTMLElement>(`[data-card="${hand[next]}"]`)?.focus({ preventScroll: true });
      return;
    }
    if (key.toLowerCase() === 'b' && flow?.step === 'sheet') {
      const bank = choices.find((c) => c.tone === 'bank');
      if (bank) choose(bank);
      return;
    }
    if (key.toLowerCase() === 'e' && myTurn && !flow) endTurn();
  }

  $effect(() => {
    if (!room?.dev_tools) return;
    const hooks = window as unknown as { __tableRig?: (setup: unknown) => void };
    hooks.__tableRig = (setup) => send({ type: 'table', action: { dev: setup } } as unknown as ClientMsg);
    return () => {
      delete hooks.__tableRig;
    };
  });

  const ringOf = (seat: number) =>
    actor !== seat ? null : phase?.kind === 'pay' ? '#f87171' : phase?.kind === 'respond' ? '#a78bfa' : '#fbbf24';
  const doing = (seat: number) =>
    actor !== seat
      ? ''
      : phase?.kind === 'turn'
        ? 'Playing'
        : phase?.kind === 'respond'
          ? 'Deciding'
          : phase?.kind === 'pay'
            ? 'Paying'
            : 'Discarding';
  const focusOn = (node: HTMLElement) => node.focus({ preventScroll: true });
</script>

<svelte:window onkeydown={onKey} />

{#snippet goal(player: LandlordPlayer)}
  {@const full = fullDistricts(player)}
  <span class="goal" title="{full} of {SETS_TO_WIN} full districts. Three wins.">
    {#each Array(SETS_TO_WIN) as _, n (n)}<i class:on={n < full}></i>{/each}
    <span>{full}/{SETS_TO_WIN} full</span>
  </span>
{/snippet}

{#snippet log()}
  <ol class="log">
    {#each logLines as line (line.key)}
      <li class:turn={line.turn} class:mine={line.mine}>{line.text}</li>
    {/each}
  </ol>
{/snippet}

{#if shown && v && room && phase}
  <div
    class="ll"
    class:roomy
    class:narrow
    class:tight
    bind:this={root}
    bind:clientWidth={width}
    bind:clientHeight={height}
    use:fitVisible
    style:font-size="{unit}px"
    data-landlord
    data-phase={phase.kind}
    data-my-turn={myTurn}
  >
    <header class="top">
      <div class="whose" class:mine={actor === mySeat && !over}>
        {#if actor !== null}
          <SeatPortrait character={lookOf(actor)} name={nameOf(actor)} ring={ringOf(actor)} />
        {/if}
        <div class="turn">
          <b>
            {#if over && phase.kind === 'over'}
              {nameOf(phase.winner)} wins
            {:else if phase.kind === 'turn'}
              {myTurn ? 'Your turn' : `${nameOf(phase.seat)}'s turn`}
            {:else if phase.kind === 'respond'}
              {phase.target === mySeat ? 'Your answer' : `${nameOf(phase.target)} to answer`}
            {:else if phase.kind === 'pay'}
              {phase.from === mySeat ? 'You owe' : `${nameOf(phase.from)} owes`} ${phase.amount}
            {:else if phase.kind === 'discard'}
              {discarding ? 'Discard' : `${nameOf(phase.seat)} discards`}
            {/if}
          </b>
          {#if phase.kind === 'turn'}
            <span class="plays" aria-label="{plays} of {PLAYS_PER_TURN} plays left">
              {#each Array(PLAYS_PER_TURN) as _, n (n)}<i class:on={n < plays}></i>{/each}
              <span>{plays} {plays === 1 ? 'play' : 'plays'} left</span>
            </span>
          {/if}
        </div>
        {#if !over}
          <Countdown seconds={v.seconds_left} total={v.seconds_total ?? 0} />
        {/if}
      </div>
      <div class="meta">
        <span title="Cards left in the deck"><Layers /> {v.deck}</span>
        <span class="round">Round {v.round}</span>
        {#if !sideLog}
          <button class="btn ghost" aria-label="Log" onclick={() => (showLog = !showLog)}><History /><span>Log</span></button>
        {/if}
        <button class="btn ghost" aria-label="Rules" onclick={() => (showRules = true)}><BookOpen /><span>Rules</span></button>
      </div>
    </header>

    <div class="mid">
      <div class="table" class:aim-rivals={cramped && flow?.step === 'pick'} class:aim-own={cramped && flow?.step === 'give'}>
        <div class="rivals" style:--n={narrow ? Math.min(2, rivals.length) : rivals.length}>
          {#each rivals as rival (rival.seat)}
            {@const seat = v.seats[rival.seat]}
            {@const full = fullDistricts(rival)}
            <section class="seat" class:active={actor === rival.seat} data-seat={rival.seat}>
              <header>
                <SeatPortrait
                  character={lookOf(rival.seat)}
                  name={seat?.name ?? ''}
                  ring={ringOf(rival.seat)}
                  away={!seat?.connected}
                />
                <span class="who">
                  <b>{seat?.name}</b>
                  {#if doing(rival.seat)}<small class="doing">{doing(rival.seat)}</small>
                  {:else if !seat?.connected}<small>Away, a bot plays</small>{/if}
                </span>
                <span class="stat" title="In the bank: {rival.bank.map((id) => `$${card(id).value}`).join(' ') || 'nothing'}">
                  <Coins /> ${rival.bank_total}
                </span>
                <span class="stat" title="Cards in hand"><Layers /> {rival.hand_size}</span>
                {@render goal(rival)}
              </header>
              {#if full === SETS_TO_WIN - 1 && !over}
                <div class="threat"><TriangleAlert /> One full district from winning</div>
              {/if}
              {#if picking === 'rival' && flow?.step === 'pick'}
                {#if card(flow.id).kind.kind === 'repo_man'}
                  <button class="aim" disabled={!rival.bank.length} onclick={() => pickRival(rival.seat)}>
                    <b>{rival.bank.length ? `Take the $${topOfBank(rival)} from ${seat?.name}` : `${seat?.name} has an empty bank`}</b>
                    <small>The largest card in their bank goes to yours.</small>
                  </button>
                {:else}
                  <button class="aim" onclick={() => pickRival(rival.seat)}>
                    <b>Charge {seat?.name} ${flow.choice.amount ?? 0}</b>
                    <small>{chargeOutlook(rival, flow.choice.amount ?? 0)}</small>
                  </button>
                {/if}
              {/if}
              <div class="districts">
                {#each progress(rival) as { set }, i (i)}
                  <District
                    {set}
                    names={roomy}
                    pickDeed={picking === 'rival_deed' && !set.complete ? (id) => pickDeed(rival.seat, id) : null}
                    pickSet={picking === 'rival_set' && set.complete ? () => pickSet(rival.seat, set.group) : null}
                    whyNot={picking === 'rival_deed' && set.complete
                      ? 'A full district can only be taken whole.'
                      : picking === 'rival_set' && !set.complete
                        ? 'Only a full district can be taken over.'
                        : null}
                  />
                {:else}
                  <span class="none">No deeds on the table</span>
                {/each}
              </div>
            </section>
          {/each}
        </div>

        {#if me}
          <section class="seat own" class:active={actor === mySeat && !over}>
            <header>
              <SeatPortrait character={lookOf(me.seat)} name={nameOf(me.seat)} ring={ringOf(me.seat)} />
              <span class="who"><b>Your table</b></span>
              {@render goal(me)}
              <span class="bank">
                <span class="stat"><Coins /> Bank ${me.bank_total}</span>
                {#each [...me.bank].sort((a, b) => card(b).value - card(a).value) as id (id)}
                  <span class="chip" title={cardTitle(card(id))}>${card(id).value}</span>
                {:else}
                  <small>Empty. A debt would have to be paid in deeds.</small>
                {/each}
              </span>
            </header>
            <div class="districts">
              {#each progress(me) as { set }, i (i)}
                <District
                  {set}
                  names={height >= 460}
                  pickDeed={flow?.step === 'give' ? pickGive : null}
                  moveDeed={(id) => (flow = { step: 'move', deed: id })}
                  {movable}
                />
              {:else}
                <span class="none">No deeds yet. Lay deeds from your hand to start a district.</span>
              {/each}
            </div>
          </section>
        {/if}

        {#if flow && (flow.step === 'sheet' || flow.step === 'confirm' || flow.step === 'move')}
          <div class="drawer" data-drawer={flow.step}>
            {#if flow.step === 'move'}
              {@const deed = card(flow.deed)}
              <div class="detail">
                <span class="big"><CardFace id={flow.deed} full /></span>
              </div>
              <div class="choices">
                <p class="lead"><b>Move {deed.title}</b> to another district. It does not use a play.</p>
                {#each moves as move (move.group)}
                  <button
                    class="choice play"
                    onclick={() => {
                      act({ type: 'move', card: deed.id, group: move.group });
                      flow = null;
                    }}
                  >
                    <b>Move to {GROUP_INFO[move.group].title}</b>
                    <span>{move.result}</span>
                  </button>
                {/each}
                <button class="btn ghost" onclick={back}><Undo2 /> Leave it <kbd>Esc</kbd></button>
              </div>
            {:else if flow.step === 'confirm'}
              <div class="detail">
                <span class="big"><CardFace id={flow.id} full /></span>
              </div>
              <div class="choices">
                <p class="lead"><b>{cardTitle(card(flow.id))}</b></p>
                {#each flow.lines.filter(Boolean) as line, i (i)}
                  <p class:strong={i === 0}>{line}</p>
                {/each}
                <div class="pair">
                  <button class="btn go" onclick={confirm} use:focusOn data-confirm>Do it <kbd>Enter</kbd></button>
                  <button class="btn ghost" onclick={back}><Undo2 /> Back <kbd>Esc</kbd></button>
                </div>
              </div>
            {:else}
              {@const spec = card(flow.id)}
              <div class="detail">
                <span class="big"><CardFace id={flow.id} full /></span>
                <div class="about">
                  <b>{cardTitle(spec)}</b>
                  <small>{kindLabel(spec)}, worth ${spec.value} as payment</small>
                  <p>{cardText(spec)}</p>
                </div>
              </div>
              <div class="choices" class:many={choices.length > 5}>
                {#if !myTurn}
                  <p class="lead">
                    {discarding ? 'You are discarding.' : 'You can play this on your turn.'}
                  </p>
                {/if}
                {#each choices as choice, n (choice.id)}
                  <button
                    class="choice {choice.tone}"
                    disabled={!!choice.blocked || !myTurn}
                    onclick={() => choose(choice)}
                    data-choice={choice.id}
                  >
                    <b>{choice.label}{#if choice.pick}…{/if}</b>
                    <span class:blocked={!!choice.blocked}>{choice.blocked ?? choice.result}</span>
                    <kbd>{choice.tone === 'bank' ? 'B' : n + 1}</kbd>
                  </button>
                {/each}
                <button class="btn ghost" onclick={back}><Undo2 /> Keep it in hand <kbd>Esc</kbd></button>
              </div>
            {/if}
          </div>
        {:else if pickPrompt}
          <div class="pickbar" data-pickbar>
            <span>{pickPrompt}</span>
            <button class="btn ghost" onclick={back}><Undo2 /> Back <kbd>Esc</kbd></button>
          </div>
        {/if}
      </div>

      {#if sideLog}
        <aside class="side">
          <h3><History /> What happened</h3>
          {@render log()}
        </aside>
      {/if}
    </div>

    <footer class="bottom">
      <div class="tray" class:refused={!!errorMessage} aria-live="polite">
        <div class="status">
          {#if errorMessage}
            <b data-refusal><TriangleAlert /> {errorMessage}</b>
          {:else}
            <b>{status}</b>
            {#if latest && !sideLog}<small>{latest.text}</small>{/if}
          {/if}
        </div>
        {#if me && !over}
          {#if discarding && phase.kind === 'discard'}
            <button
              class="btn go"
              disabled={discards.length !== phase.over}
              onclick={() => act({ type: 'discard', cards: discards })}
            >
              Discard {discards.length} of {phase.over}
            </button>
          {:else}
            <button class="btn end" class:ready={myTurn && (plays === 0 || !playable.size)} class:armed={endArmed} disabled={!myTurn} onclick={endTurn} data-end-turn>
              {#if endArmed}
                End with {plays} {plays === 1 ? 'play' : 'plays'} unused?
              {:else}
                End turn
              {/if}
              <kbd>E</kbd>
            </button>
          {/if}
        {/if}
      </div>

      {#if me}
        <div class="hand" bind:clientWidth={handWidth} style:--cw="{fan.cw}px" style:gap="{fan.gap}px" data-hand>
          {#each handRows as row, r (r)}
            <div class="row" style:gap="{fan.gap}px">
              {#each row as id, i (id)}
                {@const n = r * fan.per + i}
                <button
                  class="held"
                  class:selected={selected === id}
                  class:marked={discards.includes(id)}
                  class:ready={playable.has(id)}
                  class:idle={!myTurn && !discarding}
                  onclick={() => select(id)}
                  onpointerenter={(event) => showPeek(id, event)}
                  onpointerleave={() => (peek = null)}
                  onfocus={(event) => showPeek(id, event)}
                  onblur={() => (peek = null)}
                  aria-label="{cardTitle(card(id))}, {kindLabel(card(id))}, ${card(id).value}. {cardText(card(id))}"
                  aria-pressed={selected === id}
                  data-card={id}
                  data-kind={card(id).kind.kind}
                >
                  <CardFace {id} />
                  {#if n < 10}<kbd>{(n + 1) % 10}</kbd>{/if}
                </button>
              {/each}
            </div>
          {:else}
            <div class="none">No cards in hand.</div>
          {/each}
          {#if hand.length > HAND_LIMIT && !discarding}
            <span class="over-limit">{hand.length} cards: you will discard {hand.length - HAND_LIMIT} when your turn ends</span>
          {/if}
        </div>
      {:else}
        <div class="watching"><Eye /> You are watching this table.</div>
      {/if}
    </footer>

    {#if peek && peek.id !== selected && !discarding}
      <div class="peek" style:left="{peek.left}px" style:bottom="{peek.bottom}px">
        <CardFace id={peek.id} full />
      </div>
    {/if}

    {#if showLog && !sideLog}
      <div class="scrim" role="presentation" onclick={(event) => event.target === event.currentTarget && (showLog = false)}>
        <div class="sheet" role="dialog" aria-label="What happened">
          <header class="bar">
            <h2><History /> What happened</h2>
            <button class="btn ghost icon" aria-label="Close" onclick={() => (showLog = false)}><X /></button>
          </header>
          <div class="scroll">{@render log()}</div>
        </div>
      </div>
    {/if}

    {#if live && phase.kind === 'respond' && phase.target === mySeat}
      {@const mineToPush = phase.effect.kind && phase.cancelled}
      <div class="scrim" data-respond>
        <div class="sheet alarm" role="alertdialog" aria-label="Answer an action">
          <h2><Scale /> {mineToPush ? 'They answered with Lawyer Up' : 'This is aimed at you'}</h2>
          <p class="strong">{aimedAtMe}</p>
          <p>
            {#if mineToPush}
              Your action is cancelled unless you answer with a Lawyer Up of your own.
            {:else if phase.effect.kind === 'charge'}
              Lawyer Up cancels the whole charge. Otherwise you pay from your bank or with loose deeds.
            {:else}
              Lawyer Up cancels it and the card they played is wasted.
            {/if}
          </p>
          <Countdown seconds={v.seconds_left} total={v.seconds_total ?? 0} bar />
          <div class="pair">
            {#if lawyer !== undefined}
              <button class="btn go" onclick={() => act({ type: 'lawyer', card: lawyer })} data-lawyer>
                Play Lawyer Up: {mineToPush ? 'push it through' : 'cancel it'} <kbd>L</kbd>
              </button>
            {/if}
            <button class="btn ghost" onclick={() => act({ type: 'accept' })} data-accept>
              {mineToPush ? 'Let it be cancelled' : 'Let it happen'} <kbd>A</kbd>
            </button>
          </div>
          <p class="note">No answer when the clock runs out counts as letting it stand.</p>
        </div>
      </div>
    {/if}

    {#if live && me && phase.kind === 'pay' && phase.from === mySeat}
      <PaySheet
        {me}
        creditor={nameOf(phase.to)}
        amount={phase.amount}
        what={phase.what ?? 'a charge'}
        options={phase.options ?? []}
        seconds={v.seconds_left}
        total={v.seconds_total ?? 0}
        onpay={(cards) => act({ type: 'pay', cards })}
      />
    {/if}

    {#if over && ended && !endHidden}
      <EndScreen
        view={ended}
        {roster}
        lobbyIn={view && room.phase.name === 'game_over' ? room.phase.seconds : null}
        onclose={() => (ended = null)}
      />
      <button class="btn ghost look" onclick={() => (endHidden = true)}>Look at the table</button>
    {:else if over && ended}
      <button class="btn go look" onclick={() => (endHidden = false)}><Crown /> Show the result</button>
    {/if}

    {#if showRules}
      <RulesSheet onclose={() => (showRules = false)} />
    {/if}
  </div>
{/if}

<style>
  .ll {
    position: absolute;
    left: 0;
    top: 0;
    z-index: 10;
    display: flex;
    flex-direction: column;
    gap: 0.45em;
    width: 100%;
    height: 100%;
    padding: 0.5em;
    box-sizing: border-box;
    overflow: hidden;
    background: radial-gradient(ellipse at 50% 20%, #1d4a3a 0%, #0e2a22 60%, #091a16 100%);
    color: #f8fafc;
    line-height: 1.25;
    pointer-events: auto;
    user-select: none;
  }
  .ll :global(svg) {
    width: 1em;
    height: 1em;
    flex: none;
  }
  .ll :global(kbd) {
    padding: 0 0.35em;
    border-radius: 0.3em;
    background: rgba(0, 0, 0, 0.3);
    font: inherit;
    font-size: 0.75em;
    font-weight: 800;
    opacity: 0.8;
  }
  .ll :global(.btn) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.4em;
    padding: 0.45em 0.8em;
    border: 0;
    border-radius: 0.55em;
    font: inherit;
    font-weight: 800;
    color: #f8fafc;
    cursor: pointer;
    white-space: nowrap;
  }
  .ll :global(.btn:disabled) {
    opacity: 0.4;
    cursor: default;
  }
  .ll :global(.btn.ghost) {
    background: rgba(255, 255, 255, 0.1);
  }
  .ll :global(.btn.ghost:hover:not(:disabled)) {
    background: rgba(255, 255, 255, 0.2);
  }
  .ll :global(.btn.go) {
    background: #fbbf24;
    color: #1c1917;
  }
  .ll :global(.btn.go:hover:not(:disabled)) {
    background: #fcd34d;
  }
  .ll :global(.btn.icon) {
    padding: 0.4em;
  }
  .ll :global(.btn:focus-visible),
  .ll :global(button:focus-visible) {
    outline: 0.15em solid #fff;
    outline-offset: 0.1em;
  }
  .ll :global(.scrim) {
    position: absolute;
    inset: 0;
    z-index: 5;
    display: flex;
    align-items: center;
    justify-content: center;
    /* Clear of the room's own buttons in the top right corner. */
    padding: 3.7rem 0.6em 0.6em;
    background: rgba(2, 6, 12, 0.72);
  }
  .ll :global(.scrim.solid) {
    background: rgba(2, 6, 12, 0.9);
  }
  .ll :global(.sheet) {
    display: flex;
    flex-direction: column;
    gap: 0.6em;
    width: min(34em, 100%);
    max-height: 100%;
    padding: 1em;
    box-sizing: border-box;
    border-radius: 0.9em;
    background: #111c2b;
    box-shadow:
      0 0 0 0.07em rgba(255, 255, 255, 0.16),
      0 1em 3em rgba(0, 0, 0, 0.6);
    overflow: hidden;
  }
  .ll :global(.sheet.wide) {
    width: min(52em, 100%);
  }
  .ll :global(.sheet .scroll) {
    min-height: 0;
    overflow-y: auto;
  }

  .top {
    display: flex;
    flex: none;
    align-items: center;
    gap: 0.6em;
    min-height: 2.9rem;
    /* The room's own round buttons sit over the top right corner. */
    padding-right: 16.5rem;
  }
  .whose {
    --portrait: 2.3em;
    display: flex;
    flex: none;
    align-items: center;
    gap: 0.6em;
    max-width: 100%;
    padding: 0.3em 0.8em 0.3em 0.4em;
    border-radius: 999px;
    background: rgba(8, 15, 29, 0.6);
  }
  .whose.mine {
    background: #fbbf24;
    color: #1c1917;
  }
  .whose.mine :global(.countdown) {
    color: #1c1917;
  }
  .turn {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 0.7em;
    min-width: 0;
  }
  .turn b {
    font-size: 1.15em;
    font-weight: 900;
    white-space: nowrap;
  }
  .plays {
    display: inline-flex;
    align-items: center;
    gap: 0.25em;
    font-weight: 700;
    white-space: nowrap;
  }
  .plays i {
    width: 0.8em;
    height: 0.8em;
    border-radius: 999px;
    box-shadow: inset 0 0 0 0.12em currentColor;
    opacity: 0.4;
  }
  .plays i.on {
    background: currentColor;
    opacity: 1;
  }
  .plays span {
    margin-left: 0.2em;
  }
  .meta {
    display: flex;
    align-items: center;
    gap: 0.5em;
    margin-left: auto;
    color: rgba(255, 255, 255, 0.7);
    white-space: nowrap;
  }
  .meta > span {
    display: inline-flex;
    align-items: center;
    gap: 0.3em;
  }

  .mid {
    display: flex;
    flex: 1;
    gap: 0.45em;
    min-height: 0;
  }
  .table {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.45em;
    min-width: 0;
    min-height: 0;
  }
  .rivals {
    display: grid;
    flex: 1 1 0;
    grid-template-columns: repeat(var(--n), minmax(0, 1fr));
    grid-auto-rows: minmax(0, 1fr);
    gap: 0.45em;
    min-height: 5.5em;
  }
  .seat {
    display: flex;
    flex-direction: column;
    gap: 0.35em;
    min-width: 0;
    min-height: 0;
    padding: 0.45em;
    border-radius: 0.7em;
    background: rgba(8, 15, 29, 0.5);
    box-shadow: inset 0 0 0 0.07em rgba(255, 255, 255, 0.1);
    overflow-y: auto;
    scrollbar-width: thin;
  }
  .seat.active {
    box-shadow:
      inset 0 0 0 0.14em #fbbf24,
      0 0 1em rgba(251, 191, 36, 0.25);
  }
  .seat.own {
    flex: 0 1 auto;
    max-height: 58%;
    background: rgba(8, 15, 29, 0.7);
  }
  .aim-rivals .seat.own,
  .aim-own .rivals {
    display: none;
  }
  .aim-own .seat.own {
    flex: 1;
    max-height: none;
  }
  .aim-rivals .rivals,
  .aim-own .seat.own {
    /* Room for the yellow bar that says what to pick. */
    padding-bottom: 3.4em;
  }
  .seat > header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3em 0.6em;
    --portrait: 2.2em;
  }
  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
    margin-right: auto;
  }
  .who b {
    overflow: hidden;
    font-size: 1.05em;
    font-weight: 800;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .who small {
    color: rgba(255, 255, 255, 0.55);
  }
  .who small.doing {
    color: #fcd34d;
    font-weight: 700;
  }
  .stat {
    display: inline-flex;
    align-items: center;
    gap: 0.25em;
    font-weight: 800;
    white-space: nowrap;
  }
  .stat :global(svg) {
    opacity: 0.7;
  }
  .goal {
    display: inline-flex;
    align-items: center;
    gap: 0.2em;
    padding: 0.1em 0.5em;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    font-size: 0.9em;
    font-weight: 700;
    white-space: nowrap;
  }
  .goal i {
    width: 0.75em;
    height: 0.75em;
    border-radius: 0.2em;
    box-shadow: inset 0 0 0 0.1em rgba(255, 255, 255, 0.5);
  }
  .goal i.on {
    background: #fbbf24;
    box-shadow: none;
  }
  .goal span {
    margin-left: 0.25em;
  }
  .threat {
    display: flex;
    align-items: center;
    gap: 0.35em;
    padding: 0.15em 0.5em;
    border-radius: 0.4em;
    background: rgba(239, 68, 68, 0.25);
    color: #fecaca;
    font-weight: 700;
  }
  .districts {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(9.5em, 1fr));
    gap: 0.35em;
    align-items: start;
  }
  .own .districts {
    grid-template-columns: repeat(auto-fill, minmax(10.5em, 1fr));
  }
  .none {
    grid-column: 1 / -1;
    color: rgba(255, 255, 255, 0.5);
  }
  .bank {
    display: flex;
    flex: 1 1 100%;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3em;
    min-width: 0;
  }
  .bank small {
    color: rgba(255, 255, 255, 0.55);
  }
  .chip {
    padding: 0.05em 0.45em;
    border-radius: 0.3em;
    background: #166534;
    box-shadow: inset 0 0 0 0.07em rgba(255, 255, 255, 0.3);
    font-weight: 800;
  }
  .aim {
    display: flex;
    flex-direction: column;
    gap: 0.1em;
    padding: 0.5em 0.7em;
    border: 0;
    border-radius: 0.55em;
    background: #fde047;
    color: #1c1917;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .aim:disabled {
    background: rgba(255, 255, 255, 0.12);
    color: rgba(255, 255, 255, 0.6);
    cursor: default;
  }
  .aim:hover:not(:disabled) {
    background: #fef08a;
  }
  .aim b {
    font-weight: 900;
  }

  .drawer {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    z-index: 3;
    display: flex;
    gap: 0.8em;
    max-height: 100%;
    padding: 0.7em;
    box-sizing: border-box;
    border-radius: 0.8em;
    background: #111c2b;
    box-shadow:
      0 0 0 0.07em rgba(255, 255, 255, 0.18),
      0 -0.6em 2em rgba(0, 0, 0, 0.55);
    overflow-y: auto;
  }
  .detail {
    display: flex;
    flex: none;
    gap: 0.7em;
    align-items: flex-start;
    max-width: 45%;
  }
  .big {
    --cw: 9em;
    display: flex;
    flex: none;
  }
  .about {
    display: flex;
    flex-direction: column;
    gap: 0.15em;
    min-width: 0;
    max-width: 16em;
  }
  .about b {
    font-size: 1.2em;
    font-weight: 900;
  }
  .about small {
    color: rgba(255, 255, 255, 0.6);
  }
  .about p {
    margin: 0.3em 0 0;
    color: rgba(255, 255, 255, 0.85);
  }
  .choices {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.35em;
    min-width: 0;
    align-items: stretch;
  }
  .choices > .btn {
    align-self: flex-start;
  }
  .choices.many {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(15em, 1fr));
    align-content: start;
  }
  .choices p {
    margin: 0;
    color: rgba(255, 255, 255, 0.8);
  }
  .choices p.strong,
  .sheet p.strong {
    font-size: 1.15em;
    font-weight: 800;
    color: #fff;
  }
  .lead {
    color: rgba(255, 255, 255, 0.7);
  }
  .choice {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0.05em 0.6em;
    align-items: center;
    padding: 0.5em 0.7em;
    border: 0;
    border-radius: 0.6em;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .choice b {
    font-size: 1.05em;
    font-weight: 900;
  }
  .choice span {
    grid-column: 1;
  }
  .choice kbd {
    grid-row: 1 / span 2;
    grid-column: 2;
  }
  .choice.play {
    background: #fbbf24;
    color: #1c1917;
  }
  .choice.play:hover:not(:disabled) {
    background: #fcd34d;
  }
  .choice.bank {
    background: #15803d;
    color: #f0fdf4;
  }
  .choice.bank:hover:not(:disabled) {
    background: #16a34a;
  }
  .choice:disabled {
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.6);
    cursor: default;
  }
  .choice .blocked {
    color: #fde68a;
  }
  .pair {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5em;
    margin-top: 0.3em;
  }
  .pickbar {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    z-index: 3;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.6em;
    padding: 0.5em 0.7em;
    border-radius: 0.7em;
    background: #fde047;
    color: #1c1917;
    font-weight: 800;
    box-shadow: 0 -0.3em 1.2em rgba(0, 0, 0, 0.5);
  }
  .pickbar .btn {
    background: rgba(0, 0, 0, 0.75);
  }

  .side {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 0.4em;
    width: 17em;
    min-height: 0;
    padding: 0.5em;
    border-radius: 0.7em;
    background: rgba(8, 15, 29, 0.5);
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 0.4em;
    margin: 0;
    font-size: 0.8em;
    font-weight: 800;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: rgba(255, 255, 255, 0.6);
  }
  .log {
    display: flex;
    flex-direction: column;
    gap: 0.25em;
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
    scrollbar-width: thin;
    user-select: text;
  }
  .log li {
    padding: 0.2em 0.45em;
    border-radius: 0.35em;
    color: rgba(255, 255, 255, 0.82);
  }
  .log li:first-child {
    background: rgba(255, 255, 255, 0.12);
    color: #fff;
  }
  .log li.mine {
    box-shadow: inset 0.2em 0 0 #fbbf24;
  }
  .log li.turn {
    margin-top: 0.3em;
    padding-top: 0.35em;
    border-radius: 0;
    border-top: 0.07em solid rgba(255, 255, 255, 0.14);
    font-size: 0.85em;
    font-weight: 700;
    color: rgba(255, 255, 255, 0.5);
  }

  .bottom {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 0.4em;
  }
  .tray {
    display: flex;
    align-items: center;
    gap: 0.6em;
    min-height: 2.6em;
    padding: 0.3em 0.4em 0.3em 0.8em;
    border-radius: 0.7em;
    background: rgba(8, 15, 29, 0.7);
  }
  .tray.refused {
    background: #7f1d1d;
    box-shadow: inset 0 0 0 0.1em #fca5a5;
  }
  .status {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .status b {
    display: flex;
    align-items: center;
    gap: 0.4em;
    font-weight: 800;
  }
  .status small {
    overflow: hidden;
    color: rgba(255, 255, 255, 0.6);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ll :global(.btn.end) {
    background: rgba(255, 255, 255, 0.14);
  }
  .ll :global(.btn.end.ready) {
    background: #fbbf24;
    color: #1c1917;
  }
  .ll :global(.btn.end.armed) {
    background: #ef4444;
    color: #fff;
  }
  .hand {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    padding-top: 0.7em;
  }
  .row {
    display: flex;
    justify-content: center;
  }
  .held {
    position: relative;
    flex: none;
    padding: 0;
    border: 0;
    border-radius: calc(var(--cw) * 0.075);
    background: none;
    font-size: inherit;
    cursor: pointer;
    transition: transform 0.12s ease;
  }
  .held:hover {
    transform: translateY(-0.3em);
  }
  .held.ready::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: 0 0 0 0.15em #86efac;
    pointer-events: none;
  }
  .held.selected,
  .held.marked {
    transform: translateY(-0.5em);
  }
  .held.selected::after,
  .held.marked::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: 0 0 0 0.2em #fde047;
    pointer-events: none;
  }
  .held.marked::after {
    box-shadow: 0 0 0 0.2em #f87171;
    background: rgba(127, 29, 29, 0.45);
  }
  .held.idle {
    filter: saturate(0.75) brightness(0.9);
  }
  .held kbd {
    position: absolute;
    top: -0.75em;
    left: 50%;
    transform: translateX(-50%);
    background: #0b1220;
    color: #fff;
    opacity: 1;
  }
  .over-limit {
    margin-top: 0.2em;
    color: #fde68a;
    font-size: 0.9em;
    font-weight: 700;
  }
  .watching {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 0.4em;
    padding: 0.6em;
    color: rgba(255, 255, 255, 0.7);
  }
  .peek {
    position: absolute;
    z-index: 4;
    --cw: 13em;
    pointer-events: none;
    filter: drop-shadow(0 0.6em 1.4em rgba(0, 0, 0, 0.7));
  }
  .ll :global(.sheet.alarm) {
    box-shadow:
      0 0 0 0.2em #f87171,
      0 0 3em rgba(248, 113, 113, 0.5);
    animation: alarm 1.1s ease-in-out infinite alternate;
  }
  @keyframes alarm {
    to {
      box-shadow:
        0 0 0 0.2em #fca5a5,
        0 0 5em rgba(248, 113, 113, 0.8);
    }
  }
  .sheet h2 {
    display: flex;
    align-items: center;
    gap: 0.4em;
    margin: 0;
    font-size: 1.4em;
    font-weight: 900;
  }
  .sheet p {
    margin: 0;
    color: rgba(255, 255, 255, 0.8);
  }
  .sheet .note {
    font-size: 0.85em;
    color: rgba(255, 255, 255, 0.5);
  }
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .look {
    position: absolute;
    right: 0.6em;
    bottom: 0.6em;
    z-index: 6;
  }

  /* The room's buttons fold into a two-wide block on a phone, so the top bar
     takes two lines beside it instead of one line under it. */
  @media (max-width: 640px) {
    .top {
      flex-wrap: wrap;
      align-content: flex-start;
      gap: 0.35em;
      min-height: 6.3rem;
      padding-right: 4.9rem;
    }
    .meta {
      margin-left: 0;
    }
    .ll :global(.scrim) {
      padding-top: 6.5rem;
    }
  }
  .narrow .drawer {
    flex-direction: column;
  }
  .narrow .detail {
    max-width: none;
  }
  .narrow .big {
    --cw: 6.5em;
  }
  .tight .round,
  .tight .meta .btn span {
    display: none;
  }
  .tight .turn {
    flex-direction: column;
    align-items: flex-start;
  }
  @media (hover: none) {
    .ll :global(kbd) {
      display: none;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .held,
    .ll :global(.sheet.alarm) {
      transition: none;
      animation: none;
    }
  }
</style>
