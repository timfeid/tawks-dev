//! The map the heist is refereed on: roads as a graph for AI cops, building
//! walls for line of sight, street lamps for darkness, and the spots parked
//! cars and plate readers go. Built from the same vector tiles the clients
//! draw, so both sides agree on where things are.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

use super::geo::Frame;
use super::mvt::{Feature, Layer, ring_area};

pub type P = (f64, f64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoadClass {
    Motorway,
    Trunk,
    Primary,
    Secondary,
    Tertiary,
    Minor,
    Service,
    Track,
}

impl RoadClass {
    pub fn parse(s: &str) -> Option<RoadClass> {
        Some(match s {
            "motorway" => RoadClass::Motorway,
            "trunk" => RoadClass::Trunk,
            "primary" => RoadClass::Primary,
            "secondary" => RoadClass::Secondary,
            "tertiary" => RoadClass::Tertiary,
            "minor" | "busway" | "raceway" => RoadClass::Minor,
            "service" => RoadClass::Service,
            "track" => RoadClass::Track,
            _ => return None,
        })
    }

    /// A speed limit by road class, meters per second. OpenMapTiles carries no posted limits.
    pub fn limit(self) -> f64 {
        match self {
            RoadClass::Motorway => 29.0,
            RoadClass::Trunk => 24.5,
            RoadClass::Primary => 20.0,
            RoadClass::Secondary => 18.0,
            RoadClass::Tertiary => 15.6,
            RoadClass::Minor | RoadClass::Service => 11.2,
            RoadClass::Track => 7.0,
        }
    }

    /// Half the drawn width, as the client draws it.
    pub fn half(self, ramp: bool) -> f64 {
        let w: f64 = match self {
            RoadClass::Motorway => 15.0,
            RoadClass::Trunk => 13.0,
            RoadClass::Primary => 11.5,
            RoadClass::Secondary => 10.0,
            RoadClass::Tertiary => 9.0,
            RoadClass::Minor => 7.0,
            RoadClass::Service => 4.5,
            RoadClass::Track => 3.5,
        };
        if ramp { w.min(7.5) / 2.0 } else { w / 2.0 }
    }

    fn lamps(self) -> bool {
        !matches!(self, RoadClass::Service | RoadClass::Track)
    }

    pub fn major(self) -> bool {
        matches!(self, RoadClass::Motorway | RoadClass::Trunk | RoadClass::Primary)
    }
}

#[derive(Clone, Debug)]
pub struct Seg {
    pub a: P,
    pub b: P,
    pub class: RoadClass,
    pub ramp: bool,
    pub half: f64,
    pub from: usize,
    pub to: usize,
    /// Its mapped layer, so a bridge never joins the road under it.
    pub level: i8,
}

#[derive(Clone, Debug)]
pub struct Named {
    pub a: P,
    pub b: P,
    pub name: String,
    pub refs: String,
    /// The route network the refs belong to, as OpenMapTiles names it: us-interstate, us-highway, us-state.
    pub network: String,
}

impl Named {
    /// The network and refs together, for telling routes apart.
    pub fn label(&self) -> String {
        format!("{} {}", self.network, self.refs)
    }
}

#[derive(Clone, Debug)]
pub struct Building {
    pub centre: P,
    pub ring: Vec<P>,
    pub area: f64,
}

const CELL: f64 = 50.0;
const LAMP_EVERY: f64 = 38.0;

#[derive(Default)]
pub struct Map {
    pub segs: Vec<Seg>,
    pub named: Vec<Named>,
    pub buildings: Vec<Building>,
    pub lamps: Vec<P>,
    /// Graph nodes and, for each, the segments leaving it.
    pub nodes: Vec<P>,
    pub edges: Vec<Vec<usize>>,
    node_at: HashMap<(i64, i64), usize>,
    /// Where roads were cut at a tile's edge, so the next tile's half of each road joins on.
    cuts: HashMap<(i64, i64), Vec<P>>,
    seg_grid: HashMap<(i32, i32), Vec<usize>>,
    wall_grid: HashMap<(i32, i32), Vec<(P, P)>>,
    building_grid: HashMap<(i32, i32), Vec<usize>>,
    lamp_grid: HashMap<(i32, i32), Vec<usize>>,
    /// Tiles whose roads are in, and those whose buildings are too.
    pub tiles: HashSet<(u32, u32)>,
    pub built: HashSet<(u32, u32)>,
}

fn cell(p: P) -> (i32, i32) {
    ((p.0 / CELL).floor() as i32, (p.1 / CELL).floor() as i32)
}

fn cells_of(a: P, b: P) -> impl Iterator<Item = (i32, i32)> {
    let (ax, az) = cell((a.0.min(b.0), a.1.min(b.1)));
    let (bx, bz) = cell((a.0.max(b.0), a.1.max(b.1)));
    (ax..=bx).flat_map(move |x| (az..=bz).map(move |z| (x, z)))
}

pub fn closest_on(p: P, a: P, b: P) -> (P, f64) {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dz * dz;
    let t = if len2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dz) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((a.0 + dx * t, a.1 + dz * t), t)
}

