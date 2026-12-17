/**
 * Draws Port Run's map, for the corner minimap (turning with the player) and
 * the full map (north up, panned and zoomed). One look for both: dark ground,
 * roads by class, the route in bright cyan, areas as soft rings.
 */

import type { HeistGame } from './heistGame';
import type { Pt } from './nav';
import type { Target } from './objective';
import type { HeistView, HeistWorld, PingKind } from './protocol';

export type Frame = { cx: number; cz: number; scale: number; rot: number; w: number; h: number };

export const MAP_COLOURS = {
  ground: '#0a0f16',
  side: '#2c3747',
  main: '#56657c',
  highway: '#9fb1c8',
  route: '#38d5ff',
  routeCase: '#04222e',
  area: '#ffb547',
  gate: '#ffb547',
  waypoint: '#c792ff',
  me: '#ffffff',
  crew: '#3fd08f',
  stolen: '#ffb547',
  police: '#4d8dff',
  policeHot: '#ff4a3d',
  reader: '#ff7a2a',
  search: '#ff4a3d',
  label: 'rgba(214, 224, 236, 0.55)',
};

const PING: Record<PingKind, string> = { mark: '#ffffff', pickup: '#3fd08f', danger: '#ff5b4a', radio: '#4d8dff', witness: '#ffd24a', reader: '#ff7a2a', report: '#ff3b3b', flagged: '#ffd24a', seen: '#ff3b3b', alarm: '#ffb547' };
const COP_SIGHT = 90;
const COP_CONE = 0.6;
/** Matches how far the server lets either side see the other's cars outside a chase. */
const SEEN_WITHIN = 650;

export function project(f: Frame, x: number, z: number): Pt {
  const dx = (x - f.cx) * f.scale;
  const dz = (z - f.cz) * f.scale;
  const c = Math.cos(f.rot);
  const s = Math.sin(f.rot);
  return [f.w / 2 + dx * c - dz * s, f.h / 2 + dx * s + dz * c];
}

export function unproject(f: Frame, sx: number, sy: number): Pt {
  const dx = sx - f.w / 2;
  const dy = sy - f.h / 2;
  const c = Math.cos(-f.rot);
  const s = Math.sin(-f.rot);
  return [f.cx + (dx * c - dy * s) / f.scale, f.cz + (dx * s + dy * c) / f.scale];
}

export type Scene = {
  game: HeistGame;
  view: HeistView;
  world: HeistWorld | null;
  me: { id: string | null; x: number; z: number; h: number };
  route: { line: Pt[]; complete: boolean } | null;
  target: Target | null;
  waypoint: Target | null;
  time: number;
  mini: boolean;
};

export function drawMap(ctx: CanvasRenderingContext2D, f: Frame, sc: Scene) {
  const { view, game } = sc;
  const role = view.me?.role ?? null;
  const reach = Math.hypot(f.w, f.h) / 2 / f.scale;
  ctx.fillStyle = MAP_COLOURS.ground;
  ctx.fillRect(0, 0, f.w, f.h);
  roads(ctx, f, game, reach);
  if (!sc.mini) towns(ctx, f, sc.world);
  areas(ctx, f, sc, role);
  route(ctx, f, sc.route);
  readers(ctx, f, sc.world);
  pings(ctx, f, view, role);
  gate(ctx, f, view);
  vehicles(ctx, f, sc, role);
  if (sc.waypoint) pin(ctx, f, sc.waypoint.x, sc.waypoint.z, MAP_COLOURS.waypoint);
  arrow(ctx, ...project(f, sc.me.x, sc.me.z), sc.me.h + f.rot, 9, MAP_COLOURS.me);
}

