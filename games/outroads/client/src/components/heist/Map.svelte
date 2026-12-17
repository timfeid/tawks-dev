<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { Crosshair, Minus, Plus, X } from '@lucide/svelte';
  import type { HeistGame } from '../../heist/heistGame';
  import { drawMap, MAP_COLOURS, unproject, type Frame } from '../../heist/mapdraw';
  import type { DriveConnection } from '../../lib/net.svelte';
  import type { HeistView, PingKind } from '../../heist/protocol';

  let { conn, view, game, onclose }: { conn: DriveConnection; view: HeistView; game: HeistGame; onclose: () => void } = $props();

  type Tool = 'waypoint' | PingKind;
  let canvas = $state<HTMLCanvasElement>();
  let range = $state(900);
  let centre = $state<{ x: number; z: number } | null>(null);
  let tool = $state<Tool>('waypoint');
  let hasWaypoint = $state(!!game.nav.waypoint);
  let raf = 0;
  const role = $derived(view.me?.role);
  const tools = $derived<[Tool, string][]>(
    role === 'cop'
      ? [
          ['waypoint', 'Waypoint'],
          ['radio', 'Radio a spot'],
        ]
      : [
          ['waypoint', 'Waypoint'],
          ['mark', 'Mark'],
          ['pickup', 'Pick up'],
          ['danger', 'Danger'],
        ],
  );
  const legend = $derived(
    [
      ['You', MAP_COLOURS.me],
      ['Route', MAP_COLOURS.route],
      ['Waypoint', MAP_COLOURS.waypoint],
      ['Port gate', MAP_COLOURS.gate],
      role === 'thief' ? ['Contract area', MAP_COLOURS.area] : null,
      role === 'thief' ? ['Crew', MAP_COLOURS.crew] : ['Units', MAP_COLOURS.police],
      role === 'thief' ? ['Police', MAP_COLOURS.police] : null,
      ['Plate reader', MAP_COLOURS.reader],
      ['Search area', MAP_COLOURS.search],
    ].filter((x): x is string[] => !!x),
  );

  let frame: Frame = { cx: 0, cz: 0, scale: 1, rot: 0, w: 1, h: 1 };
  const pointers = new Map<number, { x: number; y: number }>();
  let dragged = 0;
  let pinch = 0;

  function draw(now: number) {
    raf = requestAnimationFrame(draw);
    const c = canvas;
    if (!c) return;
    const rect = c.getBoundingClientRect();
    const dpr = Math.min(2, devicePixelRatio || 1);
    if (c.width !== Math.round(rect.width * dpr) || c.height !== Math.round(rect.height * dpr)) {
      c.width = Math.round(rect.width * dpr);
      c.height = Math.round(rect.height * dpr);
    }
    const ctx = c.getContext('2d')!;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const me = game.hud;
    const at = centre ?? { x: me.x, z: me.z };
    frame = { cx: at.x, cz: at.z, scale: Math.min(rect.width, rect.height) / 2 / range, rot: 0, w: rect.width, h: rect.height };
    drawMap(ctx, frame, {
      game,
      view,
      world: conn.heistWorld,
      me: { id: conn.me, x: me.x, z: me.z, h: me.h },
      route: game.nav.ahead(me.x, me.z),
      target: game.nav.target,
      waypoint: game.nav.waypoint,
      time: now / 1000,
      mini: false,
    });
  }

  function zoom(k: number) {
    range = Math.max(150, Math.min(12000, range * k));
  }

  function down(e: PointerEvent) {
    canvas?.setPointerCapture(e.pointerId);
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    dragged = 0;
    if (pointers.size === 2) {
      const [a, b] = [...pointers.values()];
      pinch = Math.hypot(a.x - b.x, a.y - b.y);
    }
  }

  function move(e: PointerEvent) {
    const p = pointers.get(e.pointerId);
    if (!p) return;
    const dx = e.clientX - p.x;
    const dy = e.clientY - p.y;
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pointers.size === 2) {
      const [a, b] = [...pointers.values()];
      const d = Math.hypot(a.x - b.x, a.y - b.y);
      if (pinch > 0 && d > 0) zoom(pinch / d);
      pinch = d;
      dragged += 99;
      return;
    }
    dragged += Math.abs(dx) + Math.abs(dy);
    const at = centre ?? { x: game.hud.x, z: game.hud.z };
    centre = { x: at.x - dx / frame.scale, z: at.z - dy / frame.scale };
  }

  function up(e: PointerEvent) {
    const wasTap = pointers.size === 1 && dragged < 6;
    pointers.delete(e.pointerId);
    if (!wasTap || !canvas) return;
    const rect = canvas.getBoundingClientRect();
    const [x, z] = unproject(frame, e.clientX - rect.left, e.clientY - rect.top);
    if (tool === 'waypoint') {
      const w = game.nav.waypoint;
      if (w && Math.hypot(w.x - x, w.z - z) < 12 / frame.scale) game.nav.clearWaypoint();
      else game.nav.setWaypoint(x, z);
      hasWaypoint = !!game.nav.waypoint;
    } else if (tool === 'radio') conn.heistSend({ op: 'ping', kind: 'radio', x, z, text: 'Check here' });
    else conn.heistSend({ op: 'ping', kind: tool, x, z, text: tool === 'pickup' ? 'Pick up here' : tool === 'danger' ? 'Cops here' : 'Here' });
  }

  function wheel(e: WheelEvent) {
    e.preventDefault();
    zoom(e.deltaY > 0 ? 1.15 : 1 / 1.15);
  }

  onMount(() => {
    raf = requestAnimationFrame(draw);
  });
  onDestroy(() => cancelAnimationFrame(raf));