pub fn dist(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn crosses(p1: P, p2: P, q1: P, q2: P) -> bool {
    let d = |a: P, b: P, c: P| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let (d1, d2) = (d(q1, q2, p1), d(q1, q2, p2));
    let (d3, d4) = (d(p1, p2, q1), d(p1, p2, q2));
    (d1 > 0.0) != (d2 > 0.0) && (d3 > 0.0) != (d4 > 0.0)
}

/// The parts of a line inside a box, as the client clips them.
fn clip(line: &[P], x0: f64, z0: f64, x1: f64, z1: f64) -> Vec<Vec<P>> {
    let mut out = Vec::new();
    let mut current: Vec<P> = Vec::new();
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dz) = (b.0 - a.0, b.1 - a.1);
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        let mut inside = true;
        for (p, q) in [(-dx, a.0 - x0), (dx, x1 - a.0), (-dz, a.1 - z0), (dz, z1 - a.1)] {
            if p == 0.0 {
                if q < 0.0 {
                    inside = false;
                }
            } else {
                let r = q / p;
                if p < 0.0 { t0 = t0.max(r) } else { t1 = t1.min(r) }
            }
        }
        if !inside || t0 > t1 {
            if current.len() >= 2 {
                out.push(std::mem::take(&mut current));
            }
            current.clear();
            continue;
        }
        let pa = (a.0 + dx * t0, a.1 + dz * t0);
        let pb = (a.0 + dx * t1, a.1 + dz * t1);
        if current.is_empty() {
            current.push(pa);
        }
        current.push(pb);
        if t1 < 1.0 {
            out.push(std::mem::take(&mut current));
        }
    }
    if current.len() >= 2 {
        out.push(current);
    }
    out
}

impl Map {
    fn node(&mut self, p: P) -> usize {
        let key = ((p.0 * 2.0).round() as i64, (p.1 * 2.0).round() as i64);
        if let Some(&n) = self.node_at.get(&key) {
            return n;
        }
        self.nodes.push(p);
        self.edges.push(Vec::new());
        self.node_at.insert(key, self.nodes.len() - 1);
        self.nodes.len() - 1
    }