function roads(ctx: CanvasRenderingContext2D, f: Frame, game: HeistGame, reach: number) {
  const classes: { colour: string; width: number; segs: number[] }[] = [
    { colour: MAP_COLOURS.side, width: 1.6, segs: [] },
    { colour: MAP_COLOURS.main, width: 2.8, segs: [] },
    { colour: MAP_COLOURS.highway, width: 4, segs: [] },
  ];
  game.world.index.forEachRoad(f.cx, f.cz, reach, (s, o, half) => {
    const k = half >= 6.4 ? 2 : half >= 4.4 ? 1 : 0;
    classes[k].segs.push(s[o], s[o + 1], s[o + 2], s[o + 3]);
  });
  ctx.lineCap = 'round';
  const zoom = Math.max(0.6, Math.min(2.2, f.scale * 6));
  for (const c of classes) {
    ctx.strokeStyle = c.colour;
    ctx.lineWidth = c.width * zoom;
    ctx.beginPath();
    for (let i = 0; i < c.segs.length; i += 4) {
      ctx.moveTo(...project(f, c.segs[i], c.segs[i + 1]));
      ctx.lineTo(...project(f, c.segs[i + 2], c.segs[i + 3]));
    }
    ctx.stroke();
  }
}

function towns(ctx: CanvasRenderingContext2D, f: Frame, world: HeistWorld | null) {
  ctx.font = '600 12px "Barlow Condensed", Barlow, sans-serif';
  ctx.textAlign = 'center';
  ctx.fillStyle = MAP_COLOURS.label;
  for (const t of world?.towns ?? []) {
    const [x, y] = project(f, t.x, t.z);
    if (x < -80 || y < -20 || x > f.w + 80 || y > f.h + 20) continue;
    ctx.fillText(t.name.toUpperCase().split('').join(String.fromCharCode(8202)), x, y);
  }
  ctx.textAlign = 'start';
}

function ring(ctx: CanvasRenderingContext2D, f: Frame, x: number, z: number, r: number, colour: string, fill: number, dash: number[] = []) {
  const [sx, sy] = project(f, x, z);
  const rr = Math.max(6, r * f.scale);
  ctx.beginPath();
  ctx.arc(sx, sy, rr, 0, Math.PI * 2);
  ctx.globalAlpha = fill;
  ctx.fillStyle = colour;
  ctx.fill();
  ctx.globalAlpha = 0.9;
  ctx.setLineDash(dash);
  ctx.lineWidth = 2;
  ctx.strokeStyle = colour;
  ctx.stroke();
  ctx.setLineDash([]);
  ctx.globalAlpha = 1;
}

function areas(ctx: CanvasRenderingContext2D, f: Frame, sc: Scene, role: string | null) {
  const { view } = sc;
  if (role === 'thief') {
    for (const t of view.contract?.towns ?? []) {
      ring(ctx, f, t.x, t.z, t.r, MAP_COLOURS.area, 0.1, [7, 6]);
      if (!sc.mini || t.r * f.scale > 30) {
        const [x, y] = project(f, t.x, t.z);
        ctx.font = '700 13px "Barlow Condensed", Barlow, sans-serif';
        ctx.textAlign = 'center';
        ctx.fillStyle = MAP_COLOURS.area;
        ctx.fillText(t.name, x, y + 4);
        ctx.textAlign = 'start';
      }
    }
  }
  if (sc.target && (sc.target.kind === 'call' || sc.target.kind === 'search') && sc.target.r > 0) {
    ring(ctx, f, sc.target.x, sc.target.z, sc.target.r, MAP_COLOURS.police, 0.08, [5, 5]);
  }
  const s = view.search;
  if (s) {
    const pulse = 0.5 + 0.5 * Math.sin(sc.time * 4);
    ring(ctx, f, s.x, s.z, s.r * (0.92 + 0.08 * pulse), MAP_COLOURS.search, 0.08 + 0.1 * pulse);
  }
}