</script>

<div class="backdrop">
  <section class="panel map">
    <header>
      <strong>{role === 'cop' ? 'Dispatch map' : 'Crew map'}</strong>
      <div class="tools">
        {#each tools as [k, label]}
          <button class="ghost tiny" class:on={tool === k} onclick={() => (tool = k)}>{label}</button>
        {/each}
        {#if hasWaypoint}<button class="ghost tiny" onclick={() => (game.nav.clearWaypoint(), (hasWaypoint = false))}>Clear waypoint</button>{/if}
      </div>
      <button class="chip icon close" aria-label="Close the map" onclick={onclose}><X size={16} /></button>
    </header>
    <div class="stage">
      <canvas bind:this={canvas} onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={(e) => pointers.delete(e.pointerId)} onwheel={wheel}></canvas>
      <div class="zoom">
        <button class="chip icon" aria-label="Zoom in" onclick={() => zoom(1 / 1.5)}><Plus size={16} /></button>
        <button class="chip icon" aria-label="Zoom out" onclick={() => zoom(1.5)}><Minus size={16} /></button>
        <button class="chip icon" aria-label="Back to me" onclick={() => (centre = null)}><Crosshair size={16} /></button>
      </div>
      <ul class="legend">
        {#each legend as [label, colour]}<li><i style:background={colour}></i>{label}</li>{/each}
      </ul>
    </div>
    <p>{tool === 'waypoint' ? 'Tap to set a waypoint. The route follows it. Tap it again to clear.' : role === 'cop' ? 'Tap to radio a spot to other units.' : 'Tap to ping a spot for the crew.'} Drag to pan, scroll or pinch to zoom.</p>
  </section>
</div>

<style>
  .backdrop {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    padding: 16px;
    background: rgba(5, 8, 14, 0.55);
    z-index: 15;
  }
  .map {
    width: min(980px, 100%);
    height: min(720px, calc(100dvh - 32px));
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  header strong {
    font-family: var(--font-sign);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    font-size: 18px;
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .close {
    margin-left: auto;
  }
  .tiny {
    height: 28px;
    font-size: 12px;
    padding: 0 8px;
  }
  .tiny.on {
    border-color: var(--signal);
    color: var(--signal);
  }
  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  canvas {
    width: 100%;
    height: 100%;
    display: block;
    border-radius: var(--radius-small);
    cursor: crosshair;
    touch-action: none;
  }
  .zoom {
    position: absolute;
    right: 10px;
    top: 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .legend {
    position: absolute;
    left: 10px;
    bottom: 10px;
    margin: 0;
    padding: 8px 10px;
    list-style: none;
    display: grid;
    grid-template-columns: repeat(2, auto);
    gap: 4px 14px;
    border-radius: var(--radius-small);
    background: rgba(5, 8, 12, 0.82);
    border: 1px solid var(--line);
    font-size: 12px;
    color: var(--text-dim);
    pointer-events: none;
  }
  .legend i {
    display: inline-block;
    width: 9px;
    height: 9px;
    margin-right: 6px;
    border-radius: 2px;
  }
  p {
    margin: 0;
    font-size: 12px;
    color: var(--text-faint);
  }
  @media (max-width: 640px) {
    .backdrop {
      padding: 8px;
    }
    .map {
      height: calc(100dvh - 16px);
    }
    .legend {
      grid-template-columns: repeat(3, auto);
      font-size: 11px;
    }
  }
</style>
