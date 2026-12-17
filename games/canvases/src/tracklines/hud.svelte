<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Button } from '@tawks/ui/button';
  import {
    TrainFront, Maximize2, Minimize2, Scan, Ticket, X, Check, Trophy, Lightbulb, CircleHelp, Plus, Minus, Layers,
    TriangleAlert, Route, Gamepad2, Hourglass, Play, GraduationCap, KeyRound, Waves, EyeOff, Square, SquareCheck, CircleX,
    Volume2, VolumeX,
  } from '@lucide/svelte';
  import { CARD_HEX, CARD_LABEL, CARD_ORDER, CARD_SHAPE } from './symbols';
  import type { Act, AiLevel, Card, Game, LogLine, Payment, RouteColor, TicketView } from './types';
  import type { IntroStep } from './intro';

  let {
    game, playerColor, act, fullscreen, toggleFullscreen, fitMap, zoomIn, zoomOut, selected, select, popover,
    focusTicket, showTicket, hintsOn, toggleHints, gamepadOn, muted, toggleMuted, notice, dismissNotice, say, ticker, helpOpen = $bindable(false),
    introOffered, introStep, startIntro, skipIntro, finishIntro, introNext, introAvailable, insets = $bindable({ top: 0, bottom: 0 }), children,
  }: {
    game: Game | null;
    playerColor: (id: string | null | undefined) => string;
    act: (action: Act) => void;
    fullscreen: boolean;
    toggleFullscreen: () => void;
    fitMap: () => void;
    zoomIn: () => void;
    zoomOut: () => void;
    selected: number | null;
    select: (id: number | null) => void;
    popover: { x: number; y: number } | null;
    focusTicket: number | null;
    showTicket: (id: number | null) => void;
    hintsOn: boolean;
    toggleHints: () => void;
    gamepadOn: boolean;
    muted: boolean;
    toggleMuted: () => void;
    notice: { id: number; text: string } | null;
    dismissNotice: () => void;
    say: (text: string) => void;
    ticker: LogLine[];
    helpOpen?: boolean;
    introOffered: boolean;
    introStep: (IntroStep & { at: number; of: number; nudge: string | null }) | null;
    startIntro: () => void;
    skipIntro: () => void;
    finishIntro: () => void;
    introNext: () => void;
    introAvailable: boolean;
    /** How much of the map the panels at its top and bottom edges cover, so the camera can frame around them. */
    insets?: { top: number; bottom: number };
    children: Snippet;
  } = $props();

  const viewer = $derived(game?.viewer ?? null);
  const me = $derived(viewer?.id ?? '');
  const players = $derived(game?.players ?? []);
  const active = $derived(players.find((p) => p.id === game?.active_player_id) ?? null);
  const host = $derived(players.find((p) => p.is_host) ?? null);
  const myTurn = $derived(!!viewer?.is_active && game?.stage === 'playing');
  const mySeat = $derived(players.find((p) => p.id === me) ?? null);
  const who = (id: string) => (id === me ? 'You' : players.find((p) => p.id === id)?.name ?? 'Someone');
  const cityName = (id: string) => game?.cities.find((city) => city.id === id)?.name ?? id;
  const routeOf = (id: number | null) => game?.routes.find((route) => route.id === id) ?? null;
  const routeName = (id: number) => {
    const route = routeOf(id);
    return route ? `${cityName(route.from)} to ${cityName(route.to)}` : 'a route';
  };
  const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
  const cardWords = (card: Card) => (card === 'wild' ? 'a face-up wild' : `a face-up ${card} card`);
  const paymentWords = (p: Payment) =>
    [p.count ? `${p.count} ${CARD_LABEL[p.card].toLowerCase()}` : '', p.wilds ? `${p.wilds} wild` : '', p.extra ? `${p.extra} more of any kind` : '']
      .filter(Boolean).join(' + ');
  const costWords = (color: RouteColor, length: number) =>
    color === 'any' ? `${plural(length, 'card')} of any one color` : `${plural(length, `${color} card`)}`;
  const LEVELS: { level: AiLevel; label: string }[] = [
    { level: 'easy', label: 'Easy' }, { level: 'steady', label: 'Steady' }, { level: 'sharp', label: 'Sharp' },
  ];
  const regionWords = (region: number) =>
    region <= 2 ? 'the East, as far west as Omaha and Houston. The plains, the Rockies and the West are out of play'
    : region === 3 ? 'the East and the plains as far as Denver. The mountain cities and the West Coast are out of play'
    : region === 4 ? 'everything but the West Coast, with both tracks of a double route open'
    : 'the whole map, with both tracks of a double route open';

  // ---- whose turn, and what they can do --------------------------------------

  const turnsUntilMine = $derived.by(() => {
    if (!game || !mySeat || !active) return null;
    return (mySeat.seat - active.seat + players.length) % players.length;
  });
  const offered = $derived(viewer?.ticket_offer ?? []);
  const opening = $derived(game?.stage === 'playing' && offered.length > 0 && !(myTurn && game?.phase === 'choosing_tickets'));
  const status = $derived.by(() => {
    if (!game) return { tone: 'idle', title: 'Setting up the board', detail: '' };
    if (introStep?.id === 'done') return { tone: 'idle', title: 'Intro complete', detail: 'Press Finish to go to the table.' };
    if (introStep) {
      return myTurn || introStep.wants === 'read' || introStep.wants === 'ticket'
        ? { tone: 'you', title: 'Your turn', detail: 'This is the intro. Follow the step on the map.' }
        : { tone: 'wait', title: 'Practice AI is playing', detail: 'You are next.' };
    }
    if (game.stage === 'lobby') {
      if (!viewer?.seated) return { tone: 'idle', title: 'Rails', detail: 'Take a seat to play.' };
      if (viewer.is_host) return { tone: 'idle', title: 'Rails', detail: players.length < 2 ? 'Add a practice opponent or wait for a friend.' : 'Start when everyone is in.' };
      return { tone: 'idle', title: 'Rails', detail: `Waiting for ${host?.name ?? 'the host'} to start.` };
    }
    if (game.stage === 'finished') {
      const winner = game.winner_id ? who(game.winner_id) : 'Nobody';
      return { tone: 'idle', title: `${winner} ${winner === 'You' ? 'win' : 'wins'}`, detail: 'The game is over. Every ticket is shown below.' };
    }
    if (!viewer?.seated) return { tone: 'wait', title: `${active?.name ?? 'Someone'} is playing`, detail: 'You are watching. Join the next game to play.' };
    if (opening) return { tone: 'you', title: `Choose your opening tickets: keep at least ${viewer.must_keep}`, detail: 'Everyone chooses at once. Kept tickets add their points if joined and take them away if not.' };
    if (myTurn) {
      if (game.phase === 'choosing_tickets') return { tone: 'you', title: 'Your turn: keep at least 1 ticket', detail: 'Each one kept is +points if joined, the same minus if still open at the end.' };
      if (game.phase === 'drew_one') return { tone: 'you', title: 'Your turn: take 1 more card', detail: 'From the face-up row (not a wild) or the deck.' };
      const options = [
        viewer.cards_to_take ? 'take 2 cards (a face-up wild is the whole draw)' : '',
        viewer.can_build ? 'build a glowing route' : '',
        viewer.can_take_tickets ? 'take tickets' : '',
      ].filter(Boolean);
      const sentence = options.length > 1 ? `${options.slice(0, -1).join(', ')} or ${options[options.length - 1]}` : options[0] ?? '';
      return { tone: 'you', title: 'Your turn', detail: sentence ? `${sentence[0].toUpperCase()}${sentence.slice(1)}.` : '' };
    }
    const waitingOn = players.filter((p) => p.choosing).map((p) => p.name);
    if (waitingOn.length) return { tone: 'wait', title: `${active?.name ?? 'Someone'} is up`, detail: `Waiting for ${waitingOn.join(', ')} to choose opening tickets.` };
    const wait = turnsUntilMine === 1 ? 'You are next.' : turnsUntilMine ? `You play after ${turnsUntilMine - 1} more.` : '';
    return { tone: 'wait', title: `${active?.name ?? 'Someone'} is playing`, detail: wait };
  });

  // The server says how long is left when the view is made; count on from there.
  let clockSetAt = $state(0);
  let now = $state(0);
  $effect(() => {
    void game?.turn_seconds_left;
    void game?.turn;
    clockSetAt = performance.now();
    now = clockSetAt;
    if (game?.turn_seconds_left == null) return;
    const timer = setInterval(() => (now = performance.now()), 1000);
    return () => clearInterval(timer);
  });
  const secondsLeft = $derived(
    game?.turn_seconds_left == null ? null : Math.max(0, Math.round(game.turn_seconds_left - (now - clockSetAt) / 1000)),
  );

  const whyNotNow = $derived.by(() => {
    if (!game || game.stage !== 'playing') return 'The game has not started yet.';
    if (!viewer?.seated) return 'You are watching this game. Join the next one to play.';
    if (offered.length) return `Choose which tickets to keep first: at least ${viewer.must_keep}.`;
    if (!myTurn) return `It is ${active?.name ?? 'someone else'}'s turn. Yours is coming up.`;
    return null;
  });

  const hint = $derived.by(() => {
    const suggestion = viewer?.suggestion;
    if (!hintsOn || !suggestion || !game || (!myTurn && !opening)) return null;
    switch (suggestion.kind) {
      case 'build': return { text: `build ${routeName(suggestion.route)}`, route: suggestion.route };
      case 'buy_rights': return { text: `buy running rights over ${routeName(suggestion.route)}`, route: suggestion.route };
      case 'washout': return { text: `wash out ${routeName(suggestion.route)}`, route: suggestion.route };
      case 'take_card': {
        const card = suggestion.slot === null ? null : game.market[suggestion.slot];
        return { text: card ? `take the ${CARD_LABEL[card].toLowerCase()} card` : 'take a card from the deck', route: null };
      }
      case 'take_tickets': return { text: 'take tickets', route: null };
      case 'keep_tickets': return { text: `keep ${plural(suggestion.keep.length, 'marked ticket')}`, route: null };
    }
  });
  const hintSlot = $derived(hintsOn && myTurn && viewer?.suggestion?.kind === 'take_card' ? viewer.suggestion.slot : undefined);
  const hintKeep = $derived(new Set(hintsOn && viewer?.suggestion?.kind === 'keep_tickets' ? viewer.suggestion.keep : []));
  const openStake = $derived(viewer?.projection.tickets_open ?? 0);

  function describe(line: LogLine): string | null {
    const name = 'player' in line ? who(line.player) : '';
    switch (line.kind) {
      case 'took_card': return `${name} took ${line.card ? cardWords(line.card) : 'a card from the deck'}`;
      case 'market_cleared': return 'Three wilds showed face up, so the row was dealt again';
      case 'built': return `${name} built ${routeName(line.route)} for ${plural(line.points, 'point')}${line.repaired ? ', repairing the washout' : ''}`;
      case 'rights': return `${name} bought running rights over ${routeName(line.route)}. ${who(line.owner)} scored ${line.points} for it`;
      case 'washout': return `${name} washed out ${routeName(line.route)}. Building it now costs ${game?.washout_repair ?? 2} more cards`;
      case 'took_tickets': return `${name} kept ${plural(line.kept, 'ticket')}`;
      case 'skipped': return `${name} had no move and ${name === 'You' ? 'were' : 'was'} skipped`;
      case 'autoplayed': return `${name} ran out of time, so the practice AI played the turn`;
      case 'last_round': return `${name} ${name === 'You' ? 'are' : 'is'} down to ${game?.last_round_cars ?? 2} cars or fewer. Everyone else gets one more turn`;
      default: return null;
    }
  }
  // Your own draws are already in front of you; the feed is for what you might have missed.
  const ownDraw = (line: LogLine) => (line.kind === 'took_card' || line.kind === 'took_tickets') && line.player === me;
  const tickerLines = $derived(ticker.flatMap((line) => {
    const text = ownDraw(line) ? null : describe(line);
    const hit = (line.kind === 'washout' || line.kind === 'built') && line.player !== me;
    return text ? [{ seq: line.seq, text, player: 'player' in line ? line.player : '', good: false, hit }] : [];
  }).slice(-3));

  // ---- cards -------------------------------------------------------------------

  const hand = $derived(CARD_ORDER.flatMap((card) => {
    const count = viewer?.hand.find((h) => h.card === card)?.count ?? 0;
    return count ? [{ card, count }] : [];
  }));
  const handSize = $derived(hand.reduce((sum, item) => sum + item.count, 0));
  const takeLabel = $derived(
    !myTurn || !viewer?.cards_to_take ? 'Face-up cards' : viewer.cards_to_take === 2 ? 'Take 2 cards' : 'Take 1 more card',
  );
  function takeCard(slot: number | null) {
    if (whyNotNow) return say(whyNotNow);
    if (!viewer?.cards_to_take) return say(game?.phase === 'start' ? 'There are no cards left to take.' : 'Finish choosing tickets first.');
    if (slot !== null && !viewer.market_open[slot]) return say('A face-up wild is a whole draw, so it cannot be your second card. Take another card or the deck.');
    act({ kind: 'draw_card', slot });
  }
  function takeTickets() {
    if (whyNotNow) return say(whyNotNow);
    if (game?.phase === 'drew_one') return say('You already took a card this turn. Take one more to finish your turn.');
    if (!viewer?.can_take_tickets) return say(viewer?.ticket_refusal ?? 'You cannot take tickets right now.');
    act({ kind: 'draw_tickets' });
  }

  // ---- the selected route ------------------------------------------------------

  const route = $derived(routeOf(selected));
  const offer = $derived(viewer?.offers.find((o) => o.route === selected) ?? null);
  let payWith = $state<Card | null>(null);
  $effect(() => {
    void selected;
    payWith = null;
  });
  const freshTurn = $derived(myTurn && game?.phase === 'start' && !offered.length);
  const payment = $derived(offer?.payments.find((p) => p.card === payWith) ?? offer?.payments[0] ?? null);
  const rightsPayment = $derived(offer?.rights.find((p) => p.card === payWith) ?? offer?.rights[0] ?? null);
  const canBuildNow = $derived(freshTurn && !!payment);
  const canCrossNow = $derived(freshTurn && !!rightsPayment && !!route?.owner && route.owner !== me);
  const canWashNow = $derived(freshTurn && !!offer?.can_wash);
  const payChoices = $derived(canBuildNow ? offer?.payments ?? [] : canCrossNow ? offer?.rights ?? [] : []);
  const routeTickets = $derived(
    (viewer?.tickets ?? []).flatMap((t, i) => (selected !== null && !t.done && t.path.includes(selected) ? [String.fromCharCode(65 + i)] : [])),
  );
  const holdsRights = $derived(selected !== null && !!mySeat?.rights.includes(selected));
  const routeNote = $derived.by(() => {
    if (!route || !game) return null;
    if (!route.in_play) return `This part of the map is out of play with ${plural(game.seats, 'player')}.`;
    if (route.owner) {
      if (route.owner === me) return 'You built this route.';
      if (holdsRights) return `${who(route.owner)} built this route. You hold running rights over it, so it joins your tickets.`;
      if (canCrossNow) return null;
      return offer?.rights_refusal ?? `${who(route.owner)} built this route. It is closed to everyone else.`;
    }
    if (!viewer?.seated) return 'You are watching this game. Join the next one to build.';
    if (offer?.refusal) return offer.refusal;
    if (canBuildNow) return null;
    if (!myTurn) return 'You hold the cards for this. Build it on your turn.';
    if (game.phase === 'drew_one') return 'You already took a card this turn. Take one more, then build this next turn.';
    return 'Choose your tickets first.';
  });
  let stageSize = $state({ width: 0, height: 0 });
  let routePanel = $state({ width: 280, height: 220 });
  // Above the route when there is room, below it otherwise, and always inside the map.
  const routePlace = $derived.by(() => {
    if (!popover) return '';
    const inside = (value: number, size: number, room: number) => Math.round(Math.max(8, Math.min(value, room - size - 8)));
    const { width, height } = routePanel;
    const above = popover.y - 24 - height;
    const below = popover.y + 28;
    if (above >= 8 || below + height <= stageSize.height - 8) {
      return `left:${inside(popover.x - width / 2, width, stageSize.width)}px; top:${above >= 8 ? Math.round(above) : below}px`;
    }
    // A short stage has no room above or below, so the panel stands beside the route instead of on it.
    const right = popover.x + 36;
    const left = right + width <= stageSize.width - 8 ? right : popover.x - 36 - width;
    return `left:${inside(left, width, stageSize.width)}px; top:${inside(popover.y - height / 2, height, stageSize.height)}px`;
  });
  let buildButton = $state<HTMLButtonElement | null>(null);
  // The panel is drawn a frame after the route is selected, so wait for the button itself.
  $effect(() => {
    if (selected !== null && (canBuildNow || canCrossNow) && buildButton) buildButton.focus({ preventScroll: true });
  });
  function build() {
    if (!route) return;
    if (canBuildNow && payment) act({ kind: 'claim_route', route: route.id, color: payment.card });
    else if (canCrossNow && rightsPayment) act({ kind: 'buy_rights', route: route.id, color: rightsPayment.card });
  }

  // ---- tickets -----------------------------------------------------------------

  const tickets = $derived((viewer?.tickets ?? []).map((t, i) => ({ ...t, letter: String.fromCharCode(65 + i) })));
  const built = (t: TicketView) => t.path.length - t.missing.length;
  const ticketProgress = (t: TicketView) =>
    t.done ? 'Joined'
    : t.lost ? t.lost
    : t.out_of_reach ? `Out of reach: needs ${plural(t.cars_needed, 'car')}, you have ${mySeat?.cars ?? 0}`
    : built(t) === 0 ? `Needs ${plural(t.cars_needed, 'car')}${t.rights.length ? ' and running rights' : ''}`
    : `${built(t)} of ${plural(t.path.length, 'route')} built, ${plural(t.cars_needed, 'car')} to go`;
  const stake = (t: TicketView) => `Adds ${t.points} at the end if the two cities are joined. Takes ${t.points} away if not.`;
  let keep = $state<number[]>([]);
  // A new offer starts with nothing ticked; a fresh view of the same offer keeps the ticks.
  const offerKey = $derived(offered.map((t) => t.id).join());
  let tickedFor = '';
  $effect(() => {
    if (offerKey === tickedFor) return;
    tickedFor = offerKey;
    keep = [];
  });
  const toggleKeep = (id: number) => (keep = keep.includes(id) ? keep.filter((k) => k !== id) : [...keep, id]);
  const offerWords = (t: TicketView) => {
    const cars = mySeat?.cars ?? 0;
    const parts = [`About ${plural(t.cars_needed, 'car')} of track; you have ${cars}`];
    if (t.shared_cars) parts.push(`${t.shared_cars} of them shared with your other tickets`);
    if (t.rights.length) parts.push('the cheapest way crosses rival track');
    if (t.out_of_reach) parts.push('more cars than you have');
    return parts.join(', ') + '.';
  };

  // ---- end of game -------------------------------------------------------------

  const standings = $derived([...players].sort((a, b) => b.score - a.score || b.tickets_done - a.tickets_done));
  let resultsOpen = $state(true);
  // Open the scores when the game ends, not on every later view, so "Look at the board" stays put.
  const finished = $derived(game?.stage === 'finished');
  $effect(() => {
    if (finished) resultsOpen = true;
  });
  let confirmEnd = $state(false);
  const leastCars = $derived(players.length ? Math.min(...players.map((p) => p.cars)) : 0);

  let coachHeight = $state(0);
  let offerHeight = $state(0);
  const choosing = $derived(game?.stage === 'playing' && offered.length > 0);
  $effect(() => {
    const next = { top: introStep ? coachHeight + 16 : 0, bottom: choosing ? offerHeight + 16 : 0 };
    if (next.top !== insets.top || next.bottom !== insets.bottom) insets = next;
  });
