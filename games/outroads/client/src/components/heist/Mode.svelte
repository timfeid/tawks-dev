<script lang="ts">
  import { onDestroy } from 'svelte';
  import { openControls } from '@tawks/activity-sdk/controls';
  import { CircleHelp, Keyboard, Map as MapIcon, RotateCcw, Volume2, VolumeX } from '@lucide/svelte';
  import TouchControls from '../TouchControls.svelte';
  import { HeistGame, type HeistHud } from '../../heist/heistGame';
  import { verdict } from '../../heist/verdict';
  import { HEIST_SHEET, heistKeys, keyOf } from '../../lib/controls.svelte';
  import type { Press } from '../../lib/input';
  import type { DriveConnection } from '../../lib/net.svelte';
  import Hud from './Hud.svelte';
  import Hints from './Hints.svelte';
  import Map from './Map.svelte';
  import Minimap from './Minimap.svelte';
  import Results from './Results.svelte';
  import Setup from './Setup.svelte';
  import Take from './Take.svelte';

  let { conn, units, touch }: { conn: DriveConnection; units: 'mph' | 'kmh'; touch: boolean } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let labels = $state<HTMLDivElement>();
  let game = $state<HeistGame | null>(null);
  let hud = $state<HeistHud | null>(null);
  let mapOpen = $state(false);
  let respawnOpen = $state(false);
  let muted = $state(false);
  let notices = $state<{ id: number; text: string }[]>([]);
  let noticeId = 0;
  let showResults = $state(false);

  const view = $derived(conn.heist);
  const phase = $derived(view?.phase.phase);
  const role = $derived(view?.me?.role ?? null);
  let narrow = $state(matchMedia('(max-width: 640px)').matches);
  let hintsFor = $state<string | null>(null);
  const seenHints = new Set<string>();

  function hintsSeen(r: string): boolean {
    try {
      return seenHints.has(r) || localStorage.getItem(`outroads.hints.${r}`) === '1';
    } catch {
      return seenHints.has(r);
    }
  }

  function closeHints() {
    if (hintsFor) {
      seenHints.add(hintsFor);
      try {
        localStorage.setItem(`outroads.hints.${hintsFor}`, '1');
      } catch {
        // Activity frames have no origin, so storage can refuse; the in-memory set covers this session.
      }
    }
    hintsFor = null;
  }

  $effect(() => {
    if (phase === 'running' && role && !view?.me?.arrested && !hintsSeen(role)) hintsFor = role;
  });

  $effect(() => {
    const m = matchMedia('(max-width: 640px)');
    const on = () => (narrow = m.matches);
    m.addEventListener('change', on);
    return () => m.removeEventListener('change', on);
  });

  /** The town or district the player is in, for the label under the minimap. */
  const district = $derived.by(() => {
    if (!hud) return '';
    const towns = conn.heistWorld?.towns ?? [];
    const near = towns.map((t) => ({ t, d: Math.hypot(t.x - hud!.x, t.z - hud!.z) / t.r })).sort((a, b) => a.d - b.d)[0];
    if (near && near.d < 1.2) return near.t.name;
    if (view && Math.hypot(view.gate.x - hud.x, view.gate.z - hud.z) < 1600) return 'Port Newark';
    return '';
  });

  $effect(() => {
    if (!canvas || !labels || game) return;
    const g = new HeistGame(canvas, labels, conn);
    g.onHud = (h) => (hud = h);
    g.onPress = (p) => {
      if (p === 'map') mapOpen = !mapOpen;
      if (p === 'respawn' && conn.heist?.respawn) respawnOpen = !respawnOpen;
    };
    g.onNotice = (text) => {
      const id = ++noticeId;
      notices = [...notices.slice(-3), { id, text }];
      setTimeout(() => (notices = notices.filter((n) => n.id !== id)), 6000);
    };
    game = g;
    (window as unknown as { __heist: unknown }).__heist = { game: g, conn };
  });

  $effect(() => {
    if (game && view) game.sync(view);
  });

  $effect(() => {
    if (game) {
      game.sound.muted = muted;
      game.sirens.muted = muted;
    }
  });

  const outcome = $derived(view?.phase.phase === 'ended' ? view.phase.results.outcome : null);
  const told = $derived(view?.phase.phase === 'ended' ? verdict(view.phase.results, role, view.settings.minutes) : null);
  const playing = $derived(!!role && !view?.me?.arrested);

  const press = (p: Press) => game?.input.presses.push(p);

  function showControls() {
    openControls({
      note: 'The same keys drive the car and walk you around.',
      device: touch ? 'touch' : 'keyboard',
      bindings: heistKeys,
      actions: HEIST_SHEET,
    });
  }
  let running = $state(false);
  let crouching = $state(false);

  function pace(run: boolean, crouch: boolean) {
    running = run;
    crouching = crouch;
    if (game) Object.assign(game.input.touch, { run, crouch });
  }

  $effect(() => {
    if (hud?.mode !== 'foot' && (running || crouching)) pace(false, false);
  });

  $effect(() => {
    if (outcome) {
      const t = setTimeout(() => (showResults = true), outcome === 'delivered' ? 4500 : 2600);
      return () => clearTimeout(t);
    }
    showResults = false;
    if (game) game.cinematic = null;
  });

  onDestroy(() => game?.dispose());
