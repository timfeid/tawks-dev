<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import type { HeistGame } from '../../heist/heistGame';
  import { drawMap, type Frame } from '../../heist/mapdraw';
  import { heistKeys, keyOf } from '../../lib/controls.svelte';
  import type { DriveConnection } from '../../lib/net.svelte';
  import type { HeistView } from '../../heist/protocol';

  let { conn, view, game, size, onopen }: { conn: DriveConnection; view: HeistView; game: HeistGame; size: number; onopen: () => void } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let north = $state<HTMLElement>();
  let range = 160;
  let raf = 0;
  let last = performance.now();

  /** The view widens with speed, so a fast car sees the turn coming. */
  function wanted() {
    return 150 + Math.min(44, Math.abs(game.hud.speed)) * 7;
  }

  function frame(now: number) {
    raf = requestAnimationFrame(frame);
    const dt = Math.min(0.1, (now - last) / 1000);
    last = now;
    const c = canvas;
    if (!c) return;
    const dpr = Math.min(2, devicePixelRatio || 1);
    const px = Math.round(size * dpr);
    if (c.width !== px) {
      c.width = px;
      c.height = px;
    }
    range += (wanted() - range) * Math.min(1, dt * 1.5);
    const ctx = c.getContext('2d')!;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const me = game.hud;
    const f: Frame = { cx: me.x, cz: me.z, scale: size / 2 / range, rot: -me.h, w: size, h: size };
    ctx.save();
    ctx.beginPath();
    ctx.arc(size / 2, size / 2, size / 2, 0, Math.PI * 2);
    ctx.clip();
    drawMap(ctx, f, {
      game,
      view,
      world: conn.heistWorld,
      me: { id: conn.me, x: me.x, z: me.z, h: me.h },
      route: game.nav.ahead(me.x, me.z),
      target: game.nav.target,
      waypoint: game.nav.waypoint,
      time: now / 1000,
      mini: true,
    });
    ctx.restore();
    if (north) {
      const r = size / 2 + 1;
      north.style.transform = `translate(${Math.sin(-me.h) * r}px, ${-Math.cos(-me.h) * r}px) translate(-50%, -50%)`;
    }
  }

  onMount(() => {
    raf = requestAnimationFrame(frame);
  });
  onDestroy(() => cancelAnimationFrame(raf));
</script>

<button class="minimap" style:width="{size}px" style:height="{size}px" onclick={onopen} aria-label="Open the map ({keyOf(heistKeys, 'map')})">
  <canvas bind:this={canvas} style:width="{size}px" style:height="{size}px"></canvas>
  <b class="north" bind:this={north}>N</b>
</button>

<style>
  .minimap {
    position: relative;
    padding: 0;
    border: 2px solid rgba(214, 224, 236, 0.28);
    border-radius: 50%;
    background: #0a0f16;
    box-shadow:
      0 0 0 3px rgba(5, 8, 12, 0.7),
      0 10px 30px rgba(0, 0, 0, 0.45);
  }
  canvas {
    display: block;
    border-radius: 50%;
  }
  .north {
    position: absolute;
    left: 50%;
    top: 50%;
    pointer-events: none;
    padding: 0 5px;
    border-radius: 5px;
    background: #05080c;
    border: 1px solid var(--signal);
    color: var(--signal);
    font-family: var(--font-sign);
    font-size: 11px;
    line-height: 15px;
  }
</style>