</script>

{#snippet shape(color: RouteColor, size: number)}
  <svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" class="shrink-0">
    <path d={CARD_SHAPE[color]} fill={CARD_HEX[color]} fill-rule="evenodd" stroke="#0b1213" stroke-width="1.6" stroke-linejoin="round" />
  </svg>
{/snippet}

{#snippet seat(id: string)}
  {@const p = players.find((player) => player.id === id)}
  <span class="seat" style="background:{playerColor(id)}">{(p?.seat ?? 0) + 1}</span>
{/snippet}

<div class="hud text-foreground" data-stage={game?.stage ?? 'loading'}>
  <header class="banner" data-tone={status.tone}>
    <div class="status" role="status" aria-live="polite">
      {#if active && game?.stage === 'playing'}{@render seat(active.id)}{:else}<TrainFront size={20} class="text-muted-foreground" />{/if}
      <div class="min-w-0">
        <div class="status-title">{status.title}</div>
        {#if status.detail}<div class="status-detail">{status.detail}</div>{/if}
      </div>
      {#if game?.last_round && game.stage === 'playing'}
        <span class="pill warn" data-last-round><Hourglass size={13} /> Last round: {plural(game.last_round.turns_left, 'turn')} left.{openStake ? ` Your open tickets cost ${openStake} if not joined.` : ''}</span>
      {:else if game?.stage === 'playing' && leastCars <= game.last_round_cars + 6}
        <span class="pill" class:warn={leastCars <= game.last_round_cars + 3} data-ending-soon title="When someone is down to {game.last_round_cars} cars or fewer, everyone else takes one more turn and the game ends.">Ends at {game.last_round_cars} cars. Fewest now: {leastCars}.{openStake ? ` Your open tickets: ${openStake} at stake.` : ''}</span>
      {/if}
      {#if game?.stage === 'playing' && secondsLeft !== null && secondsLeft <= 30}
        <span class="pill" class:warn={myTurn} data-clock title="When the time runs out the practice AI plays this turn so the table keeps moving.">
          <Hourglass size={13} /> {myTurn ? `${secondsLeft}s to move` : `${secondsLeft}s, then the practice AI plays for ${active?.name ?? 'them'}`}
        </span>
      {/if}
    </div>
    <nav class="tools" aria-label="Board tools">
      {#if game?.stage === 'playing'}
        <Button variant={hintsOn ? 'secondary' : 'ghost'} size="icon" aria-pressed={hintsOn} aria-label={hintsOn ? 'Turn suggestions off' : 'Turn suggestions on'} title={hintsOn ? 'Suggestions are on' : 'Suggestions are off'} data-hints-toggle onclick={toggleHints}><Lightbulb /></Button>
      {/if}
      <Button variant="ghost" size="icon" aria-pressed={muted} aria-label={muted ? 'Turn sound on' : 'Turn sound off'} title={muted ? 'Sound is off' : 'Sound is on'} data-sound-toggle onclick={toggleMuted}>{#if muted}<VolumeX />{:else}<Volume2 />{/if}</Button>
      <Button variant={helpOpen ? 'secondary' : 'ghost'} size="icon" aria-label="How to play" title="How to play" onclick={() => (helpOpen = !helpOpen)}><CircleHelp /></Button>
      <span class="zoom-tools">
        <Button variant="ghost" size="icon" aria-label="Zoom out" title="Zoom out" onclick={zoomOut}><Minus /></Button>
        <Button variant="ghost" size="icon" aria-label="Zoom in" title="Zoom in" onclick={zoomIn}><Plus /></Button>
      </span>
      <Button variant="ghost" size="icon" aria-label="Show the whole map" title="Show the whole map" onclick={fitMap}><Scan /></Button>
      <Button variant="ghost" size="icon" aria-label={fullscreen ? 'Leave full screen' : 'Full screen'} title={fullscreen ? 'Leave full screen' : 'Full screen'} onclick={toggleFullscreen}>{#if fullscreen}<Minimize2 />{:else}<Maximize2 />{/if}</Button>
    </nav>
  </header>

  <div class="stage" bind:clientWidth={stageSize.width} bind:clientHeight={stageSize.height}>
    {@render children()}

    {#if hint && !introStep && !choosing}
      <button class="hint" data-nav data-hint data-route={hint.route} onclick={() => (hint.route !== null ? select(hint.route) : undefined)} title="Suggestions come from the practice AI. Turn them off with the light bulb.">
        <Lightbulb size={14} /> <span>Suggested: {hint.text}</span>
      </button>
    {/if}

    {#if game && game.stage !== 'finished' && game.cities.some((c) => !c.in_play) && !introStep}
      <div class="closed-note" data-closed-note title="The board grows with the table. Grey cities and routes are out of play.">Board for {plural(game.seats, 'player')}: grey cities are out of play</div>
    {/if}

    {#if introStep}
      <section class="panel coach" aria-label="Intro" bind:clientHeight={coachHeight}>
        <div class="eyebrow"><GraduationCap size={14} /> Intro, step {introStep.at} of {introStep.of}</div>
        <h2>{introStep.title}</h2>
        <p>{introStep.body}</p>
        {#if introStep.nudge}<p class="nudge"><TriangleAlert size={14} /> {introStep.nudge}</p>{/if}
        <div class="row">
          {#if introStep.wants === 'next'}
            <Button data-nav data-intro-finish onclick={finishIntro}><Check /> Finish</Button>
          {:else}
            {#if introStep.wants === 'read'}<Button data-nav data-intro-next onclick={introNext}>Next</Button>{/if}
            <Button variant="ghost" data-nav data-intro-skip onclick={skipIntro}>Skip intro</Button>
            {#if introStep.wants === 'wait'}<span class="muted">The practice opponent is playing.</span>{/if}
          {/if}
        </div>
      </section>
    {/if}

    {#if game?.stage === 'lobby' && !introStep}
      <section class="panel lobby" aria-label="Table">
        {#if introOffered}
          <div class="offer">
            <div class="eyebrow"><GraduationCap size={14} /> New to Rails?</div>
            <p>Play a two minute intro on the real board. It does not hold up the table, and you can skip it at any step.</p>
            <div class="row">
              <Button data-nav data-intro-start onclick={startIntro}><Play /> Play the intro</Button>
              <Button variant="ghost" data-nav data-intro-decline onclick={skipIntro}>Skip</Button>
            </div>
          </div>
        {/if}
        <h2>Rails</h2>
        <p>Build routes, join the cities on your secret tickets, and cut your rivals off. Two to five players.</p>
        <p class="muted" data-board-words>With {plural(game.seats, 'player')}{game.length === 'full' ? ' in a full game' : ''} the board is {regionWords(game.region)}. It grows as seats fill and is fixed when the game starts.</p>
        <ul class="seats">
          {#each players as player (player.id)}
            <li>{@render seat(player.id)} <strong>{player.id === me ? `${player.name} (you)` : player.name}</strong>{#if player.is_host}<span class="muted">Host</span>{/if}</li>
          {/each}
          {#if players.length < 5}<li class="muted">{plural(5 - players.length, 'open seat')}</li>{/if}
        </ul>
        {#if viewer?.is_host}
          <div class="row" role="group" aria-label="Game length">
            <Button variant={game.length === 'quick' ? 'secondary' : 'ghost'} size="sm" aria-pressed={game.length === 'quick'} data-nav onclick={() => act({ kind: 'set_length', length: 'quick' })}>Quick game</Button>
            <Button variant={game.length === 'full' ? 'secondary' : 'ghost'} size="sm" aria-pressed={game.length === 'full'} data-nav onclick={() => act({ kind: 'set_length', length: 'full' })}>Full game</Button>
            <span class="muted">{game.cars_per_player} cars each, about {game.length === 'quick' ? 15 : 25} minutes</span>
          </div>
          {#if players.some((p) => p.is_ai) || players.length < 2}
            <div class="row" role="group" aria-label="Practice opponents">
              <span class="muted">Practice opponents:</span>
              {#each LEVELS as l (l.level)}
                <Button variant={game.ai_level === l.level ? 'secondary' : 'ghost'} size="sm" aria-pressed={game.ai_level === l.level} data-nav data-ai-level={l.level} onclick={() => act({ kind: 'set_ai_level', level: l.level })}>{l.label}</Button>
              {/each}
            </div>
          {/if}
        {:else}
          <p class="muted">{game.length === 'quick' ? 'Quick game' : 'Full game'}: {game.cars_per_player} cars each.</p>
        {/if}
        <div class="row">
          {#if !viewer?.seated}
            <Button data-nav data-join disabled={players.length >= 5} onclick={() => act({ kind: 'join' })}>{players.length >= 5 ? 'Table full' : 'Take a seat'}</Button>
          {/if}
          {#if viewer?.is_host}
            <Button variant="secondary" data-nav data-add-ai disabled={players.length >= 5} onclick={() => act({ kind: 'add_ai' })}>Add practice opponent</Button>
            {#if players.some((p) => p.is_ai)}<Button variant="ghost" data-nav onclick={() => act({ kind: 'remove_ai' })}>Remove one</Button>{/if}
            <Button data-nav data-start disabled={players.length < 2} onclick={() => act({ kind: 'start' })}><Play /> Start game</Button>
          {:else if viewer?.seated}
            <span class="muted">You have a seat. Waiting for {host?.name ?? 'the host'} to start.</span>
          {/if}
          {#if viewer?.seated}<Button variant="ghost" data-nav data-leave onclick={() => act({ kind: 'leave' })}>Leave seat</Button>{/if}
        </div>
        {#if viewer?.is_host && players.length < 2}<p class="muted">You need two players. Add a practice opponent to play alone.</p>{/if}
      </section>
    {/if}

    {#if game?.stage === 'finished'}
      {#if resultsOpen}
        <section class="panel results" aria-label="Final scores" data-results>
          <div class="eyebrow"><Trophy size={14} /> Final scores</div>
          <h2>{status.title}</h2>
          <table>
            <thead><tr><th>Player</th><th>Routes</th><th>Tickets</th><th>Bonuses</th><th>Total</th></tr></thead>
            <tbody>
              {#each standings as p (p.id)}
                <tr class:winner={p.id === game.winner_id}>
                  <td>{@render seat(p.id)} {p.id === me ? 'You' : p.name}{#if p.id === game.winner_id}<span class="tag">Winner</span>{/if}</td>
                  <td>{p.route_points}</td>
                  <td class:lost={p.ticket_points < 0}>{p.ticket_points}<small>{p.tickets_done} joined, {p.tickets_failed} open</small></td>
                  <td>{p.bonus_points}<small>{[p.longest_bonus ? 'longest line' : '', p.most_tickets_bonus ? 'most tickets' : '', p.rights_bonus ? 'unused rights' : ''].filter(Boolean).join(', ') || 'none'}</small></td>
                  <td><strong>{p.score}</strong></td>
                </tr>
              {/each}
            </tbody>
          </table>
          <div class="reveal" data-reveal>
            {#each standings as p (p.id)}
              <div class="reveal-player">
                <div class="reveal-name">{@render seat(p.id)} {p.id === me ? 'Your tickets' : `${p.name}'s tickets`}</div>
                <ul>
                  {#each p.revealed as t, i (i)}
                    <li class:done={t.done}>{#if t.done}<Check size={13} />{:else}<CircleX size={13} />{/if} {t.from_name} to {t.to_name} <b>{t.done ? '+' : '-'}{t.points}</b></li>
                  {/each}
                  {#if !p.revealed.length}<li class="muted">No tickets</li>{/if}
                </ul>
              </div>
            {/each}
          </div>
          <p class="muted">Routes score as built. Joined tickets add their points and open ones take them away. Longest line and most tickets joined earn {game.longest_line_bonus} each, and each unused running rights piece earns {game.unused_rights_points}.</p>
          <div class="row">
            <Button data-nav data-new-game onclick={() => act({ kind: 'reset' })}><Play /> New game</Button>
            <Button variant="ghost" data-nav onclick={() => (resultsOpen = false)}>Look at the board</Button>
          </div>
        </section>
      {:else}
        <div class="reopen"><Button variant="secondary" data-nav onclick={() => (resultsOpen = true)}><Trophy /> Final scores</Button></div>
      {/if}
    {/if}

    {#if route && popover && game}
      <section class="panel route" aria-label="Route" style={routePlace} bind:clientWidth={routePanel.width} bind:clientHeight={routePanel.height} data-route-panel>
        <div class="route-head">
          <h2>{cityName(route.from)} to {cityName(route.to)}</h2>
          <Button variant="ghost" size="icon-sm" aria-label="Close" onclick={() => select(null)}><X /></Button>
        </div>
        {#if route.in_play && (!route.owner || canCrossNow)}
          <ul class="facts">
            <li>{@render shape(route.color, 16)} {route.owner ? 'Rights cost' : 'Costs'} {costWords(route.color, route.length)}{#if route.washed_by && !route.owner}, plus {game.washout_repair} more of any kind{/if}</li>
            {#if route.owner}
              <li><KeyRound size={14} /> {who(route.owner)} scores its {plural(route.points, 'point')} again. You keep no track, but it joins your tickets. Once a game.</li>
            {:else}
              <li><Check size={14} /> Scores {plural(route.points, 'point')}</li>
              {#if mySeat}<li><TrainFront size={14} /> Uses {route.length} of your {plural(mySeat.cars, 'car')}</li>{/if}
            {/if}
            {#if routeTickets.length}<li><Ticket size={14} /> On the way for ticket {routeTickets.join(' and ')}</li>{/if}
          </ul>
        {/if}
        {#if route.washed_by && !route.owner}<p class="washed" data-washed><Waves size={14} /> Washed out by {who(route.washed_by)}. Whoever builds it pays {game.washout_repair} more cards to repair it.</p>{/if}
        {#if routeNote}<p class="note" data-route-note>{routeNote}</p>{/if}
        {#if payChoices.length > 1}
          <div class="pay" role="radiogroup" aria-label="Pay with">
            {#each payChoices as p (p.card)}
              <button role="radio" aria-checked={(canBuildNow ? payment : rightsPayment)?.card === p.card} data-nav onclick={() => (payWith = p.card)}>
                {@render shape(p.card, 14)} {paymentWords(p)}
              </button>
            {/each}
          </div>
        {/if}
        {#if canBuildNow && payment}
          <div class="row">
            <Button bind:ref={buildButton} data-nav data-build onclick={build}>Build for {paymentWords(payment)}</Button>
            <Button variant="ghost" data-nav onclick={() => select(null)}>Cancel</Button>
          </div>
        {:else if canCrossNow && rightsPayment}
          <div class="row">
            <Button bind:ref={buildButton} data-nav data-buy-rights onclick={build}><KeyRound /> Buy rights for {paymentWords(rightsPayment)}</Button>
            <Button variant="ghost" data-nav onclick={() => select(null)}>Cancel</Button>
          </div>
        {/if}
        {#if !route.owner && route.in_play && viewer?.seated && game.stage === 'playing'}
          {#if canWashNow}
            <div class="wash-row">
              <Button variant="secondary" size="sm" data-nav data-washout onclick={() => act({ kind: 'washout', route: route.id })}><Waves /> Wash it out</Button>
              <small>Your one washout. Uses your turn. Whoever builds it later pays {game.washout_repair} more cards.</small>
            </div>
          {:else if offer?.wash_refusal && (mySeat?.washouts_left ?? 0) > 0 && !route.washed_by}
            <small class="muted" data-wash-refusal>Washout: {offer.wash_refusal}</small>
          {/if}
        {/if}
      </section>
    {/if}

    {#if helpOpen}
      <section class="panel help" aria-label="How to play">
        <div class="route-head">
          <h2>How to play</h2>
          <Button variant="ghost" size="icon-sm" aria-label="Close" onclick={() => (helpOpen = false)}><X /></Button>
        </div>
        <ol>
          <li>On your turn do one thing: take 2 cards, build a route, take tickets, buy running rights, or wash out a route. A face-up wild is a whole draw on its own.</li>
          <li>A route costs as many cards as it is long, all in its color. Grey routes take any one color. Wild cards stand in for any color. Long routes pay far more per car.</li>
          <li>Your tickets are secret: rivals only see how many you hold. At the end a joined ticket adds its points and an open one takes them away. You keep at least 2 of 3 at the start and at least 1 of 2 when you take more.</li>
          <li>A built route is closed to everyone else, and there are fewer routes than players need. Block a rival by taking the route they need. The answer is a longer way round, or once a game, running rights: pay a rival route's cost, they score it again, and it joins your tickets. An unused rights piece earns {game?.unused_rights_points ?? 3} at the end.</li>
          <li>Once a game you can wash out an unbuilt route. Whoever builds it later pays {game?.washout_repair ?? 2} more cards. Not the last open way into a city, not one of a built pair, and not in the last round.</li>
          <li>The board grows with the table: with fewer players the West is out of play, and double routes open at four.</li>
          <li>When someone is down to {game?.last_round_cars ?? 2} cars or fewer, everyone else takes one more turn. Longest line and most tickets joined earn {game?.longest_line_bonus ?? 10} each. Most points wins.</li>
        </ol>
        <dl class="controls">
          <dt>Mouse or touch</dt><dd>Drag to move the map, scroll or pinch to zoom, select a route to see its cost.</dd>
          <dt>Keys</dt><dd>Arrows move, plus and minus zoom, 0 shows the whole map, R steps through routes, 1 to 5 take a face-up card, D takes from the deck, T takes tickets.</dd>
          <dt>Controller</dt><dd>Stick moves, triggers zoom, bumpers step through routes, the pad moves between buttons, A selects, B goes back.</dd>
        </dl>
        <div class="row">
          <Button variant="secondary" data-nav data-intro-start disabled={!introAvailable || !!introStep} onclick={startIntro}><GraduationCap /> Play the intro</Button>
          {#if !introAvailable}<span class="muted">The intro is here again once this game is over.</span>{/if}
        </div>
        {#if game?.stage === 'playing'}<p class="muted">If someone leaves mid-game their seat stays: after the turn clock the practice AI plays for them, and the board does not change.</p>{/if}
        {#if viewer?.is_host && game?.stage === 'playing' && !introStep}
          <div class="row">
            {#if confirmEnd}
              <Button variant="destructive" size="sm" data-nav data-end-game-confirm onclick={() => { confirmEnd = false; helpOpen = false; act({ kind: 'reset' }); }}>End it for everyone</Button>
              <Button variant="ghost" size="sm" data-nav onclick={() => (confirmEnd = false)}>Keep playing</Button>
            {:else}
              <Button variant="ghost" size="sm" data-nav data-end-game onclick={() => (confirmEnd = true)}>End this game</Button>
              <span class="muted">Only the host can.</span>
            {/if}
          </div>
        {/if}
      </section>
    {/if}

    <div class="feed">
      {#if gamepadOn && game?.stage === 'playing'}
        <div class="pad-hint"><Gamepad2 size={13} /> Bumpers: routes. Pad: buttons. A: select. B: back. Stick: move. Triggers: zoom.</div>
      {/if}
      {#if tickerLines.length && game?.stage === 'playing'}
        <ol class="ticker" aria-label="What just happened" aria-live="polite" data-ticker>
          {#each tickerLines as line (line.seq)}
            <li>{#if line.player}{@render seat(line.player)}{/if}<span>{line.text}.</span></li>
          {/each}
        </ol>
      {/if}
      {#if notice}
        {#key notice.id}
          <div class="notice" role="alert" data-notice>
            <TriangleAlert size={16} /> <span>{notice.text}</span>
            <Button variant="ghost" size="icon-sm" aria-label="Dismiss" onclick={dismissNotice}><X /></Button>
          </div>
        {/key}
      {/if}
      {#if choosing && viewer}
        <section class="offer-tickets" aria-label="Choose tickets" bind:clientHeight={offerHeight} data-ticket-offer>
          <div class="eyebrow"><Ticket size={14} /> {opening ? 'Opening tickets' : 'New tickets'}: keep at least {viewer.must_keep} of {offered.length}
            <Button size="sm" class="ml-auto" data-nav data-keep-tickets disabled={keep.length < viewer.must_keep} onclick={() => act({ kind: 'keep_tickets', keep })}>
              {keep.length < viewer.must_keep ? `Tick ${viewer.must_keep - keep.length} more` : `Keep ${plural(keep.length, 'ticket')}`}
            </Button>
          </div>
          <p class="offer-help">Each ticket you keep adds its points if you join its cities by the end and takes the same away if you do not. Longer trips pay more and risk more. Select one to see its way on the map. Nobody else sees which you keep.</p>
          <div class="offer-list">
            {#each offered as t, i (t.id)}
              <div class="offer-card" class:lit={focusTicket === t.id} class:ticked={keep.includes(t.id)} data-suggested={hintKeep.has(t.id)}>
                <button class="tick" role="checkbox" aria-checked={keep.includes(t.id)} aria-label="Keep {t.from_name} to {t.to_name}" data-nav data-tick-ticket={t.id} onclick={() => toggleKeep(t.id)}>
                  {#if keep.includes(t.id)}<SquareCheck size={20} />{:else}<Square size={20} />{/if}
                </button>
                <button class="offer-body" data-nav data-offer-ticket={t.id} onclick={() => showTicket(focusTicket === t.id ? null : t.id)} title="Show on the map">
                  <span class="letter">{i + 1}</span>
                  <span><strong>{t.from_name} to {t.to_name} <b class="plus">+{t.points}</b> <b class="minus">or -{t.points}</b>{#if hintKeep.has(t.id)}<span class="tag">Suggested</span>{/if}</strong><small>{offerWords(t)}</small></span>
                </button>
              </div>
            {/each}
          </div>
        </section>
      {/if}
    </div>
  </div>

  {#if game?.stage === 'playing' || (game?.stage === 'finished' && !resultsOpen)}
    <footer class="dock" class:scores-only={!(viewer?.seated && game.stage === 'playing')} aria-label="Your table">
      <section class="players" aria-label="Players">
        <ul class:roomy={players.length <= 3}>
          {#each players as p (p.id)}
            <li class:current={p.is_active} class:me={p.id === me} data-player={p.id} title="{plural(p.cars, 'car')} left, {plural(p.hand_size, 'card')} in hand, {plural(p.tickets, 'ticket')} held{p.id === me ? '' : ' (hidden)'}, longest line {plural(p.longest, 'car')}">
              {@render seat(p.id)}
              <span class="name">{p.id === me ? 'You' : p.name}{#if p.away}<span class="tag away" title="The practice AI played their last turn. Their clock runs short until they move.">Away</span>{/if}{#if p.choosing}<span class="tag away">Choosing</span>{/if}</span>
              {#if game.longest_line.includes(p.id)}<span class="longest" title="Longest line so far, worth {game.longest_line_bonus} at the end"><Route size={13} /></span>{/if}
              {#if p.rights_left}<span class="piece" title="Holds a running rights piece"><KeyRound size={12} /></span>{/if}
              {#if p.washouts_left}<span class="piece" title="Holds a washout"><Waves size={12} /></span>{/if}
              <span class="cars" class:low={p.cars <= game.last_round_cars + 3} title="Cars left" data-cars>{#if p.cars <= game.last_round_cars + 3}<TriangleAlert size={12} />{:else}<TrainFront size={12} />{/if}{p.cars}</span>
              <span class="tally">{#key p.score}<strong class="score" title={game.stage === 'playing' ? 'Built points. Tickets are settled at the end.' : 'Final score'}>{p.score}</strong>{/key}</span>
              <small class="sub">{plural(p.hand_size, 'card')}, {plural(p.tickets, 'ticket')}{#if p.id !== me && game.stage === 'playing'} <EyeOff size={10} />{/if}</small>
            </li>
          {/each}
        </ul>
        <p class="ends">
          {#if game.stage === 'finished'}The game is over.
          {:else if game.last_round}Last round. {plural(game.last_round.turns_left, 'turn')} left.
          {:else}Ends a round after someone is down to {game.last_round_cars} cars. Fewest now: {leastCars}.{/if}
          {#if game.stage === 'playing'} Scores show built points; tickets are hidden and settled at the end.{/if}
        </p>
      </section>

      {#if viewer?.seated && game.stage === 'playing'}
        <section class="cards" aria-label="Cards">
          <div class="label"><Layers size={12} /> Your cards <span>{plural(handSize, 'card')}</span></div>
          <div class="hand" data-hand>
            {#each hand as item (item.card)}
              <div class="card" title="{item.count} {CARD_LABEL[item.card].toLowerCase()}" data-card={item.card}>{@render shape(item.card, 20)}<b>{item.count}</b><small>{CARD_LABEL[item.card]}</small></div>
            {/each}
            {#if !hand.length}<span class="muted">No cards yet.</span>{/if}
          </div>
          <div class="label" class:act={myTurn && !!viewer.cards_to_take}>{takeLabel}</div>
          <div class="market" data-market>
            {#each game.market as card, slot (slot)}
              <button class="card take" class:suggested={hintSlot === slot} data-nav data-slot={slot} data-card={card} aria-disabled={!myTurn || !viewer.cards_to_take || !viewer.market_open[slot]} aria-label="Take the {CARD_LABEL[card].toLowerCase()} card{card === 'wild' ? ', which is your whole draw' : ''}" onclick={() => takeCard(slot)}>
                {@render shape(card, 20)}<small>{card === 'wild' ? 'Wild: all' : CARD_LABEL[card]}</small>
              </button>
            {/each}
            <button class="card take deck" class:suggested={hintSlot === null} data-nav data-deck aria-disabled={!myTurn || !viewer.cards_to_take || !game.deck_count} aria-label="Take a card from the deck" onclick={() => takeCard(null)}>
              <Layers size={18} /><small>Deck {game.deck_count}</small>
            </button>
          </div>
        </section>

        <section class="tickets" aria-label="Your tickets">
          <div class="label"><Ticket size={12} /> Your tickets <EyeOff size={11} />
            <button class="quiet take-ticket" class:suggested={hint?.text === 'take tickets'} data-nav data-take-ticket aria-disabled={!viewer.can_take_tickets} onclick={takeTickets}><Plus size={13} /> Take tickets</button>
          </div>
          <ul>
            {#each tickets as t (t.id)}
              <li>
                <button class="ticket" class:lit={focusTicket === t.id} class:stranded={!t.done && (t.out_of_reach || !!t.lost)} class:joined={t.done} data-nav data-ticket={t.id} data-lost={t.lost ? 'yes' : undefined} aria-pressed={focusTicket === t.id} title="{stake(t)} Select it to see the way on the map." onclick={() => showTicket(focusTicket === t.id ? null : t.id)}>
                  <span class="letter">{t.letter}</span>
                  <span class="trip"><strong>{t.from_name} to {t.to_name}</strong><small>{ticketProgress(t)}</small>
                    {#if !t.done && !t.lost}<span class="bar" aria-hidden="true">{#each t.path as id (id)}<i class:done={!t.missing.includes(id)}></i>{/each}</span>{/if}
                  </span>
                  <span class="stake">{#if t.done}<b>+{t.points}</b><small class="ok">joined</small>{:else}<b>+{t.points}</b><small data-ticket-cost>or -{t.points}</small>{/if}</span>
                </button>
              </li>
            {/each}
            {#if !tickets.length}<li class="muted">No tickets yet.</li>{/if}
          </ul>
          {#if viewer.projection}
            {@const pr = viewer.projection}
            <p class="stake-line" data-projection>If it ended now: {pr.routes} routes + {pr.tickets_joined} joined{#if pr.tickets_open}{' '}<span class="risk">- {pr.tickets_open} open</span>{/if}{#if pr.longest}{` + ${pr.longest} longest line`}{/if}{' '}= <strong>{pr.total}</strong></p>
          {/if}
        </section>
      {/if}
    </footer>
  {/if}
</div>

<style>
  .hud { position:absolute; inset:0; display:flex; flex-direction:column; font:13px/1.35 system-ui,sans-serif; }
  .stage { position:relative; flex:1; min-height:0; }
  .muted, .status-detail, small { color:#a3b3b0; }
  .row { display:flex; flex-wrap:wrap; align-items:center; gap:8px; }
  h2 { margin:0; font-size:16px; font-weight:650; line-height:1.25; }
  p { margin:0; }
  ul, ol { margin:0; padding:0; list-style:none; }
  small { display:block; font-size:11px; font-weight:400; }
  .eyebrow, .label { display:flex; align-items:center; gap:6px; font-size:11px; font-weight:650; letter-spacing:0.04em; text-transform:uppercase; color:#a3b3b0; }
  .label span { margin-left:auto; text-transform:none; letter-spacing:0; font-weight:500; }
  .label.act { color:#fde68a; }
  .seat { display:inline-grid; place-items:center; flex:none; width:18px; height:18px; border-radius:50%; color:#0b1213; font-size:11px; font-weight:800; line-height:1; vertical-align:middle; }
  .tag { margin-left:6px; padding:1px 6px; border-radius:999px; background:#fde68a; color:#0b1213; font-size:10px; font-weight:700; }
  .pill { display:inline-flex; align-items:center; gap:5px; padding:3px 9px; border-radius:999px; background:#1e2c2e; font-size:12px; }
  .pill.warn { background:#fde68a; color:#0b1213; font-weight:650; }
  .tag.away { background:#334446; color:#d5dedc; }

  .banner { display:flex; align-items:center; justify-content:space-between; gap:10px; padding:6px 10px; background:#0f191b; border-bottom:1px solid #ffffff14; }
  .banner[data-tone='you'] { background:#16321f; border-bottom-color:#4ade8066; }
  .status { display:flex; flex-wrap:wrap; align-items:center; gap:4px 10px; min-width:0; flex:1; }
  .status > div { flex:1 1 230px; }
  .status-title { font-size:16px; font-weight:700; line-height:1.2; }
  .banner[data-tone='you'] .status-title { color:#86efac; }
  .status-detail { font-size:12.5px; }
  .tools { display:flex; align-items:center; flex:none; }
  .zoom-tools { display:contents; }

  .panel { position:absolute; z-index:3; display:flex; flex-direction:column; gap:10px; padding:14px; border-radius:10px; background:#101a1cf7; border:1px solid #ffffff24; box-shadow:0 12px 32px #00000066; }
  .panel p { color:#d5dedc; }
  .panel p.muted { color:#a3b3b0; }
  .lobby, .results { left:50%; top:50%; transform:translate(-50%,-50%); width:min(440px,calc(100% - 20px)); max-height:calc(100% - 16px); overflow:auto; }
  .results { width:min(600px,calc(100% - 20px)); }
  .offer { display:flex; flex-direction:column; gap:8px; padding:10px; border-radius:8px; background:#16321f; border:1px solid #4ade8055; }
  .seats { display:flex; flex-direction:column; gap:6px; }
  .seats li { display:flex; align-items:center; gap:8px; }
  .coach { left:50%; top:8px; transform:translateX(-50%); width:min(430px,calc(100% - 16px)); gap:6px; border-color:#67e8f966; }
  .coach .eyebrow { color:#67e8f9; }
  .nudge, .note { display:flex; gap:6px; align-items:flex-start; padding:7px 9px; border-radius:6px; background:#3b2f12; color:#fde68a !important; }
  .nudge :global(svg) { flex:none; margin-top:2px; }
  .help { right:8px; top:8px; width:min(380px,calc(100% - 16px)); max-height:calc(100% - 16px); overflow:auto; z-index:5; }
  .help ol { display:flex; flex-direction:column; gap:6px; padding-left:18px; list-style:decimal; color:#d5dedc; }
  .controls { display:grid; grid-template-columns:auto 1fr; gap:4px 10px; margin:0; font-size:12px; color:#a3b3b0; }
  .controls dt { font-weight:650; color:#d5dedc; white-space:nowrap; }
  .controls dd { margin:0; }
  .route { width:min(280px,calc(100% - 16px)); z-index:4; gap:8px; padding:12px; }
  .route-head { display:flex; align-items:flex-start; justify-content:space-between; gap:8px; }
  .facts { display:flex; flex-direction:column; gap:4px; color:#d5dedc; }
  .facts li { display:flex; align-items:center; gap:7px; }
  .pay { display:flex; flex-wrap:wrap; gap:6px; }
  .pay button { display:flex; align-items:center; gap:5px; padding:5px 9px; border-radius:6px; border:1px solid #ffffff2e; background:#1a2729; cursor:pointer; }
  .pay button[aria-checked='true'] { border-color:#4ade80; background:#16321f; }
  .feed { position:absolute; left:8px; right:8px; bottom:8px; z-index:3; display:flex; flex-direction:column; align-items:flex-start; gap:6px; pointer-events:none; }
  .feed > * { pointer-events:auto; }
  .offer-tickets { align-self:center; display:flex; flex-direction:column; gap:8px; width:min(580px,100%); padding:10px 12px; border-radius:10px; background:#101a1cf7; border:1px solid #4ade8066; box-shadow:0 12px 32px #00000066; }
  .offer-list { display:flex; gap:8px; flex-wrap:wrap; }
  .offer-card { flex:1 1 230px; display:flex; align-items:center; gap:8px; padding:8px; border-radius:8px; background:#1a2729; border:1px solid #ffffff1f; }
  .offer-card.lit { border-color:#67e8f9; }
  .offer-body { display:flex; align-items:center; gap:8px; flex:1; min-width:0; text-align:left; cursor:pointer; }
  .reopen { position:absolute; left:50%; top:8px; transform:translateX(-50%); z-index:3; }
  table { width:100%; border-collapse:collapse; font-variant-numeric:tabular-nums; }
  th { padding:4px 6px; text-align:right; font-size:11px; font-weight:600; color:#a3b3b0; }
  td { padding:7px 6px; text-align:right; border-top:1px solid #ffffff14; vertical-align:top; }
  th:first-child, td:first-child { text-align:left; }
  tr.winner td { background:#16321f; }
  td strong { font-size:16px; }

  .ticker { display:flex; flex-direction:column; gap:4px; max-width:min(380px,100%); pointer-events:none; }
  .ticker li { display:flex; align-items:flex-start; gap:6px; padding:5px 9px; border-radius:8px; background:#101a1ce6; border:1px solid #ffffff1a; animation:arrive 240ms ease-out; }
  .ticker li:not(:last-child) { opacity:0.72; }
  .ticker li.good { border-color:#4ade80; color:#bbf7d0; }
  .hint { position:absolute; right:8px; top:8px; z-index:2; display:flex; align-items:center; gap:6px; max-width:min(300px,calc(100% - 16px)); padding:6px 10px; border-radius:8px; background:#16321fee; border:1px solid #4ade8077; color:#bbf7d0; text-align:left; cursor:pointer; }
  .notice { align-self:center; display:flex; align-items:center; gap:8px; max-width:100%; padding:8px 8px 8px 12px; border-radius:8px; background:#3b2f12; border:1px solid #fde68a88; color:#fef3c7; box-shadow:0 8px 24px #00000066; animation:arrive 200ms ease-out; }
  .notice :global(svg) { flex:none; }
  .pad-hint { display:flex; align-items:center; gap:6px; padding:3px 8px; border-radius:6px; background:#101a1ccc; font-size:11px; color:#a3b3b0; pointer-events:none; }
  @keyframes arrive { from { opacity:0; transform:translateY(6px); } }

  .dock { display:grid; grid-template-columns:minmax(248px,1.25fr) minmax(321px,1.6fr) minmax(190px,1.25fr); gap:1px; background:#ffffff14; border-top:1px solid #ffffff14; }
  .dock > section { display:flex; flex-direction:column; gap:5px; min-width:0; padding:8px 10px; background:#0f191b; }
  .players ul { display:flex; flex-direction:column; gap:3px; }
  .dock.scores-only { grid-template-columns:minmax(0,1fr); }
  .scores-only .players ul { flex-direction:row; flex-wrap:wrap; gap:6px; }
  .scores-only .players li { flex:0 1 230px; border-color:#ffffff1f; }
  .players li { display:flex; align-items:center; gap:6px; padding:3px 6px; border-radius:6px; border:1px solid transparent; }
  .players li.current { background:#1e2c2e; border-color:#ffffff2e; }
  .players li.me.current { background:#16321f; border-color:#4ade8066; }
  .name { flex:1; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  .players li { flex-wrap:wrap; }
  .sub { display:none; flex-basis:100%; padding-left:24px; margin-top:-2px; }
  .roomy .sub { display:block; }
  .roomy .brief { display:none; }
  .cars { display:inline-flex; align-items:center; gap:3px; color:#a3b3b0; font-variant-numeric:tabular-nums; }
  .cars.low { color:#fde68a; font-weight:650; }
  .longest { color:#67e8f9; display:inline-flex; }
  .score { min-width:24px; text-align:right; font-size:15px; font-variant-numeric:tabular-nums; animation:bump 500ms ease-out; }
  @keyframes bump { 0% { transform:scale(1.5); color:#86efac; } }
  .ends { font-size:11px; color:#a3b3b0; }
  .stake-line { font-size:11px; color:#a3b3b0; }
  .stake-line .risk { font-weight:650; }
  .take-ticket { margin-left:auto; text-transform:none; letter-spacing:0; white-space:nowrap; }
  .quiet { display:inline-flex; align-items:center; gap:5px; align-self:flex-start; padding:3px 8px; border-radius:6px; border:1px solid #ffffff24; color:#d5dedc; font-size:12px; cursor:pointer; }
  .quiet[aria-disabled='true'] { opacity:0.5; }
  .quiet.suggested, .card.suggested { border-color:#4ade80; box-shadow:0 0 0 2px #4ade8055; }

  .hand, .market { display:flex; flex-wrap:wrap; gap:5px; align-items:stretch; }
  .card { display:flex; flex-direction:column; align-items:center; justify-content:center; gap:1px; min-width:46px; padding:4px 6px; border-radius:7px; background:#1a2729; border:1px solid #ffffff1f; position:relative; }
  .hand .card { flex-direction:row; gap:5px; }
  .hand .card small { display:none; }
  .card b { font-size:16px; font-variant-numeric:tabular-nums; }
  .card small { font-size:10px; color:#c3cfcc; white-space:nowrap; }
  .take { cursor:pointer; min-height:44px; width:46px; min-width:0; padding:4px 2px; }
  .take[aria-disabled='true'] { opacity:0.45; cursor:default; }
  .take:not([aria-disabled='true']) { border-color:#ffffff66; background:#223336; }
  .take:not([aria-disabled='true']):hover { background:#2b4145; }

  .tickets ul { display:flex; flex-direction:column; gap:4px; }
  .ticket { display:flex; align-items:center; gap:8px; width:100%; padding:3px 7px; border-radius:7px; background:#1a2729; border:1px solid #ffffff1f; text-align:left; cursor:pointer; }
  .ticket.lit { border-color:#67e8f9; background:#12303a; }
  .ticket b { font-size:14px; color:#fde68a; }
  .stake { display:flex; flex-direction:column; align-items:flex-end; line-height:1.1; }
  .stake small, .risk { color:#fca5a5; font-size:11px; font-style:normal; white-space:nowrap; }
  .label .risk { text-transform:none; letter-spacing:0; font-weight:600; }
  .ticket.stranded { border-color:#fca5a588; }
  .ticket.stranded .trip small { color:#fca5a5; }
  .tally { display:flex; flex-direction:column; align-items:flex-end; line-height:1.1; }
  td.lost { color:#fca5a5; }
  .trip { flex:1; min-width:0; }
  .trip strong, .offer-body strong { display:block; font-weight:600; line-height:1.2; }
  .letter { display:inline-grid; place-items:center; flex:none; width:20px; height:20px; border-radius:5px; background:#e2e8f0; color:#0b1213; font-size:12px; font-weight:800; }
  .ticket.lit .letter, .offer-card.lit .letter { background:#67e8f9; }
  .bar { display:flex; gap:2px; margin-top:3px; }
  .bar i { flex:1; height:4px; border-radius:2px; background:#ffffff2b; }
  .bar i.done { background:#4ade80; }

  .closed-note { position:absolute; left:8px; top:8px; z-index:2; padding:4px 9px; border-radius:6px; background:#101a1ccc; border:1px solid #ffffff1f; color:#a3b3b0; font-size:11.5px; pointer-events:none; }
  .washed { display:flex; gap:6px; align-items:flex-start; padding:7px 9px; border-radius:6px; background:#12303a; color:#a5f3fc; }
  .washed :global(svg) { flex:none; margin-top:2px; }
  .wash-row { display:flex; flex-direction:column; gap:4px; padding-top:6px; border-top:1px solid #ffffff14; }
  .piece { display:inline-flex; color:#a5f3fc; }
  .reveal { display:grid; grid-template-columns:repeat(auto-fill,minmax(170px,1fr)); gap:8px; }
  .reveal-player { padding:6px 8px; border-radius:8px; background:#1a2729; }
  .reveal-name { display:flex; align-items:center; gap:6px; font-weight:650; margin-bottom:4px; }
  .reveal li { display:flex; align-items:center; gap:5px; font-size:12px; color:#fca5a5; }
  .reveal li.done { color:#bbf7d0; }
  .reveal li b { margin-left:auto; font-variant-numeric:tabular-nums; }
  .offer-help { font-size:12px; color:#c3cfcc; }
  .tick { display:grid; place-items:center; flex:none; width:44px; height:44px; border-radius:8px; color:#d5dedc; cursor:pointer; }
  .tick[aria-checked='true'] { color:#4ade80; }
  .offer-card.ticked { border-color:#4ade80; background:#16321f; }
  .plus { color:#fde68a; }
  .minus { color:#fca5a5; font-weight:600; }
  .ticket.joined { border-color:#4ade8066; }
  .ok { color:#86efac !important; }
  .ticket[data-lost] .trip small { white-space:normal; }

  button:focus-visible { outline:2px solid #fbbf24; outline-offset:2px; }

  @container (max-width: 700px) {
    .banner { padding:5px 8px; }
    .status { flex-wrap:wrap; row-gap:3px; }
    .status-title { font-size:14px; }
    .status-detail { font-size:12px; }
    .zoom-tools { display:none; }
    .dock { grid-template-columns:minmax(0,1fr); max-height:58%; overflow:auto; }
    .market { flex-wrap:nowrap; }
    .dock > section { padding:6px 8px; }
    .players { order:1; }
    .tickets { order:2; }
    .cards { order:3; }
    .players ul { flex-direction:row; overflow-x:auto; gap:5px; }
    .players li { flex:none; max-width:170px; border-color:#ffffff1f; }
    .roomy .sub { display:none; }
    .roomy .brief { display:block; }
    .ends { display:none; }
    .tickets ul { flex-direction:row; overflow-x:auto; }
    .tickets li { flex:none; width:min(250px,78%); }
    .cards .label:first-child { display:none; }
    .take { width:auto; flex:1 1 0; max-width:64px; }
    .ticker { font-size:12px; }
  }
  @container (max-height: 520px) {
    .ends { display:none; }
    .ticker li:not(:last-child) { display:none; }
    .dock > section { padding:5px 8px; gap:3px; }
    .take { min-height:38px; }
  }
</style>