function route(ctx: CanvasRenderingContext2D, f: Frame, r: Scene['route']) {
  if (!r || r.line.length < 2) return;
  // Past the loaded roads the last stretch is only a direction, so it is drawn dashed.
  const roads = r.complete ? r.line : r.line.slice(0, -1);
  const tail = r.complete ? null : r.line.slice(-2);
  ctx.lineJoin = 'round';
  ctx.lineCap = 'round';
  for (const [colour, width] of [
    [MAP_COLOURS.routeCase, 7],
    [MAP_COLOURS.route, 3.5],
  ] as const) {
    ctx.strokeStyle = colour;
    ctx.lineWidth = width;
    const parts: [Pt[] | null, number[]][] = [
      [roads, []],
      [tail, [2, 9]],
    ];
    for (const [part, dash] of parts) {
      if (!part || part.length < 2) continue;
      ctx.setLineDash(dash);
      ctx.beginPath();
      ctx.moveTo(...project(f, part[0][0], part[0][1]));
      for (const p of part.slice(1)) ctx.lineTo(...project(f, p[0], p[1]));
      ctx.stroke();
    }
  }
  ctx.setLineDash([]);
}

function readers(ctx: CanvasRenderingContext2D, f: Frame, world: HeistWorld | null) {
  for (const r of world?.readers ?? []) {
    const [x, y] = project(f, r.x, r.z);
    if (x < -10 || y < -10 || x > f.w + 10 || y > f.h + 10) continue;
    ctx.fillStyle = '#1a0d06';
    ctx.strokeStyle = MAP_COLOURS.reader;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.rect(x - 5, y - 4, 10, 8);
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = MAP_COLOURS.reader;
    ctx.beginPath();
    ctx.arc(x, y, 2, 0, Math.PI * 2);
    ctx.fill();
  }
}

function pings(ctx: CanvasRenderingContext2D, f: Frame, view: HeistView, role: string | null) {
  ctx.font = '600 11px Barlow, sans-serif';
  for (const p of view.pings) {
    const [x, y] = project(f, p.x, p.z);
    ctx.globalAlpha = Math.max(0.35, 1 - p.age / 75);
    ctx.fillStyle = PING[p.kind] ?? '#fff';
    ctx.beginPath();
    ctx.arc(x, y, 4.5, 0, Math.PI * 2);
    ctx.fill();
    if (role === 'cop' || p.kind !== 'alarm') ctx.fillText(p.text, x + 7, y - 6);
    ctx.globalAlpha = 1;
  }
}

function gate(ctx: CanvasRenderingContext2D, f: Frame, view: HeistView) {
  const [x, y] = project(f, view.gate.x, view.gate.z);
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(Math.PI / 4);
  ctx.fillStyle = '#20160a';
  ctx.strokeStyle = MAP_COLOURS.gate;
  ctx.lineWidth = 2;
  ctx.fillRect(-6, -6, 12, 12);
  ctx.strokeRect(-6, -6, 12, 12);
  ctx.restore();
  ctx.fillStyle = MAP_COLOURS.gate;
  ctx.font = '700 11px "Barlow Condensed", Barlow, sans-serif';
  ctx.fillText('PORT', x + 10, y + 4);
}

