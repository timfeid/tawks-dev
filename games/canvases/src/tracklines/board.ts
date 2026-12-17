import * as THREE from 'three';
import { project } from './geography';
import { CARD_HEX, CARD_SHAPE } from './symbols';
import type { RouteColor } from './types';
import { buildCar, buildRails, carMaterials } from './rolling-stock';
import { createScenery, createStation } from './scenery';

export type MapCity = { id: string; name: string; longitude: number; latitude: number; in_play?: boolean };
export type MapRoute = {
  id: number; from: string; to: string; length: number; color: string; twin: number | null; owner: string | null;
  in_play?: boolean; washed_by?: string | null;
};
/** What the viewer needs the board to say this frame; the HUD says the same things in words. */
export type BoardPaint = {
  routes: MapRoute[];
  playerColor: (id: string) => string;
  playerSeat: (id: string) => number;
  /** Routes the viewer can build right now. When there are any, the rest step back. */
  buildable: Set<number>;
  selected: number | null;
  hovered: number | null;
  /** The cheapest way for the ticket in focus. */
  ticketPath: Set<number>;
  suggested: number | null;
  /** Routes someone has just built. */
  fresh: Set<number>;
  /** Ticket ends, lettered like the ticket list. */
  pins: { city: string; letter: string; focus: boolean }[];
};
type Glow = 'none' | 'buildable' | 'ticket' | 'suggested' | 'fresh' | 'focus';
type Track = {
  path: THREE.CatmullRomCurve3;
  length: number;
  samples: THREE.Vector3[];
  anchor: THREE.Vector3;
  dashes: THREE.Group;
  dashMaterial: THREE.MeshBasicMaterial;
  bed: THREE.Mesh<THREE.TubeGeometry, THREE.MeshBasicMaterial>;
  badge: THREE.Sprite;
  badgeKey: string;
  inPlay: boolean;
  rails: THREE.Group;
  highlight: THREE.Mesh<THREE.TubeGeometry, THREE.MeshBasicMaterial>;
  glow: Glow;
};
type TrailStep = { route: number; forward: boolean };
type Train = {
  key: string;
  path: THREE.CatmullRomCurve3;
  length: number;
  group: THREE.Group;
  cars: THREE.Group[];
  lights: THREE.Mesh[];
  owner: string;
  color: string;
  spacing: number;
  halfLength: number;
  offset: number;
};

// A few long links bend inland or around the Great Lakes and Gulf coast.
// These are game routes, not representations of individual rail operators.
const WAYPOINTS: Record<number, [number, number][]> = {
  1: [[-113, 47.3], [-103, 47.2]],
  9: [[-84.6, 42.6], [-80.0, 43.4], [-75.6, 43.1]],
  56: [[-91.8, 30.8], [-85.3, 30.9], [-82.3, 29.9]],
  57: [[-119.1, 46.2], [-116.2, 43.6]],
  59: [[-120.2, 36], [-116.7, 34]],
  60: [[-78.6, 35.8], [-81.1, 32.1], [-81.7, 30.3]],
};

const LABEL_OFFSETS: Record<string, [number, number]> = {
  frostmere: [-0.45, -0.4], westwick: [-0.72, 0.16], saltmarsh: [-0.72, 0.1],
  dunmere: [-0.8, -0.28], elmshore: [0.2, 0.46], pinecrest: [0.2, 0.42],
  northgate: [0.05, -0.45], harrowdale: [-0.55, -0.3], thornfield: [0.65, 0.16],
  glassmoor: [0.38, -0.4], ironvale: [0.7, 0.16], kestrel_bay: [0.6, -0.35],
  ravenmoor: [0.05, -0.42], cinderport: [0.65, 0.3], quarry_hill: [0.7, 0.35],
  juniper_cross: [0.28, 0.4], yarrow: [-0.48, 0.4],
};

