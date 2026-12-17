//! Walking routes around the jungle walls and the structures still standing.
use super::*;

/// How far from its centre a standing tower blocks walking.
pub const TOWER_FOOTPRINT: f32 = 1.2;
/// How far from its centre a Crown blocks walking.
pub const CROWN_FOOTPRINT: f32 = 1.6;
/// A route may hold this many points; a longer one keeps its first legs.
pub const MAX_ROUTE: usize = 12;

const WALL_MARGIN: f32 = 0.45;
const CORNER_OFFSET: f32 = 0.9;
/// Routes and goals stay this far outside a footprint, so a walker on a
/// route is never pressed against the structure it is passing.
const KEEP_OUT: f32 = 0.15;
const GOAL_SLACK: f32 = 0.02;
/// The legs between the eight corners round a structure pass this far
/// outside its footprint.
const CORNER_CLEARANCE: f32 = 0.4;
const OCTAGON: [(f32, f32); 8] = [
    (0.9238795, 0.38268343),
    (0.38268343, 0.9238795),
    (-0.38268343, 0.9238795),
    (-0.9238795, 0.38268343),
    (-0.9238795, -0.38268343),
    (-0.38268343, -0.9238795),
    (0.38268343, -0.9238795),
    (0.9238795, -0.38268343),
];
const MAX_NODES: usize = 512;
const FROM: u16 = u16::MAX;

/// The points to walk through in order, ending on the goal.
#[derive(Clone, Copy, Debug)]
pub struct Route {
    points: [(f32, f32); MAX_ROUTE],
    count: usize,
    goal: (f32, f32),
    /// The walking distance from the start to the goal.
    pub length: f32,
}
impl Route {
    fn direct(from: (f32, f32), goal: (f32, f32)) -> Self {
        let mut points = [goal; MAX_ROUTE];
        points[0] = goal;
        Route {
            points,
            count: 1,
            goal,
            length: gap(from, goal),
        }
    }
    pub fn points(&self) -> &[(f32, f32)] {
        &self.points[..self.count]
    }
    /// The point to walk toward now.
    pub fn next(&self) -> (f32, f32) {
        self.points[0]
    }
    /// Where the route ends: the goal asked for, moved to the nearest
    /// walkable point when it was not one.
    pub fn goal(&self) -> (f32, f32) {
        self.goal
    }
    /// Nothing stands between the start and the goal.
    pub fn is_direct(&self) -> bool {
        self.count == 1
    }
}

/// The walking map of one match: the jungle walls of Clash or Yuletide, or
/// the lane walls of Rush, and a footprint for every structure still
/// standing. Building one works out which corners see one another; a route
/// query reuses that.
#[derive(Clone, Debug)]
pub struct CrownfallPaths {
    map: MapKind,
    pub(super) standing: u32,
    structures: Vec<(f32, f32, f32)>,
    nodes: Vec<(f32, f32)>,
    links: Vec<Corners>,
}

/// A set of route corners, by their place in the list.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Corners([u64; MAX_NODES / 64]);
impl Corners {
    fn insert(&mut self, index: usize) {
        self.0[index / 64] |= 1 << (index % 64);
    }
    fn remove(&mut self, index: usize) {
        self.0[index / 64] &= !(1 << (index % 64));
    }
    fn without(mut self, other: Corners) -> Corners {
        for (word, taken) in self.0.iter_mut().zip(other.0) {
            *word &= !taken;
        }
        self
    }
    fn each(self) -> impl Iterator<Item = usize> {
        self.0.into_iter().enumerate().flat_map(|(at, mut word)| std::iter::from_fn(move || {
            (word != 0).then(|| {
                let index = at * 64 + word.trailing_zeros() as usize;
                word &= word - 1;
                index
            })
        }))
    }
}