</script>

<div class="mode">
  <canvas bind:this={canvas} class="view"></canvas>
  <div class="labels" bind:this={labels}></div>
  {#if view}
    {#if phase === 'setup' || phase === 'loading'}
      <Setup {conn} {view} />
    {:else if phase === 'running' && hud}
      <Hud {conn} {view} {hud} {units} {touch} onpress={press} />
      <Take {conn} {view} />
      <div class="corner">
        {#if game}<Minimap {conn} {view} {game} size={narrow ? 116 : 176} onopen={() => (mapOpen = true)} />{/if}
        {#if hud.street || district}
          <div class="where">
            {#if hud.street}<strong>{hud.street}</strong>{/if}
            {#if district}<span>{district}</span>{/if}
          </div>
        {/if}
        <div class="buttons">
          <button class="chip icon" onclick={() => (mapOpen = !mapOpen)} aria-label="Map ({keyOf(heistKeys, 'map')})"><MapIcon size={18} /></button>
          <button class="chip icon" onclick={() => (muted = !muted)} aria-label={muted ? 'Sound on' : 'Sound off'}>{#if muted}<VolumeX size={18} />{:else}<Volume2 size={18} />{/if}</button>
          {#if role}<button class="chip icon" onclick={() => (hintsFor = role)} aria-label="How to play"><CircleHelp size={18} /></button>{/if}
          <button class="chip icon" onclick={showControls} aria-label="Controls"><Keyboard size={18} /></button>
          {#if view.respawn}<button class="chip icon" onclick={() => (respawnOpen = !respawnOpen)} aria-label="Back on the road ({keyOf(heistKeys, 'respawn')})"><RotateCcw size={18} /></button>{/if}
        </div>
      </div>
      {#if hintsFor && role}<Hints {role} {touch} route={view.settings.route !== false} onclose={closeHints} />{/if}
      {#if respawnOpen && view.respawn}
        <section class="panel respawn" aria-label="Back on the road">
          <h2>Back on the road</h2>
          <p>Puts the stopped car on the nearest road, facing the way you are headed.</p>
          {#if view.respawn.costs}<p class="cost">Costs {view.respawn.seconds} seconds off the clock and {view.respawn.heat} heat. Not while police are within {view.respawn.clear} m or after you.</p>{/if}
          {#if view.respawn.blocked}<p class="blocked">{view.respawn.blocked}</p>{/if}
          <div class="row">
            <button class="primary" disabled={!!view.respawn.blocked} onclick={() => { conn.heistSend({ op: 'respawn' }); respawnOpen = false; }}>Put it back</button>
            <button class="ghost" onclick={() => (respawnOpen = false)}>Cancel</button>
          </div>
        </section>
      {/if}
      {#if view.me?.arrested}<div class="center panel message">You were arrested. Watch the rest of the run.</div>{/if}
      {#if !role}<div class="center panel message">You are watching this run. Pick a side before the next one starts.</div>{/if}
      {#if mapOpen && game}<Map {conn} {view} {game} onclose={() => (mapOpen = false)} />{/if}
      {#if touch && game && playing}
        {#if hud.mode !== 'ride'}<TouchControls input={game.input} onhonk={() => press('honk')} />{/if}
        <div class="thumb">
          {#if hud.mode === 'foot'}
            <button class="chip" class:on={hud.torch} onclick={() => press('torch')}>{role === 'cop' ? 'Flashlight' : 'Torch'}</button>
            <button class="chip" class:on={running} onclick={() => pace(!running, false)}>Run</button>
            {#if role === 'thief'}<button class="chip" class:on={crouching} onclick={() => pace(false, !crouching)}>Crouch</button>{/if}
          {/if}
          <button class="chip" onclick={() => press('interact')}>Use</button>
        </div>
      {/if}
    {:else if phase === 'ended' && view.phase.phase === 'ended'}
      {#if showResults}
        <Results {conn} {view} results={view.phase.results} />
      {:else if told}
        <div class="verdict" class:won={told.won === true} class:lost={told.won === false} aria-live="assertive">
          <strong>{told.title}</strong>
          {#if told.side}<span>{told.side}</span>{/if}
        </div>
      {/if}
    {/if}
  {/if}
  <div class="notices">
    {#each notices as n (n.id)}<div class="panel notice">{n.text}</div>{/each}
  </div>
  <footer class="credits" class:raised={touch && phase === 'running'}>© OpenStreetMap contributors, OpenFreeMap, © OpenMapTiles, terrain: Mapzen, USGS 3DEP, SRTM, GMTED2010 and others</footer>
</div>

<style>
  .mode {
    position: absolute;
    inset: 0;
  }
  .view {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
    touch-action: none;
  }
  .labels {
    position: absolute;
    inset: 0;
    pointer-events: none;
    overflow: hidden;
  }
  .corner {
    position: absolute;
    right: 16px;
    top: calc(14px + env(safe-area-inset-top));
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    z-index: 6;
    width: 176px;
  }
  .buttons {
    display: flex;
    gap: 6px;
  }
  .where {
    max-width: 100%;
    padding: 3px 10px;
    border-radius: 8px;
    background: rgba(5, 8, 12, 0.8);
    border: 1px solid var(--line);
    text-align: center;
    line-height: 1.2;
    pointer-events: none;
  }
  .where strong,
  .where span {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .where strong {
    font-size: 13px;
  }
  .where span {
    font-family: var(--font-sign);
    font-size: 11px;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--signal);
  }
  .respawn {
    position: absolute;
    left: 50%;
    top: 34%;
    transform: translateX(-50%);
    width: min(340px, calc(100% - 32px));
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 10;
  }
  .respawn h2 {
    margin: 0;
    font-family: var(--font-sign);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .respawn p {
    margin: 0;
    font-size: 14px;
    color: var(--text-dim);
  }
  .respawn .cost {
    color: var(--signal);
  }
  .respawn .blocked {
    color: #ff7a5a;
    font-weight: 700;
  }
  .respawn .row {
    display: flex;
    gap: 8px;
  }
  .respawn button:disabled {
    opacity: 0.45;
  }
  .thumb {
    position: absolute;
    right: 16px;
    bottom: calc(150px + env(safe-area-inset-bottom));
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 6px;
    z-index: 7;
  }
  .verdict {
    position: absolute;
    left: 50%;
    top: 22%;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    padding: 12px 28px;
    max-width: calc(100% - 32px);
    border-radius: var(--radius);
    background: rgba(5, 8, 12, 0.84);
    border: 1px solid var(--line-strong);
    text-align: center;
    z-index: 20;
    pointer-events: none;
  }
  .verdict strong {
    font-family: var(--font-sign);
    font-size: 40px;
    line-height: 1.1;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .verdict span {
    font-weight: 700;
    color: var(--text-dim);
  }
  .verdict.won {
    border-color: var(--go);
  }
  .verdict.won strong {
    color: var(--go);
  }
  .verdict.lost {
    border-color: #ff7a5a;
  }
  .verdict.lost strong {
    color: #ff7a5a;
  }
  .center {
    position: absolute;
    left: 50%;
    top: 40%;
    transform: translate(-50%, -50%);
    padding: 14px 18px;
    z-index: 6;
  }
  .notices {
    position: absolute;
    top: calc(300px + env(safe-area-inset-top));
    right: 16px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: min(320px, calc(100% - 32px));
    z-index: 12;
    pointer-events: none;
  }
  .notice {
    padding: 8px 12px;
    font-size: 14px;
  }
  .credits {
    position: absolute;
    right: 8px;
    bottom: 4px;
    font-size: 10.5px;
    color: rgba(238, 242, 246, 0.6);
    pointer-events: none;
    z-index: 3;
  }
  /* Touch pedals fill the bottom edge, so the credits sit in the free top left corner instead. */
  .credits.raised {
    right: auto;
    bottom: auto;
    left: 12px;
    top: calc(6px + env(safe-area-inset-top));
    max-width: calc(100% - 150px);
    line-height: 1.25;
  }
  @media (max-width: 640px) {
    .corner {
      right: 10px;
      width: 116px;
      gap: 6px;
    }
    .buttons :global(.chip.icon) {
      width: 34px;
      height: 34px;
    }
    .notices {
      top: auto;
      right: auto;
      left: 12px;
      bottom: calc(200px + env(safe-area-inset-bottom));
      width: min(260px, calc(100% - 150px));
    }
  }
</style>