// Dispose each shared resource once. SceneManager only disposes the renderer.
function disposeObject(root: THREE.Object3D) {
  const geometries = new Set<THREE.BufferGeometry>();
  const materials = new Set<THREE.Material>();
  const textures = new Set<THREE.Texture>();
  root.traverse((object) => {
    const mesh = object as THREE.Mesh;
    if (mesh.geometry) geometries.add(mesh.geometry);
    if (mesh.material) {
      for (const material of Array.isArray(mesh.material) ? mesh.material : [mesh.material]) {
        materials.add(material);
        const map = (material as THREE.MeshBasicMaterial).map;
        if (map) textures.add(map);
      }
    }
  });
  geometries.forEach((geometry) => geometry.dispose());
  materials.forEach((material) => material.dispose());
  textures.forEach((texture) => texture.dispose());
  root.removeFromParent();
}

const GLOW_HEX: Record<Exclude<Glow, 'none' | 'fresh'>, string> = {
  buildable: '#0b1213',
  ticket: '#67e8f9',
  suggested: '#4ade80',
  focus: '#fbbf24',
};
const BADGE_PIXELS = 112;

export class TracklinesBoard {
  readonly group = new THREE.Group();
  /** The box around every city, which is what the camera frames. */
  readonly bounds = new THREE.Box3();
  private tracks = new Map<number, Track>();
  private trains = new Map<string, Train>();
  private cities = new Map<string, THREE.Vector3>();
  private badges = new Map<string, THREE.SpriteMaterial>();
  private pins = new THREE.Group();
  private pinsKey = '';
  private ownershipKey = '';
  private point = new THREE.Vector3();
  private tangent = new THREE.Vector3();

  /** `westEdge`: cities west of this longitude are out of play, and the board says so. */
  constructor(cities: MapCity[], routes: MapRoute[], westEdge = -180) {
    this.group.name = 'tracklines-map';
    const positions = new Map(cities.map((city) => [city.id, project(city.longitude, city.latitude)]));
    this.cities = positions;
    const haloGeometry = new THREE.TorusGeometry(0.17, 0.035, 6, 24);
    const haloMaterial = new THREE.MeshStandardMaterial({ color: '#34443d', roughness: 0.8 });
    const closedMaterial = new THREE.MeshBasicMaterial({ color: '#53605f' });
    const anyClosed = cities.some((city) => city.in_play === false);
    for (const city of cities) {
      const position = positions.get(city.id)!;
      const inPlay = city.in_play !== false;
      // The camera frames the cities in play; the closed ones stay visible past the edge.
      if (inPlay || !anyClosed) this.bounds.expandByPoint(position);
      if (inPlay) {
        const station = createStation();
        station.position.copy(position).add(new THREE.Vector3(0, 0, -0.2));
        this.group.add(station);
      }
      const halo = new THREE.Mesh(haloGeometry, inPlay ? haloMaterial : closedMaterial);
      halo.rotation.x = -Math.PI / 2;
      halo.position.copy(position).setY(0.08);
      this.group.add(halo);
      const label = this.makeLabel(city.name, inPlay);
      const [dx, dz] = LABEL_OFFSETS[city.id] ?? [0, -0.4];
      label.position.copy(position).add(new THREE.Vector3(dx * 1.25, 0.55, dz * 1.25));
      this.group.add(label);
    }

    if (anyClosed) this.group.add(this.closedVeil(westEdge));
    for (const route of routes) {
      const start = positions.get(route.from);
      const end = positions.get(route.to);
      if (!start || !end) continue;
      const inPlay = route.in_play !== false;
      const middle = WAYPOINTS[route.id]?.map(([lon, lat]) => project(lon, lat)) ?? [];
      if (middle.length > 1 && middle[0].distanceTo(start) > middle[middle.length - 1].distanceTo(start)) middle.reverse();
      if (!middle.length) {
        const direction = end.clone().sub(start);
        const side = new THREE.Vector3(-direction.z, 0, direction.x).normalize();
        const bend = route.twin !== null ? (route.id < route.twin ? 0.25 : -0.25) : ((route.id % 3) - 1) * 0.1;
        middle.push(start.clone().lerp(end, 0.5).addScaledVector(side, bend));
      }
      const fullPath = new THREE.CatmullRomCurve3([start, ...middle, end]);
      const trim = Math.min(0.16 / fullPath.getLength(), 0.15);
      const path = new THREE.CatmullRomCurve3(Array.from({ length: 49 }, (_, i) => fullPath.getPointAt(trim + (1 - 2 * trim) * i / 48)));
      const length = path.getLength();
      const rails = buildRails(path, length);
      rails.visible = false;

      // One dash per car the route costs, so its price can be counted off the board.
      const dashMaterial = new THREE.MeshBasicMaterial({ color: inPlay ? CARD_HEX[route.color as RouteColor] : '#53605f', transparent: true, opacity: inPlay ? 1 : 0.55 });
      const dashes = new THREE.Group();
      const gap = Math.min(0.09 / length, 0.2 / route.length);
      for (let i = 0; i < route.length; i++) {
        const from = i / route.length + gap;
        const to = (i + 1) / route.length - gap;
        const piece = new THREE.CatmullRomCurve3(Array.from({ length: 7 }, (_, n) => path.getPointAt(from + (to - from) * n / 6)));
        dashes.add(new THREE.Mesh(new THREE.TubeGeometry(piece, 10, 0.075, 6, false), dashMaterial));
      }
      dashes.scale.y = 0.45;
      dashes.position.y = 0.03;

      const bed = new THREE.Mesh(
        new THREE.TubeGeometry(path, 72, 0.12, 6, false),
        new THREE.MeshBasicMaterial({ color: '#ffffff' }),
      );
      bed.scale.y = 0.2;
      bed.position.y = 0.012;
      bed.visible = false;

      // A flattened tube under the route reads as an outline around it.
      const highlight = new THREE.Mesh(
        new THREE.TubeGeometry(path, 72, 0.2, 8, false),
        new THREE.MeshBasicMaterial({ color: '#ffffff', transparent: true, opacity: 0, depthWrite: false }),
      );
      highlight.scale.y = 0.1;
      highlight.renderOrder = -1;
      highlight.visible = false;

      const anchor = path.getPointAt(0.5);
      const badge = new THREE.Sprite(this.costBadge(route.length, route.color as RouteColor));
      badge.position.copy(anchor).setY(0.3);
      badge.renderOrder = 25;
      badge.visible = inPlay;

      // Near a city several routes meet, so only the middle of each one answers a click.
      const samples = inPlay ? Array.from({ length: 21 }, (_, i) => path.getPointAt(0.1 + 0.8 * i / 20)) : [];
      this.tracks.set(route.id, {
        path, length, samples, anchor, dashes, dashMaterial, bed, badge, badgeKey: '', inPlay, rails, highlight, glow: 'none',
      });
      this.group.add(dashes, bed, badge, rails, highlight);
    }
    this.group.add(this.pins);
    this.group.add(createScenery([...positions.values()], [...this.tracks.values()].map((track) => track.path)));
  }