function vehicles(ctx: CanvasRenderingContext2D, f: Frame, sc: Scene, role: string | null) {
  const { view, game } = sc;
  const data = game.mapData();
  const hot = role === 'thief' && (view.pursuit === 'pursuit' || view.pursuit === 'search' || (view.heat ?? 0) >= 45);
  const police = (x: number, z: number, h: number, siren: boolean) => {
    if (role === 'thief') {
      const [sx, sy] = project(f, x, z);
      const a = h + f.rot - Math.PI / 2;
      ctx.globalAlpha = hot ? 0.28 : 0.1;
      ctx.fillStyle = MAP_COLOURS.policeHot;
      ctx.beginPath();
      ctx.moveTo(sx, sy);
      ctx.arc(sx, sy, COP_SIGHT * f.scale, a - COP_CONE, a + COP_CONE);
      ctx.closePath();
      ctx.fill();
      ctx.globalAlpha = 1;
    }
    const flash = siren && Math.floor(sc.time * 4) % 2 === 0;
    blip(ctx, f, x, z, flash ? MAP_COLOURS.policeHot : MAP_COLOURS.police, 4.5);
  };
  for (const v of view.vehicles) {
    const d = data.dyn.get(v.id);
    const x = d?.x ?? v.x;
    const z = d?.z ?? v.z;
    const h = d?.h ?? v.h;
    const mine = !!sc.me.id && (v.driver === sc.me.id || v.riders.includes(sc.me.id));
    const near = Math.hypot(x - sc.me.x, z - sc.me.z) < SEEN_WITHIN;
    if (v.kind === 'cruiser') {
      if (role === 'cop') car(ctx, f, x, z, h, mine ? MAP_COLOURS.me : MAP_COLOURS.police);
      else if (near) police(x, z, h, v.siren);
    } else if (v.kind === 'stolen') {
      if (role === 'thief') car(ctx, f, x, z, h, MAP_COLOURS.stolen, true);
      else if (view.pursuit === 'pursuit' || near) car(ctx, f, x, z, h, MAP_COLOURS.policeHot, true);
    } else if (v.kind === 'crew' && role === 'thief') car(ctx, f, x, z, h, MAP_COLOURS.crew);
  }
  for (const d of data.ai.values()) police(d.x, d.z, d.h, d.siren);
  for (const [id, p] of data.people) {
    const friend = (p.role === 'cop') === (role === 'cop');
    if (!friend && role === 'thief') continue;
    blip(ctx, f, p.x, p.z, p.role === 'cop' ? MAP_COLOURS.police : MAP_COLOURS.crew, 3.5);
    if (!sc.mini) {
      const name = view.players.find((x) => x.id === id)?.name;
      if (name) {
        const [sx, sy] = project(f, p.x, p.z);
        ctx.fillStyle = MAP_COLOURS.crew;
        ctx.font = '600 11px Barlow, sans-serif';
        ctx.fillText(name, sx + 6, sy - 5);
      }
    }
  }
}

function blip(ctx: CanvasRenderingContext2D, f: Frame, x: number, z: number, colour: string, r: number) {
  const [sx, sy] = project(f, x, z);
  ctx.fillStyle = '#05080c';
  ctx.beginPath();
  ctx.arc(sx, sy, r + 1.5, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = colour;
  ctx.beginPath();
  ctx.arc(sx, sy, r, 0, Math.PI * 2);
  ctx.fill();
}

function car(ctx: CanvasRenderingContext2D, f: Frame, x: number, z: number, h: number, colour: string, ringed = false) {
  const [sx, sy] = project(f, x, z);
  ctx.save();
  ctx.translate(sx, sy);
  ctx.rotate(h + f.rot);
  ctx.fillStyle = '#05080c';
  roundRect(ctx, -4.5, -7.5, 9, 15, 3);
  ctx.fill();
  ctx.fillStyle = colour;
  roundRect(ctx, -3.2, -6.2, 6.4, 12.4, 2);
  ctx.fill();
  ctx.restore();
  if (ringed) {
    ctx.strokeStyle = colour;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.arc(sx, sy, 11, 0, Math.PI * 2);
    ctx.stroke();
  }
}

function roundRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

function pin(ctx: CanvasRenderingContext2D, f: Frame, x: number, z: number, colour: string) {
  const [sx, sy] = project(f, x, z);
  ctx.fillStyle = colour;
  ctx.strokeStyle = '#05080c';
  ctx.lineWidth = 2;
  ctx.beginPath();
  ctx.moveTo(sx, sy);
  ctx.lineTo(sx - 6, sy - 10);
  ctx.arc(sx, sy - 13, 6.5, Math.PI * 0.8, Math.PI * 0.2);
  ctx.closePath();
  ctx.stroke();
  ctx.fill();
}

/** The player's arrow, pointing along a screen angle where 0 is up. */
export function arrow(ctx: CanvasRenderingContext2D, x: number, y: number, a: number, size: number, colour: string) {
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(a);
  ctx.beginPath();
  ctx.moveTo(0, -size);
  ctx.lineTo(size * 0.72, size * 0.8);
  ctx.lineTo(0, size * 0.38);
  ctx.lineTo(-size * 0.72, size * 0.8);
  ctx.closePath();
  ctx.lineWidth = 3;
  ctx.strokeStyle = '#05080c';
  ctx.stroke();
  ctx.fillStyle = colour;
  ctx.fill();
  ctx.restore();
}