fn gap(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
fn segment_gap(from: (f32, f32), to: (f32, f32), point: (f32, f32)) -> f32 {
    let (dx, dz) = (to.0 - from.0, to.1 - from.1);
    let length_sq = dx * dx + dz * dz;
    let along = if length_sq < 1.0e-8 {
        0.0
    } else {
        (((point.0 - from.0) * dx + (point.1 - from.1) * dz) / length_sq).clamp(0.0, 1.0)
    };
    gap((from.0 + dx * along, from.1 + dz * along), point)
}
fn wall_overlap(point: (f32, f32), wall: (f32, f32, f32, f32)) -> f32 {
    let (x0, x1, z0, z1) = wall;
    (point.0 - (x0 - WALL_MARGIN))
        .min(x1 + WALL_MARGIN - point.0)
        .min(point.1 - (z0 - WALL_MARGIN))
        .min(z1 + WALL_MARGIN - point.1)
}

impl CrownfallPaths {
    /// `structures` are `(x, z, footprint)` for each one still standing.
    pub fn new(short: bool, structures: &[(f32, f32, f32)]) -> Self {
        Self::for_map(if short { MapKind::Rush } else { MapKind::Clash }, structures)
    }
    /// Builds the walking map for `map` around its walls and `structures`.
    pub fn for_map(map: MapKind, structures: &[(f32, f32, f32)]) -> Self {
        let layout = MapLayout::get(map);
        let mut paths = CrownfallPaths {
            map,
            standing: 0,
            structures: structures.to_vec(),
            nodes: Vec::new(),
            links: Vec::new(),
        };
        let mut nodes = Vec::with_capacity(MAX_NODES);
        for &(x0, x1, z0, z1) in layout.walls {
            for x in [x0 - CORNER_OFFSET, x1 + CORNER_OFFSET] {
                for z in [z0 - CORNER_OFFSET, z1 + CORNER_OFFSET] {
                    if !nodes.contains(&(x, z)) {
                        nodes.push((x, z));
                    }
                }
            }
        }
        for obb in layout.obb_walls {
            for (x, z) in obb.corners(CORNER_OFFSET) {
                if !nodes.iter().any(|&other| gap(other, (x, z)) < 0.25) {
                    nodes.push((x, z));
                }
            }
        }
        for &(x, z, footprint) in structures {
            let radius = (footprint + CORNER_CLEARANCE) / OCTAGON[0].0;
            for (dx, dz) in OCTAGON {
                nodes.push((x + dx * radius, z + dz * radius));
            }
        }
        nodes.retain(|&node| paths.in_bounds(node) && !paths.off_route(node));
        nodes.truncate(MAX_NODES);
        let mut links = vec![Corners::default(); nodes.len()];
        for a in 0..nodes.len() {
            for b in a + 1..nodes.len() {
                if paths.sight(nodes[a], nodes[b], false) {
                    links[a].insert(b);
                    links[b].insert(a);
                }
            }
        }
        paths.nodes = nodes;
        paths.links = links;
        paths
    }
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    fn in_bounds(&self, point: (f32, f32)) -> bool {
        MapLayout::get(self.map).in_bounds(point)
    }
    fn into_bounds(&self, point: (f32, f32)) -> (f32, f32) {
        MapLayout::get(self.map).clamp_bounds(point)
    }
    fn off_route(&self, point: (f32, f32)) -> bool {
        MapLayout::get(self.map).in_wall(point.0, point.1, WALL_MARGIN)
            || self
                .structures
                .iter()
                .any(|&(x, z, footprint)| gap(point, (x, z)) < footprint + KEEP_OUT)
    }
    /// A walker cannot stand here: inside a wall, inside a footprint or
    /// beyond the edge of the map.
    pub fn blocked(&self, point: (f32, f32)) -> bool {
        !self.in_bounds(point)
            || MapLayout::get(self.map).in_wall(point.0, point.1, WALL_MARGIN)
            || self
                .structures
                .iter()
                .any(|&(x, z, footprint)| gap(point, (x, z)) < footprint)
    }
    /// Whether a straight walk from `from` to `to` is open. With `leaving`,
    /// whatever `from` already stands against or inside only blocks a walk
    /// further into it, so a walker pressed to a wall can still set out.
    fn sight(&self, from: (f32, f32), to: (f32, f32), leaving: bool) -> bool {
        let layout = MapLayout::get(self.map);
        for &wall in layout.walls {
            let mut margin = WALL_MARGIN;
            if leaving {
                let overlap = wall_overlap(from, wall);
                if overlap > 0.0 {
                    margin -= overlap + 0.001;
                }
            }
            if segment_crosses_wall(from, to, wall, margin) {
                return false;
            }
        }
        for obb in layout.obb_walls {
            let mut margin = WALL_MARGIN;
            if leaving {
                let overlap = obb.overlap(from.0, from.1, WALL_MARGIN);
                if overlap > 0.0 {
                    margin -= overlap + 0.001;
                }
            }
            if obb.segment_crosses(from, to, margin) {
                return false;
            }
        }
        for &(x, z, footprint) in &self.structures {
            let mut radius = footprint + KEEP_OUT;
            if leaving {
                radius = radius.min(gap(from, (x, z)) - 0.001);
            }
            if radius > 0.0 && segment_gap(from, to, (x, z)) < radius {
                return false;
            }
        }
        true
    }
    /// Whether a walker at `from` can walk straight to `to`.
    pub fn clear(&self, from: (f32, f32), to: (f32, f32)) -> bool {
        self.sight(from, to, true)
    }
    /// The nearest point to `point` a route may end on. A point at the very
    /// centre of a structure moves out toward `toward`.
    pub fn walkable(&self, point: (f32, f32), toward: (f32, f32)) -> (f32, f32) {
        let layout = MapLayout::get(self.map);
        let mut point = self.into_bounds(point);
        for _ in 0..2 {
            point = layout.walk_target(point);
            for &(x, z, footprint) in &self.structures {
                let reach = footprint + KEEP_OUT + GOAL_SLACK;
                let (dx, dz) = (point.0 - x, point.1 - z);
                let distance = dx.hypot(dz);
                if distance >= footprint + KEEP_OUT {
                    continue;
                }
                let (dx, dz, distance) = if distance > 0.001 {
                    (dx, dz, distance)
                } else {
                    let (tx, tz) = (toward.0 - x, toward.1 - z);
                    let away = tx.hypot(tz);
                    if away > 0.001 { (tx, tz, away) } else { (-x.signum(), 0.0, 1.0) }
                };
                point = (x + dx / distance * reach, z + dz / distance * reach);
            }
            point = self.into_bounds(point);
        }
        point
    }
    /// Where a walker who moved from `before` to `at` ends up once the
    /// structures have had their say: outside every footprint.
    pub fn keep_out(&self, at: (f32, f32), before: (f32, f32)) -> (f32, f32) {
        let mut at = at;
        for &(x, z, footprint) in &self.structures {
            let (mut dx, mut dz) = (at.0 - x, at.1 - z);
            let mut distance = dx.hypot(dz);
            if distance >= footprint {
                continue;
            }
            if distance < 0.001 {
                (dx, dz) = (before.0 - x, before.1 - z);
                distance = dx.hypot(dz);
            }
            if distance < 0.001 {
                (dx, dz, distance) = (-x.signum(), 0.0, 1.0);
            }
            at = (x + dx / distance * footprint, z + dz / distance * footprint);
        }
        at
    }
    /// Where a walker at `from` ordered to `to` stands after walking
    /// `distance` along the route, stopping on the goal. Client prediction
    /// walks its champion with this.
    pub fn walk_along(&self, from: (f32, f32), to: (f32, f32), distance: f32) -> (f32, f32) {
        let route = self.route(from, to);
        let mut at = from;
        let mut left = distance.max(0.0);
        for &point in route.points() {
            let leg = gap(at, point);
            if leg > left {
                let share = if leg > 0.0 { left / leg } else { 0.0 };
                return (at.0 + (point.0 - at.0) * share, at.1 + (point.1 - at.1) * share);
            }
            left -= leg;
            at = point;
        }
        at
    }
    /// The shortest walk from `from` to `to` round the walls and the
    /// structures. A goal nobody can stand on is moved to the nearest point
    /// that can be stood on first.
    pub fn route(&self, from: (f32, f32), to: (f32, f32)) -> Route {
        let goal = self.walkable(to, from);
        if self.sight(from, goal, true) {
            return Route::direct(from, goal);
        }
        let count = self.nodes.len();
        let mut cost = [f32::INFINITY; MAX_NODES];
        let mut previous = [FROM; MAX_NODES];
        let mut open = Corners::default();
        let mut closed = Corners::default();
        let mut goal_cost = f32::INFINITY;
        let mut goal_previous = FROM;
        for (index, &node) in self.nodes.iter().enumerate() {
            if self.sight(from, node, true) {
                cost[index] = gap(from, node);
                open.insert(index);
            }
        }
        loop {
            let mut best = None;
            let mut best_total = f32::INFINITY;
            for index in open.each() {
                let total = cost[index] + gap(self.nodes[index], goal);
                // Equal routes pass a structure on the same side for both
                // teams: the map mirrors in x, so the tie goes by z.
                if total < best_total
                    || total == best_total
                        && best.is_some_and(|other: usize| self.nodes[index].1 > self.nodes[other].1)
                {
                    best = Some(index);
                    best_total = total;
                }
            }
            let Some(index) = best.filter(|_| best_total < goal_cost) else { break };
            open.remove(index);
            closed.insert(index);
            let node = self.nodes[index];
            for other in self.links[index].without(closed).each() {
                let through = cost[index] + gap(node, self.nodes[other]);
                if through < cost[other] {
                    cost[other] = through;
                    previous[other] = index as u16;
                    open.insert(other);
                }
            }
            let through = cost[index] + gap(node, goal);
            if through < goal_cost && self.sight(node, goal, false) {
                goal_cost = through;
                goal_previous = index as u16;
            }
        }
        if goal_previous == FROM {
            return Route::direct(from, goal);
        }
        let mut reversed = [0u16; MAX_NODES];
        let mut legs = 0;
        let mut index = goal_previous;
        while index != FROM && legs < count {
            reversed[legs] = index;
            legs += 1;
            index = previous[index as usize];
        }
        let mut route = Route {
            points: [goal; MAX_ROUTE],
            count: 0,
            goal,
            length: goal_cost,
        };
        for &index in reversed[..legs].iter().rev() {
            let node = self.nodes[index as usize];
            // Standing on a corner already, the walk starts with the next leg.
            if route.count == 0 && gap(from, node) < GOAL_SLACK {
                continue;
            }
            if route.count == MAX_ROUTE - 1 {
                break;
            }
            route.points[route.count] = node;
            route.count += 1;
        }
        route.points[route.count] = goal;
        route.count += 1;
        route
    }
}

impl PetArena {
    pub(super) fn standing_structures_for_layout(layout: &MapLayout, towers: &[Tower]) -> (u32, Vec<(f32, f32, f32)>) {
        let mut standing = 0;
        let mut structures = Vec::with_capacity(towers.len() + 2);
        for (index, tower) in towers.iter().enumerate() {
            if tower.hp > 0.0 {
                standing |= 1 << index.min(31);
                structures.push((tower.x, tower.z, TOWER_FOOTPRINT));
            }
        }
        for (x, z) in layout.crowns {
            structures.push((x, z, CROWN_FOOTPRINT));
        }
        (standing, structures)
    }
    pub(super) fn standing_structures_for(map: MapKind, towers: &[Tower]) -> (u32, Vec<(f32, f32, f32)>) {
        Self::standing_structures_for_layout(MapLayout::get(map), towers)
    }
    pub(super) fn standing_structures(towers: &[Tower]) -> (u32, Vec<(f32, f32, f32)>) {
        Self::standing_structures_for(MapKind::Clash, towers)
    }
    pub(super) fn build_paths_for_layout(layout: &MapLayout, towers: &[Tower]) -> CrownfallPaths {
        let (standing, structures) = Self::standing_structures_for_layout(layout, towers);
        let mut paths = CrownfallPaths::for_map(layout.kind, &structures);
        paths.standing = standing;
        paths
    }
    pub(super) fn build_paths_for_map(map: MapKind, towers: &[Tower]) -> CrownfallPaths {
        Self::build_paths_for_layout(MapLayout::get(map), towers)
    }
    pub(super) fn build_paths(short: bool, towers: &[Tower]) -> CrownfallPaths {
        Self::build_paths_for_map(if short { MapKind::Rush } else { MapKind::Clash }, towers)
    }
    /// The walking map follows the towers: one that falls stops blocking.
    pub(super) fn refresh_paths(&mut self) {
        let standing = self.towers.iter().enumerate()
            .filter(|(_, tower)| tower.hp > 0.0)
            .fold(0u32, |mask, (index, _)| mask | 1 << index.min(31));
        if standing != self.paths.standing {
            self.paths = Self::build_paths_for_layout(self.layout(), &self.towers);
        }
    }
}