  /** The open route nearest a point on the board, within `reach` of its line. */
  pick(point: THREE.Vector3, reach: number): number | null {
    let best: number | null = null;
    let bestDistance = reach * reach;
    for (const [id, track] of this.tracks) {
      for (const sample of track.samples) {
        const dx = sample.x - point.x;
        const dz = sample.z - point.z;
        const distance = dx * dx + dz * dz;
        if (distance < bestDistance) {
          bestDistance = distance;
          best = id;
        }
      }
    }
    return best;
  }

  /** Where a route's badge sits, for anchoring its details on screen. */
  anchor(route: number): THREE.Vector3 | null {
    return this.tracks.get(route)?.anchor ?? null;
  }

  /** The box around a set of routes, for bringing them into view. */
  routeBounds(routes: Iterable<number>): THREE.Box3 | null {
    const box = new THREE.Box3();
    for (const id of routes) this.tracks.get(id)?.samples.forEach((sample) => box.expandByPoint(sample));
    return box.isEmpty() ? null : box;
  }

  /** A dark veil over the part of the map that is out of play, edged with a dashed line along its meridian. */
  private closedVeil(westEdge: number): THREE.Group {
    const group = new THREE.Group();
    const edge = Array.from({ length: 31 }, (_, i) => project(westEdge, 22 + i));
    const shape = [...edge, project(-140, 52), project(-140, 22)];
    const geometry = new THREE.BufferGeometry();
    const points: number[] = [];
    // A fan from the far west corner covers the closed region; it is convex enough for this projection.
    const pivot = project(-140, 37);
    for (let i = 0; i < shape.length; i++) {
      const a = shape[i];
      const b = shape[(i + 1) % shape.length];
      points.push(pivot.x, 0.02, pivot.z, a.x, 0.02, a.z, b.x, 0.02, b.z);
    }
    geometry.setAttribute('position', new THREE.Float32BufferAttribute(points, 3));
    const veil = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial({ color: '#081114', transparent: true, opacity: 0.55, side: THREE.DoubleSide, depthWrite: false }));
    veil.renderOrder = 2;
    group.add(veil);
    for (let i = 0; i < edge.length - 1; i += 2) {
      const piece = new THREE.CatmullRomCurve3([edge[i], edge[i + 1]].map((p) => p.clone().setY(0.04)));
      group.add(new THREE.Mesh(new THREE.TubeGeometry(piece, 2, 0.035, 4, false), new THREE.MeshBasicMaterial({ color: '#cbd5d3' })));
    }
    const label = this.makeLabel('Out of play at this table size', false);
    label.position.copy(project(westEdge - 7, 49.5)).setY(0.6);
    group.add(label);
    return group;
  }

  private makeLabel(text: string, inPlay = true): THREE.Sprite {
    const canvas = document.createElement('canvas');
    const ctx = canvas.getContext('2d')!;
    ctx.font = '700 30px system-ui, sans-serif';
    canvas.width = Math.ceil(ctx.measureText(text).width) + 28;
    canvas.height = 50;
    ctx.font = '700 30px system-ui, sans-serif';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.lineWidth = 8;
    ctx.lineJoin = 'round';
    ctx.strokeStyle = '#0f2424f0';
    ctx.strokeText(text, canvas.width / 2, 25);
    ctx.fillStyle = inPlay ? '#fdf8ea' : '#8e9a98';
    ctx.fillText(text, canvas.width / 2, 25);
    const texture = new THREE.CanvasTexture(canvas);
    texture.colorSpace = THREE.SRGBColorSpace;
    const sprite = new THREE.Sprite(new THREE.SpriteMaterial({ map: texture, depthTest: false }));
    sprite.scale.set(canvas.width / 92, canvas.height / 92, 1);
    sprite.renderOrder = 30;
    return sprite;
  }

  private badgeMaterial(key: string, draw: (ctx: CanvasRenderingContext2D, size: number) => void): THREE.SpriteMaterial {
    const cached = this.badges.get(key);
    if (cached) return cached;
    const canvas = document.createElement('canvas');
    canvas.width = BADGE_PIXELS;
    canvas.height = BADGE_PIXELS;
    draw(canvas.getContext('2d')!, BADGE_PIXELS);
    const texture = new THREE.CanvasTexture(canvas);
    texture.colorSpace = THREE.SRGBColorSpace;
    const material = new THREE.SpriteMaterial({ map: texture, transparent: true, depthTest: false });
    this.badges.set(key, material);
    return material;
  }

  /** How many cards a route costs, with the color's own shape beside the number. */
  private costBadge(length: number, color: RouteColor): THREE.SpriteMaterial {
    return this.badgeMaterial(`cost:${color}:${length}`, (ctx, size) => {
      const middle = size / 2;
      ctx.beginPath();
      ctx.arc(middle, middle + 6, 40, 0, Math.PI * 2);
      ctx.fillStyle = '#101a1cf2';
      ctx.fill();
      ctx.lineWidth = 8;
      ctx.strokeStyle = CARD_HEX[color];
      ctx.stroke();
      ctx.fillStyle = '#ffffff';
      ctx.font = '800 50px system-ui, sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(String(length), middle, middle + 9);
      ctx.save();
      ctx.translate(size - 46, 0);
      ctx.scale(46 / 24, 46 / 24);
      const shape = new Path2D(CARD_SHAPE[color]);
      ctx.lineWidth = 3.4;
      ctx.lineJoin = 'round';
      ctx.strokeStyle = '#101a1c';
      ctx.stroke(shape);
      ctx.fillStyle = CARD_HEX[color];
      ctx.fill(shape, 'evenodd');
      ctx.restore();
    });
  }

  /** A washed-out route: its cost on a broken ring with waves, and the seat of whoever did it. */
  private washBadge(length: number, seat: number, seatColor: string): THREE.SpriteMaterial {
    return this.badgeMaterial(`wash:${length}:${seat}:${seatColor}`, (ctx, size) => {
      const middle = size / 2;
      ctx.beginPath();
      ctx.arc(middle, middle + 6, 40, 0, Math.PI * 2);
      ctx.fillStyle = '#0b2a33f2';
      ctx.fill();
      ctx.lineWidth = 8;
      ctx.strokeStyle = '#67e8f9';
      ctx.setLineDash([12, 9]);
      ctx.stroke();
      ctx.setLineDash([]);
      ctx.fillStyle = '#ffffff';
      ctx.font = '800 40px system-ui, sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(String(length), middle, middle - 4);
      ctx.strokeStyle = '#67e8f9';
      ctx.lineWidth = 5;
      for (const y of [middle + 22, middle + 32]) {
        ctx.beginPath();
        for (let x = -22; x <= 22; x += 2) ctx.lineTo(middle + x, y + Math.sin(x / 4) * 3.5);
        ctx.stroke();
      }
      ctx.beginPath();
      ctx.arc(size - 20, 20, 17, 0, Math.PI * 2);
      ctx.fillStyle = seatColor;
      ctx.fill();
      ctx.lineWidth = 4;
      ctx.strokeStyle = '#101a1c';
      ctx.stroke();
      ctx.fillStyle = '#101a1c';
      ctx.font = '800 22px system-ui, sans-serif';
      ctx.fillText(String(seat + 1), size - 20, 21);
    });
  }

  /** Whose track it is: their seat number on their color. */
  private ownerBadge(seat: number, color: string): THREE.SpriteMaterial {
    return this.badgeMaterial(`owner:${seat}:${color}`, (ctx, size) => {
      const middle = size / 2;
      ctx.beginPath();
      ctx.arc(middle, middle, 34, 0, Math.PI * 2);
      ctx.fillStyle = color;
      ctx.fill();
      ctx.lineWidth = 7;
      ctx.strokeStyle = '#101a1c';
      ctx.stroke();
      ctx.fillStyle = '#101a1c';
      ctx.font = '800 42px system-ui, sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(String(seat + 1), middle, middle + 3);
    });
  }

  private pinMaterial(letter: string, focus: boolean): THREE.SpriteMaterial {
    return this.badgeMaterial(`pin:${letter}:${focus}`, (ctx, size) => {
      const middle = size / 2;
      ctx.beginPath();
      ctx.moveTo(middle, size - 4);
      ctx.bezierCurveTo(middle - 14, size - 40, middle - 40, size - 50, middle - 40, size - 70);
      ctx.arc(middle, size - 70, 40, Math.PI, 0);
      ctx.bezierCurveTo(middle + 40, size - 50, middle + 14, size - 40, middle, size - 4);
      ctx.closePath();
      ctx.fillStyle = focus ? '#67e8f9' : '#e2e8f0';
      ctx.fill();
      ctx.lineWidth = 6;
      ctx.strokeStyle = '#101a1c';
      ctx.stroke();
      ctx.fillStyle = '#101a1c';
      ctx.font = '800 44px system-ui, sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(letter, middle, size - 68);
    });
  }

  private syncPins(pins: BoardPaint['pins']) {
    const key = pins.map((pin) => `${pin.city}:${pin.letter}:${pin.focus}`).join(',');
    if (key === this.pinsKey) return;
    this.pinsKey = key;
    this.pins.clear();
    const stacked = new Map<string, number>();
    for (const pin of pins) {
      const position = this.cities.get(pin.city);
      if (!position) continue;
      // Two tickets can end in one city; their pins stand side by side.
      const index = stacked.get(pin.city) ?? 0;
      stacked.set(pin.city, index + 1);
      const sprite = new THREE.Sprite(this.pinMaterial(pin.letter, pin.focus));
      const size = pin.focus ? 0.8 : 0.62;
      sprite.center.set(0.5, 0);
      sprite.scale.set(size, size, 1);
      sprite.position.copy(position).add(new THREE.Vector3(index * 0.5, 0.5, 0));
      sprite.renderOrder = pin.focus ? 34 : 32;
      this.pins.add(sprite);
    }
  }

  private makeTrain(key: string, path: THREE.CatmullRomCurve3, owner: string, color: string, offset: number): Train {
    const length = path.getLength();
    const group = new THREE.Group();
    group.name = `train-${key}`;
    const materials = carMaterials(color);
    const cars: THREE.Group[] = [];
    const lights: THREE.Mesh[] = [];
    const count = length > 3 ? 4 : length > 1.65 ? 3 : length > 1 ? 2 : 1;
    const scale = Math.min(1, length / 0.9);
    for (let i = 0; i < count; i++) {
      // Cabs at both ends let the train reverse at a station without teleporting cars.
      const cabs = [1, -1].filter((end) => (end === 1 && i === 0) || (end === -1 && i === count - 1));
      const built = buildCar(materials, { cabs });
      built.car.scale.setScalar(scale);
      lights.push(...built.lights);
      group.add(built.car);
      cars.push(built.car);
    }
    this.group.add(group);
    return {
      key, path, length, group, cars, lights, owner, color,
      spacing: 0.43 * scale,
      halfLength: (0.4 + (count - 1) * 0.43) * scale / 2,
      offset,
    };
  }

  // Splits one player's routes into as few back-and-forth runs as possible:
  // repeatedly take the longest trail through the routes not yet covered.
  private trails(owned: MapRoute[]): TrailStep[][] {
    const remaining = new Set(owned.map((route) => route.id));
    const byCity = new Map<string, MapRoute[]>();
    for (const route of owned) {
      for (const city of [route.from, route.to]) byCity.set(city, [...(byCity.get(city) ?? []), route]);
    }
    const weight = (id: number) => this.tracks.get(id)?.length ?? 0;
    const result: TrailStep[][] = [];
    while (remaining.size > 0) {
      let best: TrailStep[] = [];
      let bestWeight = -1;
      let budget = 50_000;
      const walk = (city: string, trail: TrailStep[], total: number) => {
        if (total > bestWeight) {
          best = [...trail];
          bestWeight = total;
        }
        for (const route of byCity.get(city) ?? []) {
          if (!remaining.has(route.id) || budget-- <= 0) continue;
          remaining.delete(route.id);
          const forward = route.from === city;
          trail.push({ route: route.id, forward });
          walk(forward ? route.to : route.from, trail, total + weight(route.id));
          trail.pop();
          remaining.add(route.id);
        }
      };
      for (const city of [...byCity.keys()].sort()) walk(city, [], 0);
      if (!best.length) break;
      if (best[0].route > best[best.length - 1].route) {
        best = best.reverse().map((step) => ({ route: step.route, forward: !step.forward }));
      }
      best.forEach((step) => remaining.delete(step.route));
      result.push(best);
    }
    return result;
  }

  private trailPath(trail: TrailStep[]): THREE.CatmullRomCurve3 | null {
    const points: THREE.Vector3[] = [];
    for (const step of trail) {
      const track = this.tracks.get(step.route);
      if (!track) return null;
      const spaced = track.path.getSpacedPoints(Math.max(8, Math.ceil(track.length / 0.06)));
      if (!step.forward) spaced.reverse();
      points.push(...spaced);
    }
    return points.length > 1 ? new THREE.CatmullRomCurve3(points, false, 'centripetal') : null;
  }

  private syncTrains(routes: MapRoute[], playerColor: (id: string) => string) {
    const owned = routes.filter((route) => route.owner && this.tracks.has(route.id));
    const ownershipKey = owned.map((route) => `${route.id}:${route.owner}:${playerColor(route.owner!)}`).join(',');
    if (ownershipKey === this.ownershipKey) return;
    this.ownershipKey = ownershipKey;

    const wanted = new Map<string, { trail: TrailStep[]; owner: string; color: string }>();
    const owners = [...new Set(owned.map((route) => route.owner!))];
    for (const owner of owners) {
      const color = playerColor(owner);
      for (const trail of this.trails(owned.filter((route) => route.owner === owner))) {
        const key = `${owner}|${color}|${trail.map((step) => `${step.forward ? '' : '-'}${step.route}`).join('.')}`;
        wanted.set(key, { trail, owner, color });
      }
    }
    for (const [key, train] of this.trains) {
      if (wanted.has(key)) continue;
      disposeObject(train.group);
      this.trains.delete(key);
    }
    for (const [key, { trail, owner, color }] of wanted) {
      if (this.trains.has(key)) continue;
      const path = this.trailPath(trail);
      if (path) this.trains.set(key, this.makeTrain(key, path, owner, color, trail[0].route * 1.71));
    }
  }

  paint(view: BoardPaint) {
    const choosing = view.buildable.size > 0;
    for (const route of view.routes) {
      const track = this.tracks.get(route.id);
      if (!track) continue;
      const owned = !!route.owner;
      if (!track.inPlay) continue;
      const washed = !owned && !!route.washed_by;
      const canBuild = !owned && view.buildable.has(route.id);
      const pointed = view.hovered === route.id || view.selected === route.id;
      const onTicket = view.ticketPath.has(route.id);
      const glow: Glow = pointed ? 'focus'
        : view.fresh.has(route.id) ? 'fresh'
        : view.suggested === route.id ? 'suggested'
        : onTicket ? 'ticket'
        : canBuild ? 'buildable'
        : 'none';
      const lit = glow !== 'none';
      const faded = choosing && !lit;

      track.dashes.visible = !owned;
      track.dashMaterial.opacity = washed ? 0.45 : faded ? 0.8 : 1;
      track.bed.visible = owned;
      track.rails.visible = owned;
      if (owned) track.bed.material.color.set(view.playerColor(route.owner!));

      const badgeKey = owned ? `owner:${view.playerSeat(route.owner!)}:${view.playerColor(route.owner!)}`
        : washed ? `wash:${view.playerSeat(route.washed_by!)}` : 'cost';
      if (badgeKey !== track.badgeKey) {
        track.badgeKey = badgeKey;
        track.badge.material = owned
          ? this.ownerBadge(view.playerSeat(route.owner!), view.playerColor(route.owner!))
          : washed ? this.washBadge(route.length, view.playerSeat(route.washed_by!), view.playerColor(route.washed_by!))
          : this.costBadge(route.length, route.color as RouteColor);
      }
      const badgeScale = owned ? 0.42 : pointed ? 0.86 : lit ? 0.76 : faded ? 0.54 : 0.62;
      track.badge.scale.set(badgeScale, badgeScale, 1);
      track.badge.renderOrder = lit ? 28 : owned ? 24 : 25;

      track.glow = glow;
      track.highlight.visible = lit;
      if (lit) track.highlight.material.color.set(glow === 'fresh' ? view.playerColor(route.owner ?? '') : GLOW_HEX[glow]);
    }
    this.syncPins(view.pins);
    this.syncTrains(view.routes, view.playerColor);
  }

  animate(seconds: number) {
    for (const track of this.tracks.values()) {
      if (track.glow === 'none') continue;
      const fast = track.glow === 'focus' || track.glow === 'fresh';
      track.highlight.material.opacity = (fast ? 0.82 : 0.66) + Math.sin(seconds * (fast ? 6 : 3)) * 0.16;
    }
    for (const train of this.trains.values()) {
      const margin = train.halfLength + 0.04;
      const distance = Math.max(0.02, train.length - margin * 2);
      const duration = Math.max(2.5, distance / 0.55);
      const dwell = 0.85;
      const cycle = duration * 2 + dwell * 2;
      const phase = (seconds + train.offset) % cycle;
      const outbound = phase < duration + dwell;
      const progress = outbound ? Math.min(phase / duration, 1) : 1 - Math.min((phase - duration - dwell) / duration, 1);
      const center = margin + distance * progress;
      for (let i = 0; i < train.cars.length; i++) {
        const position = center + ((train.cars.length - 1) / 2 - i) * train.spacing;
        const t = THREE.MathUtils.clamp(position / train.length, 0, 1);
        train.path.getPointAt(t, this.point);
        train.path.getTangentAt(t, this.tangent);
        train.cars[i].position.copy(this.point).setY(0.03);
        train.cars[i].rotation.y = Math.atan2(-this.tangent.z, this.tangent.x);
      }
      for (const light of train.lights) light.visible = light.userData.direction === (outbound ? 1 : -1);
    }
  }

  dispose() {
    disposeObject(this.group);
    for (const material of this.badges.values()) {
      material.map?.dispose();
      material.dispose();
    }
    this.badges.clear();
    this.tracks.clear();
    this.trains.clear();
    this.cities.clear();
    this.ownershipKey = '';
    this.pinsKey = '';
  }
}