    /// The point a road cut at a tile edge should end on. Each tile draws the
    /// road from its own copy, so the two halves end up to a meter apart;
    /// the second takes the first one's end, and the graph stays in one piece.
    fn cut_end(&mut self, p: P) -> P {
        const REACH: f64 = 2.0;
        let (cx, cz) = ((p.0 / REACH).floor() as i64, (p.1 / REACH).floor() as i64);
        let near = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dz| (cx + dx, cz + dz)))
            .filter_map(|c| self.cuts.get(&c))
            .flatten()
            .copied()
            .filter(|q| dist(*q, p) <= REACH)
            .min_by(|a, b| dist(*a, p).total_cmp(&dist(*b, p)));
        near.unwrap_or_else(|| {
            self.cuts.entry((cx, cz)).or_default().push(p);
            p
        })
    }

    /// Joins road ends to the roads they meet. The tiles merge each street
    /// into one line and drop the points along it, so a side street usually
    /// ends on the middle of the street it meets with no point there to
    /// share; without this the graph falls apart into single blocks.
    fn weld(&mut self, first: usize) {
        const TOUCH: f64 = 0.8;
        let mut i = first;
        while i < self.segs.len() {
            for node in [self.segs[i].from, self.segs[i].to] {
                let p = self.nodes[node];
                let level = self.segs[i].level;
                let (cx, cz) = cell(p);
                let near: Vec<usize> = (-1..=1)
                    .flat_map(|dx| (-1..=1).map(move |dz| (cx + dx, cz + dz)))
                    .filter_map(|c| self.seg_grid.get(&c))
                    .flatten()
                    .copied()
                    .collect();
                for j in near {
                    let s = &self.segs[j];
                    if j == i || s.level != level || s.from == node || s.to == node {
                        continue;
                    }
                    let (q, _) = closest_on(p, s.a, s.b);
                    if dist(q, p) < TOUCH && dist(p, s.a) > TOUCH && dist(p, s.b) > TOUCH {
                        self.split(j, node);
                    }
                }
            }
            i += 1;
        }
    }

    /// Cuts a segment in two at a node lying on it.
    fn split(&mut self, seg: usize, node: usize) {
        let at = self.nodes[node];
        let s = &mut self.segs[seg];
        let (far, far_node) = (s.b, s.to);
        let mut rest = s.clone();
        s.b = at;
        s.to = node;
        rest.a = at;
        rest.from = node;
        let id = self.segs.len();
        self.edges[far_node].retain(|e| *e != seg);
        self.edges[far_node].push(id);
        self.edges[node].extend([seg, id]);
        for c in cells_of(at, far) {
            self.seg_grid.entry(c).or_default().push(id);
        }
        self.segs.push(rest);
    }

    fn add_seg(&mut self, a: P, b: P, class: RoadClass, ramp: bool, level: i8) {
        if dist(a, b) < 0.05 {
            return;
        }
        let (from, to) = (self.node(a), self.node(b));
        let id = self.segs.len();
        self.segs.push(Seg {
            a,
            b,
            class,
            ramp,
            half: class.half(ramp),
            from,
            to,
            level,
        });
        self.edges[from].push(id);
        self.edges[to].push(id);
        for c in cells_of(a, b) {
            self.seg_grid.entry(c).or_default().push(id);
        }
    }

    fn line(frame: &Frame, tx: u32, ty: u32, extent: f64, part: &[f64]) -> Vec<P> {
        part.chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| frame.from_tile(tx, ty, extent, c[0], c[1]))
            .collect()
    }

    /// Adds one tile's roads, names, buildings and lamps, keeping only what lies inside the tile.
    pub fn add_tile(&mut self, frame: &Frame, tx: u32, ty: u32, layers: &HashMap<String, Layer>) {
        self.add_roads(frame, tx, ty, layers);
        if !self.built.insert((tx, ty)) {
            return;
        }
        let (x0, z0) = frame.from_tile(tx, ty, 1.0, 0.0, 0.0);
        let size = frame.meters_per_tile;
        let (x1, z1) = (x0 + size, z0 + size);
        let inside = |p: P| p.0 >= x0 && p.1 >= z0 && p.0 < x1 && p.1 < z1;
        if let Some(l) = layers.get("building") {
            for f in &l.features {
                self.add_buildings(frame, tx, ty, l, f, &inside);
            }
        }
    }

    /// A tile's roads and their names without its buildings: all that routing
    /// and police far from any player need, at a fraction of the memory.
    pub fn add_roads(&mut self, frame: &Frame, tx: u32, ty: u32, layers: &HashMap<String, Layer>) {
        if !self.tiles.insert((tx, ty)) {
            return;
        }
        let (x0, z0) = frame.from_tile(tx, ty, 1.0, 0.0, 0.0);
        let size = frame.meters_per_tile;
        let (x1, z1) = (x0 + size, z0 + size);
        let inside = |p: P| p.0 >= x0 && p.1 >= z0 && p.0 < x1 && p.1 < z1;
        let first_seg = self.segs.len();
        if let Some(l) = layers.get("transportation") {
            for f in &l.features {
                let Some(class) = RoadClass::parse(f.str("class")) else {
                    continue;
                };
                if f.kind != 2 || f.str("brunnel") == "tunnel" {
                    continue;
                }
                let ramp = f.num("ramp") == Some(1.0);
                let bridge = if f.str("brunnel") == "bridge" { 1.0 } else { 0.0 };
                let level = f.num("layer").unwrap_or(bridge) as i8;
                for part in &f.parts {
                    let raw = Self::line(frame, tx, ty, l.extent, part);
                    if class.lamps() {
                        for p in lamps_along(&raw, class.half(ramp)) {
                            if inside(p) {
                                let id = self.lamps.len();
                                self.lamps.push(p);
                                self.lamp_grid.entry(cell(p)).or_default().push(id);
                            }
                        }
                    }
                    let on_edge = |p: P| [p.0 - x0, p.0 - x1, p.1 - z0, p.1 - z1].iter().any(|d| d.abs() < 0.01);
                    for mut piece in clip(&raw, x0, z0, x1, z1) {
                        let last = piece.len() - 1;
                        for end in [0, last] {
                            if on_edge(piece[end]) {
                                piece[end] = self.cut_end(piece[end]);
                            }
                        }
                        for w in piece.windows(2) {
                            self.add_seg(w[0], w[1], class, ramp, level);
                        }
                    }
                }
            }
        }
        self.weld(first_seg);
        if let Some(l) = layers.get("transportation_name") {
            for f in &l.features {
                if f.kind != 2 {
                    continue;
                }
                for part in &f.parts {
                    for piece in clip(&Self::line(frame, tx, ty, l.extent, part), x0, z0, x1, z1) {
                        for w in piece.windows(2) {
                            self.named.push(Named {
                                a: w[0],
                                b: w[1],
                                name: f.str("name").to_string(),
                                refs: f.str("ref").to_string(),
                                network: f.str("network").to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    fn add_buildings(&mut self, frame: &Frame, tx: u32, ty: u32, l: &Layer, f: &Feature, inside: &dyn Fn(P) -> bool) {
        if f.kind != 3 {
            return;
        }
        for part in &f.parts {
            if ring_area(part) <= 0.0 {
                continue;
            }
            let ring = Self::line(frame, tx, ty, l.extent, part);
            if ring.len() < 4 {
                continue;
            }
            let n = (ring.len() - 1) as f64;
            let centre = ring[..ring.len() - 1]
                .iter()
                .fold((0.0, 0.0), |acc, p| (acc.0 + p.0 / n, acc.1 + p.1 / n));
            if !inside(centre) {
                continue;
            }
            let mut area = 0.0;
            for w in ring.windows(2) {
                area += w[0].0 * w[1].1 - w[1].0 * w[0].1;
            }
            let id = self.buildings.len();
            for w in ring.windows(2) {
                for c in cells_of(w[0], w[1]) {
                    self.wall_grid.entry(c).or_default().push((w[0], w[1]));
                }
            }
            self.building_grid.entry(cell(centre)).or_default().push(id);
            self.buildings.push(Building {
                centre,
                ring,
                area: area.abs() / 2.0,
            });
        }
    }

    /// The nearest road within `max` meters: its segment and the closest point on it.
    pub fn nearest_road(&self, p: P, max: f64) -> Option<(usize, P, f64)> {
        let mut best: Option<(usize, P, f64)> = None;
        let r = (max / CELL).ceil() as i32;
        let (cx, cz) = cell(p);
        for x in cx - r..=cx + r {
            for z in cz - r..=cz + r {
                for &id in self.seg_grid.get(&(x, z)).into_iter().flatten() {
                    let s = &self.segs[id];
                    let (q, _) = closest_on(p, s.a, s.b);
                    let d = dist(p, q);
                    if d <= max && best.is_none_or(|b| d < b.2) {
                        best = Some((id, q, d));
                    }
                }
            }
        }
        best
    }

    /// Whether a straight line between two points passes no building wall.
    pub fn line_of_sight(&self, a: P, b: P) -> bool {
        let steps = (dist(a, b) / (CELL * 0.5)).ceil().max(1.0) as i32;
        let mut seen: HashSet<(i32, i32)> = HashSet::new();
        for i in 0..=steps {
            let t = i as f64 / steps as f64;
            let c = cell((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
            for dx in -1..=1 {
                for dz in -1..=1 {
                    let k = (c.0 + dx, c.1 + dz);
                    if !seen.insert(k) {
                        continue;
                    }
                    for (q1, q2) in self.wall_grid.get(&k).into_iter().flatten() {
                        if crosses(a, b, *q1, *q2) {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    /// Meters to the nearest street lamp, up to `max`.
    pub fn lamp_distance(&self, p: P, max: f64) -> f64 {
        let mut best = max;
        let r = (max / CELL).ceil() as i32;
        let (cx, cz) = cell(p);
        for x in cx - r..=cx + r {
            for z in cz - r..=cz + r {
                for &id in self.lamp_grid.get(&(x, z)).into_iter().flatten() {
                    best = best.min(dist(p, self.lamps[id]));
                }
            }
        }
        best
    }

    /// Buildings with their middle within `r` of a point.
    pub fn buildings_near(&self, p: P, r: f64) -> Vec<usize> {
        let mut out = Vec::new();
        let k = (r / CELL).ceil() as i32;
        let (cx, cz) = cell(p);
        for x in cx - k..=cx + k {
            for z in cz - k..=cz + k {
                for &id in self.building_grid.get(&(x, z)).into_iter().flatten() {
                    if dist(p, self.buildings[id].centre) <= r {
                        out.push(id);
                    }
                }
            }
        }
        out
    }

    /// The other end of a segment from a node.
    pub fn other_end(&self, seg: usize, node: usize) -> usize {
        let s = &self.segs[seg];
        if s.from == node { s.to } else { s.from }
    }

    /// The quickest way from a junction to the road nearest a point, as the
    /// segments to take in order. Runs as far toward it as the roads go.
    pub fn way(&self, start: usize, to: P) -> Vec<usize> {
        let end = self.nearest_road(to, 250.0);
        let aim = end.map_or(to, |e| e.1);
        let ends = end.map(|(seg, ..)| (self.segs[seg].from, self.segs[seg].to));
        let fastest = RoadClass::Motorway.limit();
        let mut best = vec![f64::INFINITY; self.nodes.len()];
        let mut came: Vec<Option<(usize, usize)>> = vec![None; self.nodes.len()];
        let mut open = BinaryHeap::new();
        best[start] = 0.0;
        open.push(Open { f: 0.0, node: start });
        let mut closest = (start, f64::INFINITY);
        while let Some(Open { node, .. }) = open.pop() {
            let gap = dist(self.nodes[node], aim);
            if gap < closest.1 {
                closest = (node, gap);
            }
            if ends.is_some_and(|(a, b)| node == a || node == b) {
                closest = (node, 0.0);
                break;
            }
            for &seg in &self.edges[node] {
                let next = self.other_end(seg, node);
                let s = &self.segs[seg];
                let c = best[node] + dist(s.a, s.b) / s.class.limit();
                if c < best[next] {
                    best[next] = c;
                    came[next] = Some((node, seg));
                    open.push(Open {
                        f: c + dist(self.nodes[next], aim) / fastest,
                        node: next,
                    });
                }
            }
        }
        let mut segs = Vec::new();
        let mut node = closest.0;
        while let Some((prev, seg)) = came[node] {
            segs.push(seg);
            node = prev;
        }
        segs.reverse();
        segs
    }

    /// The quickest way along roads between two points, as a simplified line
    /// from `from` to `to`, and whether it gets there by road. When the roads
    /// near `to` are not loaded or do not connect, the line runs as far as the
    /// roads reach toward it and then straight on. None when `from` is far
    /// from any road.
    pub fn route(&self, from: P, to: P) -> Option<(Vec<P>, bool)> {
        const JOIN: f64 = 400.0;
        let (start_seg, start_at, _) = self.nearest_road(from, JOIN)?;
        let end = self.nearest_road(to, JOIN);
        if let Some((end_seg, end_at, _)) = end
            && end_seg == start_seg
        {
            return Some((simplify(&[from, start_at, end_at, to]), true));
        }
        let aim = end.map_or(to, |e| e.1);
        // Service roads are priced slower than their limit, so routes keep to streets over car parks and yards.
        let pace = |class: RoadClass| {
            if class == RoadClass::Service {
                7.0
            } else {
                class.limit()
            }
        };
        let cost = |seg: usize, a: P, b: P| dist(a, b) / pace(self.segs[seg].class);
        let fastest = RoadClass::Motorway.limit();
        let guess = |node: usize| dist(self.nodes[node], aim) / fastest;
        let mut best = vec![f64::INFINITY; self.nodes.len()];
        let mut came: Vec<Option<usize>> = vec![None; self.nodes.len()];
        let mut open = BinaryHeap::new();
        let s = &self.segs[start_seg];
        for node in [s.from, s.to] {
            let c = cost(start_seg, start_at, self.nodes[node]);
            if c < best[node] {
                best[node] = c;
                open.push(Open {
                    f: c + guess(node),
                    node,
                });
            }
        }
        let ends = end.map(|(seg, at, _)| (seg, at, self.segs[seg].from, self.segs[seg].to));
        let mut goal: Option<(usize, f64)> = None;
        let mut closest: Option<(usize, f64)> = None;
        while let Some(Open { f, node }) = open.pop() {
            if goal.is_some_and(|(_, g)| f >= g) {
                break;
            }
            let g = best[node];
            let gap = dist(self.nodes[node], aim);
            if closest.is_none_or(|(_, d)| gap < d) {
                closest = Some((node, gap));
            }
            if let Some((seg, at, a, b)) = ends
                && (node == a || node == b)
            {
                let total = g + cost(seg, self.nodes[node], at);
                if goal.is_none_or(|(_, t)| total < t) {
                    goal = Some((node, total));
                }
            }
            for &seg in &self.edges[node] {
                let next = self.other_end(seg, node);
                let c = g + cost(seg, self.nodes[node], self.nodes[next]);
                if c < best[next] {
                    best[next] = c;
                    came[next] = Some(node);
                    open.push(Open {
                        f: c + guess(next),
                        node: next,
                    });
                }
            }
        }
        let (mut node, complete) = match goal {
            Some((node, _)) => (node, true),
            None => (closest?.0, false),
        };
        let mut path = vec![to];
        if complete {
            path.push(aim);
        }
        path.push(self.nodes[node]);
        while let Some(prev) = came[node] {
            node = prev;
            path.push(self.nodes[node]);
        }
        path.push(start_at);
        path.push(from);
        path.reverse();
        Some((simplify(&path), complete))
    }
}

#[derive(PartialEq)]
struct Open {
    f: f64,
    node: usize,
}

impl Eq for Open {}

impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.total_cmp(&self.f)
    }
}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Drops points that sit within a meter of the straight line their neighbours make.
fn simplify(line: &[P]) -> Vec<P> {
    let mut out: Vec<P> = Vec::with_capacity(line.len());
    for &p in line {
        if out.last().is_some_and(|&q| dist(p, q) < 0.5) {
            continue;
        }
        if out.len() >= 2 {
            let (q, _) = closest_on(out[out.len() - 1], out[out.len() - 2], p);
            if dist(q, out[out.len() - 1]) < 1.0 {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// Street lamp spots along a road, the way the client places them.
pub fn lamps_along(line: &[P], half: f64) -> Vec<P> {
    let mut out = Vec::new();
    let mut carry = LAMP_EVERY / 2.0;
    let mut side = 1.0;
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = dist(a, b);
        if len < 0.01 {
            continue;
        }
        let (dx, dz) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
        let mut t = carry;
        while t < len {
            let off = (half + 0.8) * side;
            out.push((a.0 + dx * t - dz * off, a.1 + dz * t + dx * off));
            side = -side;
            t += LAMP_EVERY;
        }
        carry = t - len;
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn service_roads_carry_the_same_limit_as_side_streets() {
        assert_eq!(super::RoadClass::Service.limit(), super::RoadClass::Minor.limit());
    }

    use super::super::geo::{Frame, LatLon, lat_lon_of_tile};
    use super::super::mvt::{
        decode,
        testing::{V, tile},
    };
    use super::*;

    pub fn sample() -> (Frame, Map) {
        let (tx, ty) = (4823, 6160);
        let frame = Frame::new(lat_lon_of_tile(tx as f64, ty as f64, 14));
        let buf = tile(&[
            (
                "transportation",
                vec![
                    (
                        2,
                        vec![("class", V::S("minor"))],
                        vec![vec![0, 2048, 2048, 2048, 4096, 2048]],
                    ),
                    (
                        2,
                        vec![("class", V::S("primary"))],
                        vec![vec![2048, 0, 2048, 2048, 2048, 4096]],
                    ),
                ],
            ),
            (
                "transportation_name",
                vec![(
                    2,
                    vec![("name", V::S("Main Street")), ("ref", V::S("US 1;US 9"))],
                    vec![vec![2048, 0, 2048, 4096]],
                )],
            ),
            (
                "building",
                vec![(
                    3,
                    vec![],
                    vec![vec![1000, 1900, 1100, 1900, 1100, 2000, 1000, 2000, 1000, 1900]],
                )],
            ),
        ]);
        let mut map = Map::default();
        map.add_tile(&frame, tx, ty, &decode(&buf, &[]));
        (frame, map)
    }

    #[test]
    fn roads_join_into_a_graph_with_a_crossing() {
        let (frame, map) = sample();
        assert!(!map.segs.is_empty());
        let centre = frame.from_tile(4823, 6160, 4096.0, 2048.0, 2048.0);
        let (_, q, d) = map.nearest_road(centre, 30.0).unwrap();
        assert!(d < 0.01 && dist(q, centre) < 0.01);
        let node = map.nodes.iter().position(|n| dist(*n, centre) < 1.0);
        assert!(
            node.is_some_and(|n| map.edges[n].len() == 4),
            "the crossing joins four ways"
        );
        assert!(!map.lamps.is_empty());
        assert_eq!(map.named[0].refs, "US 1;US 9");
        let _ = LatLon { lat: 0.0, lon: 0.0 };
    }

    #[test]
    fn a_road_cut_at_a_tile_edge_joins_its_other_half_even_when_the_two_tiles_disagree_by_a_step() {
        let (tx, ty) = (4823, 6160);
        let frame = Frame::new(lat_lon_of_tile(tx as f64, ty as f64, 14));
        let road = |line: Vec<i64>| tile(&[("transportation", vec![(2, vec![("class", V::S("minor"))], vec![line])])]);
        let mut map = Map::default();
        // The west tile draws the road into its buffer; the east tile's copy sits one grid step lower.
        map.add_tile(&frame, tx, ty, &decode(&road(vec![1000, 2000, 4160, 2100]), &[]));
        map.add_tile(&frame, tx + 1, ty, &decode(&road(vec![-64, 2099, 3000, 2200]), &[]));
        let west = frame.from_tile(tx, ty, 4096.0, 1000.0, 2000.0);
        let east = frame.from_tile(tx + 1, ty, 4096.0, 3000.0, 2200.0);
        let (line, complete) = map.route(west, east).unwrap();
        assert!(complete, "the route crosses the tile edge");
        assert!(dist(*line.last().unwrap(), east) < 1.0);
    }

    #[test]
    fn a_side_street_ending_on_the_middle_of_another_joins_it_but_not_a_bridge_over_it() {
        let (tx, ty) = (4823, 6160);
        let frame = Frame::new(lat_lon_of_tile(tx as f64, ty as f64, 14));
        let minor = || vec![("class", V::S("minor"))];
        let buf = tile(&[(
            "transportation",
            vec![
                (2, minor(), vec![vec![0, 2048, 4096, 2048]]),
                (2, minor(), vec![vec![1000, 2048, 1000, 3000]]),
                (
                    2,
                    vec![("class", V::S("minor")), ("brunnel", V::S("bridge"))],
                    vec![vec![3000, 2048, 3000, 3000]],
                ),
            ],
        )]);
        let mut map = Map::default();
        map.add_tile(&frame, tx, ty, &decode(&buf, &[]));
        let at = |x: f64, y: f64| frame.from_tile(tx, ty, 4096.0, x, y);
        let (line, complete) = map.route(at(1000.0, 2900.0), at(4000.0, 2048.0)).unwrap();
        assert!(
            complete && line.iter().any(|p| dist(*p, at(1000.0, 2048.0)) < 1.0),
            "through the junction"
        );
        let tee = map
            .nodes
            .iter()
            .position(|n| dist(*n, at(1000.0, 2048.0)) < 0.5)
            .unwrap();
        assert_eq!(map.edges[tee].len(), 3);
        assert!(
            !map.route(at(3000.0, 2900.0), at(4000.0, 2048.0)).unwrap().1,
            "the bridge passes over"
        );
    }

    #[test]
    fn routes_follow_the_roads_round_the_corner() {
        let (frame, map) = sample();
        let west = frame.from_tile(4823, 6160, 4096.0, 200.0, 2060.0);
        let north = frame.from_tile(4823, 6160, 4096.0, 2060.0, 200.0);
        let centre = frame.from_tile(4823, 6160, 4096.0, 2048.0, 2048.0);
        let (line, complete) = map.route(west, north).unwrap();
        assert!(complete);
        assert_eq!(line.first(), Some(&west));
        assert_eq!(line.last(), Some(&north));
        assert!(
            line.iter().any(|p| dist(*p, centre) < 1.0),
            "turns at the crossing: {line:?}"
        );
        let far = (centre.0 + 50_000.0, centre.1);
        let (line, complete) = map.route(west, far).unwrap();
        assert!(!complete, "no roads out there yet");
        assert_eq!(line.last(), Some(&far));
        assert!(map.route(far, west).is_none());
    }

    #[test]
    fn walls_block_sight_and_lamps_light_the_street() {
        let (frame, map) = sample();
        let behind = frame.from_tile(4823, 6160, 4096.0, 1050.0, 1800.0);
        let front = frame.from_tile(4823, 6160, 4096.0, 1050.0, 2048.0);
        let beside = frame.from_tile(4823, 6160, 4096.0, 1400.0, 2048.0);
        assert!(!map.line_of_sight(behind, front));
        assert!(map.line_of_sight(beside, front));
        let on_road = frame.from_tile(4823, 6160, 4096.0, 300.0, 2048.0);
        assert!(map.lamp_distance(on_road, 100.0) < 30.0);
        assert_eq!(map.buildings_near(front, 60.0).len(), 1);
    }
}
