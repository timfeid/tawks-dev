//! Arena geometry: walls, lanes, spawns and the walking path helpers.
use super::*;
use std::sync::LazyLock;

/// The five Crownfall arena maps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MapKind {
    Clash,
    Rush,
    Yuletide,
    Summit,
    CrownTrain,
}
impl MapKind {
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "clash" => Some(Self::Clash),
            "rush" => Some(Self::Rush),
            "yuletide" => Some(Self::Yuletide),
            "summit" => Some(Self::Summit),
            "crown_train" | "crowntrain" => Some(Self::CrownTrain),
            _ => None,
        }
    }
    pub fn from_key(key: &str) -> Option<Self> {
        if key == KEYS[1] {
            Some(Self::Clash)
        } else if one_lane(key) {
            Some(Self::Rush)
        } else if key == YULE_KEY {
            Some(Self::Yuletide)
        } else if key == SUMMIT_KEY {
            Some(Self::Summit)
        } else if key == TRAIN_KEY {
            Some(Self::CrownTrain)
        } else {
            None
        }
    }
    pub fn is_short(self) -> bool {
        self == Self::Rush
    }
    pub fn is_yule_valley(self) -> bool {
        matches!(self, Self::Yuletide | Self::Summit)
    }
    pub fn is_crown_train(self) -> bool {
        self == Self::CrownTrain
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Clash => "Clash",
            Self::Rush => "Showdown",
            Self::Yuletide => "Market",
            Self::Summit => "Summit 5v5",
            Self::CrownTrain => "Crown Train 5v5",
        }
    }
}

/// Half-extents of the hexagonal Crownfall Yuletide / Summit Alpine Valley (`x ∈ [-78, +78], z ∈ [-56, +56]`,
/// with the NW Top-Left and SE Bottom-Right corners beveled parallel to the SW↔NE Mid Lane).
pub const YULE_HALF_X: f32 = 78.0;
pub const YULE_HALF_Z: f32 = 56.0;
/// Largest half-extent (`max(YULE_HALF_X, YULE_HALF_Z)`) used for square minimap backing & camera/fog span.
pub const YULE_HALF_EXTENT: f32 = YULE_HALF_X;
/// Unit tangent along the SW↔NE Mid Lane (`(-51, 32) -> (51, -32)`), parallel to the NW & SE hexagon edges.
pub const YULE_HEX_TX: f32 = 0.8470644;
pub const YULE_HEX_TZ: f32 = -0.5314912;
/// Unit outward normal (pointing SE) of the NW & SE hexagonal diagonal cliff faces, perpendicular to Mid Lane.
pub const YULE_HEX_NX: f32 = 0.5314912;
pub const YULE_HEX_NZ: f32 = 0.8470644;
/// Bevy Y-rotation aligning local `+X` along `(YULE_HEX_TX, YULE_HEX_TZ)` (`atan2(64.0, 102.0)`).
pub const YULE_HEX_YAW: f32 = 0.560417;
/// Diagonal half-space bound `|x * YULE_HEX_NX + z * YULE_HEX_NZ| <= YULE_HEX_DIAG_LIMIT` slicing
/// the NW and SE corners into a true 6-sided diagonal hexagon.
pub const YULE_HEX_DIAG_LIMIT: f32 = 63.0;

/// Signed distance (`<= 0` inside) to the 6-sided Snowdrift hexagon boundary.
pub fn yule_hex_signed_distance(x: f32, z: f32) -> f32 {
    let dx = x.abs() - YULE_HALF_X;
    let dz = z.abs() - YULE_HALF_Z;
    let dd = (x * YULE_HEX_NX + z * YULE_HEX_NZ).abs() - YULE_HEX_DIAG_LIMIT;
    dx.max(dz).max(dd)
}

/// Whether `(x, z)` lies inside the playable 6-sided Snowdrift hexagon.
pub fn yule_in_hex_bounds(x: f32, z: f32) -> bool {
    yule_hex_signed_distance(x, z) <= 0.0
}

/// Clamps `(x, z)` inside the 6-sided Snowdrift hexagon, inset by `inset` meters on every edge.
pub fn yule_clamp_hex_bounds_inset(x: f32, z: f32, inset: f32) -> (f32, f32) {
    let hx = (YULE_HALF_X - inset).max(1.0);
    let hz = (YULE_HALF_Z - inset).max(1.0);
    let diag = (YULE_HEX_DIAG_LIMIT - inset).max(1.0);
    let mut cx = x.clamp(-hx, hx);
    let mut cz = z.clamp(-hz, hz);
    let s = cx * YULE_HEX_NX + cz * YULE_HEX_NZ;
    if s.abs() > diag {
        let excess = s - s.signum() * diag;
        cx = (cx - excess * YULE_HEX_NX).clamp(-hx, hx);
        cz = (cz - excess * YULE_HEX_NZ).clamp(-hz, hz);
    }
    (cx, cz)
}

/// Clamps `(x, z)` onto the playable 6-sided Snowdrift hexagon.
pub fn yule_clamp_hex_bounds(x: f32, z: f32) -> (f32, f32) {
    yule_clamp_hex_bounds_inset(x, z, 0.0)
}
pub const SHORT_HALF_LENGTH: f32 = 72.0;

/// Auto-scaling single-lane Showdown dimensions `(half_length, half_width)` by players per side (`1..`).
/// 3v3 stays at the canonical `(72.0, 16.5)`; 1v1 is compact `(54.0, 12.5)`; 5v5 opens up to `(88.0, 21.5)`.
pub fn showdown_dims(side: usize) -> (f32, f32) {
    match side {
        0 | 1 => (54.0, 12.5),
        2 => (62.0, 14.5),
        3 => (SHORT_HALF_LENGTH, SHORT_HALF_WIDTH),
        4 => (80.0, 19.0),
        5 => (88.0, 21.5),
        n => (88.0 + 8.0 * (n - 5) as f32, 21.5 + 2.5 * (n - 5) as f32),
    }
}

/// Half-extents of the 5v5 Crown Train Alpine Canyon (`x ∈ [-116, +116], z ∈ [-64, +64]`).
pub const TRAIN_HALF_X: f32 = 116.0;
pub const TRAIN_HALF_Z: f32 = 64.0;
pub const TRAIN_RAIL_HALF_X: f32 = 102.0;
pub const TRAIN_RAIL_AMP_Z: f32 = 16.0;
/// Checkpoint Gate rail positions `±s` (`tier 0` Outer, `tier 1` Inner).
pub const TRAIN_GATE_S: [f32; 2] = [0.34, 0.68];
/// Single contested high-ground objective ("Summit Overlook Beacon") north of Summit Crossing.
pub const TRAIN_BEACON_POS: (f32, f32) = (0.0, -24.0);

/// Parametric S-curve point along the Crown Train alpine rail (`s ∈ [-1.0, 1.0]`, Blue → Red).
pub fn train_rail_point(s: f32) -> (f32, f32) {
    let s = s.clamp(-1.0, 1.0);
    let x = s * TRAIN_RAIL_HALF_X;
    let z = (s * std::f32::consts::PI).sin() * TRAIN_RAIL_AMP_Z;
    (x, z)
}

/// Unit tangent `(dx, dz)` along the Crown Train rail pointing Blue → Red (`+s`).
pub fn train_rail_tangent(s: f32) -> (f32, f32) {
    let s = s.clamp(-1.0, 1.0);
    let dx = TRAIN_RAIL_HALF_X;
    let dz = (s * std::f32::consts::PI).cos() * std::f32::consts::PI * TRAIN_RAIL_AMP_Z;
    let len = dx.hypot(dz).max(1.0e-4);
    (dx / len, dz / len)
}

/// Approximate arc-length of the Crown Train rail from `s = -1.0` to `s = +1.0`.
pub const TRAIN_RAIL_LENGTH: f32 = 214.0;

/// Closest point on the Crown Train rail, returning `(s ∈ [-1.0, 1.0], distance)`.
pub fn train_rail_closest(point: (f32, f32)) -> (f32, f32) {
    let mut best_s = (point.0 / TRAIN_RAIL_HALF_X).clamp(-1.0, 1.0);
    let mut best_d2 = f32::MAX;
    for step in 0..=48 {
        let s = -1.0 + 2.0 * (step as f32 / 48.0);
        let p = train_rail_point(s);
        let d2 = (point.0 - p.0).powi(2) + (point.1 - p.1).powi(2);
        if d2 < best_d2 {
            best_d2 = d2;
            best_s = s;
        }
    }
    let mut span = 2.0 / 48.0;
    for _ in 0..5 {
        for dir in [-1.0_f32, 1.0] {
            let cand = (best_s + dir * span).clamp(-1.0, 1.0);
            let p = train_rail_point(cand);
            let d2 = (point.0 - p.0).powi(2) + (point.1 - p.1).powi(2);
            if d2 < best_d2 {
                best_d2 = d2;
                best_s = cand;
            }
        }
        span *= 0.5;
    }
    (best_s, best_d2.sqrt())
}

/// Symmetric alpine canyon ridge walls creating flank alleys around the rail and Summit Overlook.
pub const TRAIN_WALLS: [(f32, f32, f32, f32); 4] = [
    (-66.0, -42.0, -31.0, -27.5),
    (-20.0, -6.0, 24.5, 28.0),
    (6.0, 20.0, -28.0, -24.5),
    (42.0, 66.0, 27.5, 31.0),
];

/// Fourteen symmetric snow-pile ambush pockets along the Crown Train rail bends & flank trails.
pub const TRAIN_BRUSH: [(f32, f32); 14] = [
    (-76.0, 12.0),
    (-56.0, -40.0),
    (-56.0, 12.0),
    (-34.0, 2.0),
    (-18.0, -24.0),
    (-16.0, 38.0),
    (-8.0, 12.5),
    (8.0, -12.5),
    (16.0, -38.0),
    (18.0, 24.0),
    (34.0, -2.0),
    (56.0, -12.0),
    (56.0, 40.0),
    (76.0, -12.0),
];

/// Scale factor `(scale_x, scale_z)` relative to canonical 3v3 Showdown `(72.0, 16.5)`.
pub fn showdown_scale(side: usize) -> (f32, f32) {
    let (hx, hz) = showdown_dims(side);
    (hx / SHORT_HALF_LENGTH, hz / SHORT_HALF_WIDTH)
}

/// Legacy compatibility helper; Yuletide uses parametric 2D lanes (`yule_lane_point`).
pub fn yule_lane_z(lane: usize, x: f32) -> f32 {
    if lane >= 2 {
        return 0.0;
    }
    let sign = if lane == 0 { -1.0 } else { 1.0 };
    let t = x.clamp(-64.5, 64.5) / 64.5;
    let c = (t * std::f32::consts::FRAC_PI_2).cos();
    sign * (44.5 - 14.0 * c * c)
}

// Hexagonal perimeter lane geometry (Lane 0: Blue SW -> West straight -> Fillet 1 -> NW diagonal
// parallel to Mid Lane -> Fillet 2 -> North straight -> Red NE; Lane 1 is its exact `(-x, -z)` mirror).
const YULE_LANE_FILLET_R: f32 = 9.0;
const YULE_LANE_ALPHA1: f32 = 1.0103786; // acos(-YULE_HEX_TZ)
const YULE_LANE_ALPHA2: f32 = 0.5604176; // acos(YULE_HEX_TX)
const YULE_LANE_O1: (f32, f32) = (-55.5, -14.169233);
const YULE_LANE_A1_Z: f32 = -14.169233;
const YULE_LANE_B1: (f32, f32) = (-60.283424, -21.792822);
const YULE_LANE_B2_X: f32 = -21.50409;
const YULE_LANE_O2: (f32, f32) = (-21.50409, -35.5);

const YULE_LANE_SEG1: f32 = 12.5; // (-61, 41) -> (-64.5, 29)
const YULE_LANE_SEG2: f32 = 43.169233; // z: +29.0 -> -14.169233
const YULE_LANE_SEG3: f32 = YULE_LANE_FILLET_R * YULE_LANE_ALPHA1; // NW-West fillet arc
const YULE_LANE_SEG4: f32 = 40.134003; // NW diagonal straight B1 -> A2 (parallel to Mid Lane)
const YULE_LANE_SEG5: f32 = YULE_LANE_FILLET_R * YULE_LANE_ALPHA2; // NW-North fillet arc
const YULE_LANE_SEG6: f32 = 71.50409; // x: -21.50409 -> +50.0
const YULE_LANE_SEG7: f32 = 11.543396; // (50, -44.5) -> (61, -41)
pub(super) const YULE_LANE_LENGTH: f32 = YULE_LANE_SEG1
    + YULE_LANE_SEG2
    + YULE_LANE_SEG3
    + YULE_LANE_SEG4
    + YULE_LANE_SEG5
    + YULE_LANE_SEG6
    + YULE_LANE_SEG7;

fn yule_lane0_point(t: f32) -> (f32, f32) {
    let mut s = t.clamp(0.0, 1.0) * YULE_LANE_LENGTH;
    if s <= YULE_LANE_SEG1 {
        let u = s / YULE_LANE_SEG1;
        return (-61.0 - 3.5 * u, 41.0 - 12.0 * u);
    }
    s -= YULE_LANE_SEG1;
    if s <= YULE_LANE_SEG2 {
        return (-64.5, 29.0 - s);
    }
    s -= YULE_LANE_SEG2;
    if s <= YULE_LANE_SEG3 {
        let theta = std::f32::consts::PI + s / YULE_LANE_FILLET_R;
        return (
            YULE_LANE_O1.0 + YULE_LANE_FILLET_R * theta.cos(),
            YULE_LANE_O1.1 + YULE_LANE_FILLET_R * theta.sin(),
        );
    }
    s -= YULE_LANE_SEG3;
    if s <= YULE_LANE_SEG4 {
        return (
            YULE_LANE_B1.0 + s * YULE_HEX_TX,
            YULE_LANE_B1.1 + s * YULE_HEX_TZ,
        );
    }
    s -= YULE_LANE_SEG4;
    if s <= YULE_LANE_SEG5 {
        let theta = 3.0 * std::f32::consts::FRAC_PI_2 - YULE_LANE_ALPHA2 + s / YULE_LANE_FILLET_R;
        return (
            YULE_LANE_O2.0 + YULE_LANE_FILLET_R * theta.cos(),
            YULE_LANE_O2.1 + YULE_LANE_FILLET_R * theta.sin(),
        );
    }
    s -= YULE_LANE_SEG5;
    if s <= YULE_LANE_SEG6 {
        return (YULE_LANE_B2_X + s, -44.5);
    }
    s -= YULE_LANE_SEG6;
    let u = s / YULE_LANE_SEG7;
    (50.0 + 11.0 * u, -44.5 + 3.5 * u)
}

/// Parametric 2D centerline point along a Crownfall Yuletide lane (`t ∈ [0.0, 1.0]`, Blue → Red).
/// Lane 0 runs through the North Hexagonal Mountain Pass; Lane 1 is its exact `(-x, -z)` mirror through the South Village Boulevard.
pub fn yule_lane_point(lane: usize, t: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    if lane == 1 {
        let (x, z) = yule_lane0_point(1.0 - t);
        (-x, -z)
    } else {
        yule_lane0_point(t)
    }
}

fn yule_lane0_closest(point: (f32, f32)) -> (f32, f32) {
    let mut best_dist = f32::INFINITY;
    let mut best_s = 0.0_f32;
    let mut consider = |cx: f32, cz: f32, s: f32| {
        let d = (point.0 - cx).hypot(point.1 - cz);
        if d < best_dist {
            best_dist = d;
            best_s = s;
        }
    };
    let s1 = YULE_LANE_SEG1;
    let s2 = s1 + YULE_LANE_SEG2;
    let s3 = s2 + YULE_LANE_SEG3;
    let s4 = s3 + YULE_LANE_SEG4;
    let s5 = s4 + YULE_LANE_SEG5;
    let s6 = s5 + YULE_LANE_SEG6;

    // Segment 1: (-61, 41) -> (-64.5, 29)
    let u1 = (((point.0 + 61.0) * -3.5 + (point.1 - 41.0) * -12.0) / 156.25).clamp(0.0, 1.0);
    consider(-61.0 - 3.5 * u1, 41.0 - 12.0 * u1, u1 * YULE_LANE_SEG1);
    // Segment 2: (-64.5, 29) -> (-64.5, A1_Z)
    let z2 = point.1.clamp(YULE_LANE_A1_Z, 29.0);
    consider(-64.5, z2, s1 + (29.0 - z2));
    // Segment 3: Fillet 1 arc around O1, theta in [PI, PI + ALPHA1]
    let mut th1 = (point.1 - YULE_LANE_O1.1).atan2(point.0 - YULE_LANE_O1.0);
    if th1 < std::f32::consts::FRAC_PI_4 {
        th1 += std::f32::consts::TAU;
    }
    let th1 = th1.clamp(std::f32::consts::PI, std::f32::consts::PI + YULE_LANE_ALPHA1);
    consider(
        YULE_LANE_O1.0 + YULE_LANE_FILLET_R * th1.cos(),
        YULE_LANE_O1.1 + YULE_LANE_FILLET_R * th1.sin(),
        s2 + YULE_LANE_FILLET_R * (th1 - std::f32::consts::PI),
    );
    // Segment 4: NW diagonal straight B1 -> A2
    let u4 = ((point.0 - YULE_LANE_B1.0) * YULE_HEX_TX
        + (point.1 - YULE_LANE_B1.1) * YULE_HEX_TZ)
        .clamp(0.0, YULE_LANE_SEG4);
    consider(
        YULE_LANE_B1.0 + u4 * YULE_HEX_TX,
        YULE_LANE_B1.1 + u4 * YULE_HEX_TZ,
        s3 + u4,
    );
    // Segment 5: Fillet 2 arc around O2, theta in [3*PI/2 - ALPHA2, 3*PI/2]
    let mut th2 = (point.1 - YULE_LANE_O2.1).atan2(point.0 - YULE_LANE_O2.0);
    if th2 < std::f32::consts::FRAC_PI_4 {
        th2 += std::f32::consts::TAU;
    }
    let th2_start = 3.0 * std::f32::consts::FRAC_PI_2 - YULE_LANE_ALPHA2;
    let th2 = th2.clamp(th2_start, 3.0 * std::f32::consts::FRAC_PI_2);
    consider(
        YULE_LANE_O2.0 + YULE_LANE_FILLET_R * th2.cos(),
        YULE_LANE_O2.1 + YULE_LANE_FILLET_R * th2.sin(),
        s4 + YULE_LANE_FILLET_R * (th2 - th2_start),
    );
    // Segment 6: (B2_X, -44.5) -> (+50, -44.5)
    let x6 = point.0.clamp(YULE_LANE_B2_X, 50.0);
    consider(x6, -44.5, s5 + (x6 - YULE_LANE_B2_X));
    // Segment 7: (+50, -44.5) -> (+61, -41)
    let u7 = (((point.0 - 50.0) * 11.0 + (point.1 + 44.5) * 3.5) / 133.25).clamp(0.0, 1.0);
    consider(50.0 + 11.0 * u7, -44.5 + 3.5 * u7, s6 + u7 * YULE_LANE_SEG7);
    ((best_s / YULE_LANE_LENGTH).clamp(0.0, 1.0), best_dist)
}

/// Closest normalized lane progress `t ∈ [0.0, 1.0]` along a Crownfall Yuletide lane.
pub fn yule_lane_progress(lane: usize, point: (f32, f32)) -> f32 {
    if lane == 1 {
        1.0 - yule_lane0_closest((-point.0, -point.1)).0
    } else {
        yule_lane0_closest(point).0
    }
}

/// Euclidean distance from `point` to the centerline of a Crownfall Yuletide lane.
pub fn yule_lane_distance(lane: usize, point: (f32, f32)) -> f32 {
    if lane == 1 {
        yule_lane0_closest((-point.0, -point.1)).1
    } else {
        yule_lane0_closest(point).1
    }
}

/// Unit NNW→SSE flow axis of the Frozen River passing through both lane midpoints (`±41.37, ±44.5`) and `(0, 0)`.
pub const YULE_RIVER_DIR: (f32, f32) = (0.68084, 0.73243);
/// Angle (radians) of the SSE river mouth (`atan2(44.5, 41.367)`).
pub const YULE_RIVER_ANGLE: f32 = 0.8219;

/// Perpendicular meander offset of the Yuletide Frozen River around the NNW→SSE river axis.
pub fn yule_river_center_offset(diag_s: f32) -> f32 {
    2.0 * (diag_s * 0.095).sin()
}

/// Organic wider shoreline radius of Market's central frozen Rift lake.
/// Flairs smoothly into the NNW and SSE river mouths while leaving dry snowy shore
/// around the 4 central lakeside chalets.
pub fn yule_pond_radius(angle: f32) -> f32 {
    let river_mouth = (angle - YULE_RIVER_ANGLE).cos().powi(8);
    let horiz = angle.cos().powi(2);
    let cardinal = (angle * 4.0).cos() * 0.5 + 0.5;
    let wave = 0.52 * (angle * 3.0 + 0.4).sin()
        + 0.30 * (angle * 5.0 - 0.7).cos()
        + 0.18 * (angle * 2.0 + 1.1).cos();
    10.0 + 2.2 * horiz + 4.4 * river_mouth - 1.35 * cardinal + wave * (1.0 - 0.55 * cardinal)
}

/// Whether `(x, z)` sits on Market's sliding central frozen Rift pond.
pub fn yule_on_rift_pond(x: f32, z: f32) -> bool {
    x.hypot(z) <= yule_pond_radius(z.atan2(x))
}

/// Whether `(x, z)` lies on the winding NNW-SSE Market Frozen River or central sliding Rift pond.
pub fn yule_on_river(x: f32, z: f32) -> bool {
    let diag_s = x * YULE_RIVER_DIR.0 + z * YULE_RIVER_DIR.1;
    let perp = x * YULE_RIVER_DIR.1 - z * YULE_RIVER_DIR.0;
    (perp - yule_river_center_offset(diag_s)).abs() <= 3.8 || yule_on_rift_pond(x, z)
}

/// Uniform horizontal scale expanding the beloved classic Yuletide Alpine Valley (`156 × 112 m`)
/// up to `256 m` wide (`256 × 183.8 m`, `x ∈ [-128, +128]`, `z ∈ [-91.9, +91.9]`) for 5v5 Snowdrift Summit!
pub const SUMMIT_SCALE: f32 = 128.0 / YULE_HALF_X;
/// Half-width (`128 m`, total width `256 m`) of the scaled Snowdrift Summit 5v5 valley.
pub const SUMMIT_HALF: f32 = YULE_HALF_X * SUMMIT_SCALE;
/// Half-depth (`91.9 m`) of the scaled Snowdrift Summit 5v5 hexagonal valley.
pub const SUMMIT_HALF_Z: f32 = YULE_HALF_Z * SUMMIT_SCALE;
/// Unit NNW→SSE flow axis of Summit's winding Frozen River (identical to classic Yuletide).
pub const SUMMIT_RIVER_DIR: (f32, f32) = YULE_RIVER_DIR;
/// Classic NW Frozen River Pit location for the Summit 5v5 Crown Rift, scaled to `256 m` width.
pub const SUMMIT_RIFT_POS: (f32, f32) = (-16.0 * SUMMIT_SCALE, -17.5 * SUMMIT_SCALE);
/// Exact `(-x, -z)` SE Frozen River Pit mirror at the bottom for the Glacier Drake ("Frostwyrm")!
pub const SUMMIT_DRAKE_POS: (f32, f32) = (16.0 * SUMMIT_SCALE, 17.5 * SUMMIT_SCALE);
/// Radius of Summit's NW Rift Pit & SE Glacier Drake Pit icy basins.
pub const SUMMIT_PIT_RADIUS: f32 = RIFT_RADIUS * 1.15;
/// Scenic NW & SE corner overlooks on Summit.
pub const SUMMIT_ALCOVES: [(f32, f32); 2] = [(-60.0 * SUMMIT_SCALE, -40.0 * SUMMIT_SCALE), (60.0 * SUMMIT_SCALE, 40.0 * SUMMIT_SCALE)];
/// Legacy base gate list (unused on classic-scaled Whistler village arches).
pub const SUMMIT_BASE_GATES: [(f32, f32, f32); 6] = [
    (-64.5 * SUMMIT_SCALE, 23.5 * SUMMIT_SCALE, 0.0),
    (-51.0 * SUMMIT_SCALE, 32.0 * SUMMIT_SCALE, YULE_HEX_YAW),
    (-43.0 * SUMMIT_SCALE, 44.5 * SUMMIT_SCALE, std::f32::consts::FRAC_PI_2),
    (43.0 * SUMMIT_SCALE, -44.5 * SUMMIT_SCALE, std::f32::consts::FRAC_PI_2),
    (51.0 * SUMMIT_SCALE, -32.0 * SUMMIT_SCALE, YULE_HEX_YAW),
    (64.5 * SUMMIT_SCALE, -23.5 * SUMMIT_SCALE, 0.0),
];

/// Whether `(x, z)` lies inside the `256 m`-wide scaled hexagonal Snowdrift Summit arena.
pub fn summit_in_bounds(x: f32, z: f32) -> bool {
    yule_in_hex_bounds(x / SUMMIT_SCALE, z / SUMMIT_SCALE)
}

/// Clamps `(x, z)` inside the `256 m`-wide scaled hexagonal Summit arena, inset by `inset` meters.
pub fn summit_clamp_bounds_inset(x: f32, z: f32, inset: f32) -> (f32, f32) {
    let (ux, uz) = yule_clamp_hex_bounds_inset(x / SUMMIT_SCALE, z / SUMMIT_SCALE, inset / SUMMIT_SCALE);
    (ux * SUMMIT_SCALE, uz * SUMMIT_SCALE)
}

/// Clamps `(x, z)` onto the `256 m`-wide scaled hexagonal Summit arena.
pub fn summit_clamp_bounds(x: f32, z: f32) -> (f32, f32) {
    summit_clamp_bounds_inset(x, z, 0.0)
}

/// Whether `(x, z)` lies inside Summit's NW Frozen River Pit pond (centered at `SUMMIT_RIFT_POS`).
pub fn summit_on_rift_pond(x: f32, z: f32) -> bool {
    (x - SUMMIT_RIFT_POS.0).hypot(z - SUMMIT_RIFT_POS.1) <= SUMMIT_PIT_RADIUS
}

/// Whether `(x, z)` lies inside Summit's SE Glacier Drake Pit pond (centered at `SUMMIT_DRAKE_POS`).
pub fn summit_on_drake_pond(x: f32, z: f32) -> bool {
    (x - SUMMIT_DRAKE_POS.0).hypot(z - SUMMIT_DRAKE_POS.1) <= SUMMIT_PIT_RADIUS
}

/// Whether `(x, z)` lies on Summit's scaled winding NNW→SSE frozen river or either objective pit.
pub fn summit_on_river(x: f32, z: f32) -> bool {
    let (ux, uz) = (x / SUMMIT_SCALE, z / SUMMIT_SCALE);
    let diag_s = ux * YULE_RIVER_DIR.0 + uz * YULE_RIVER_DIR.1;
    let perp = ux * YULE_RIVER_DIR.1 - uz * YULE_RIVER_DIR.0;
    let on_channel = (perp - yule_river_center_offset(diag_s)).abs() <= 3.8 && x.hypot(z) > 7.5;
    on_channel || summit_on_rift_pond(x, z) || summit_on_drake_pond(x, z)
}

pub(super) const SUMMIT_LANE_LENGTH: f32 = YULE_LANE_LENGTH * SUMMIT_SCALE;

/// Paved Summit Mid Lane highway endpoints (exact `SUMMIT_SCALE` expansion of classic Yuletide Mid Promenade).
pub const SUMMIT_MID_PROMENADE: [(f32, f32); 2] = [
    (YULE_MID_PROMENADE[0].0 * SUMMIT_SCALE, YULE_MID_PROMENADE[0].1 * SUMMIT_SCALE),
    (YULE_MID_PROMENADE[1].0 * SUMMIT_SCALE, YULE_MID_PROMENADE[1].1 * SUMMIT_SCALE),
];
/// Total length of the Summit Mid Lane.
pub(super) const SUMMIT_MID_LENGTH: f32 = YULE_MID_LENGTH * SUMMIT_SCALE;

/// Paved Yuletide Market Mid Promenade endpoints (`(-51, 32) -> (51, -32)`).
pub const YULE_MID_PROMENADE: [(f32, f32); 2] = [(-51.0, 32.0), (51.0, -32.0)];
/// Total length of the Yuletide Mid Promenade segment (`hypot(102.0, -64.0)`).
#[allow(dead_code)]
pub(super) const YULE_MID_LENGTH: f32 = 120.41595;

fn summit_mid_point(t: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    let (ax, az) = SUMMIT_MID_PROMENADE[0];
    let (bx, bz) = SUMMIT_MID_PROMENADE[1];
    (ax + (bx - ax) * t, az + (bz - az) * t)
}

fn summit_mid_closest(point: (f32, f32)) -> (f32, f32) {
    let (ax, az) = SUMMIT_MID_PROMENADE[0];
    let (bx, bz) = SUMMIT_MID_PROMENADE[1];
    let (dx, dz) = (bx - ax, bz - az);
    let len_sq = dx * dx + dz * dz;
    let t = (((point.0 - ax) * dx + (point.1 - az) * dz) / len_sq).clamp(0.0, 1.0);
    let dist = (point.0 - (ax + dx * t)).hypot(point.1 - (az + dz * t));
    (t, dist)
}

/// Parametric 2D centerline point along a `256 m`-wide scaled classic Yuletide Summit 5v5 lane (`t ∈ [0.0, 1.0]`).
/// Lane 0 = Top, Lane 1 = Bot (`(-x, -z)` mirror), Lane 2 = Mid straight across the arched center timber bridge.
pub fn summit_lane_point(lane: usize, t: f32) -> (f32, f32) {
    let t = t.clamp(0.0, 1.0);
    match lane {
        0 | 1 => {
            let (ux, uz) = yule_lane_point(lane, t);
            (ux * SUMMIT_SCALE, uz * SUMMIT_SCALE)
        }
        _ => summit_mid_point(t),
    }
}

/// Closest normalized lane progress `t ∈ [0.0, 1.0]` along a scaled Summit 5v5 lane.
pub fn summit_lane_progress(lane: usize, point: (f32, f32)) -> f32 {
    match lane {
        0 | 1 => yule_lane_progress(lane, (point.0 / SUMMIT_SCALE, point.1 / SUMMIT_SCALE)),
        _ => summit_mid_closest(point).0,
    }
}

/// Euclidean distance from `point` to the centerline of a scaled Summit 5v5 lane.
pub fn summit_lane_distance(lane: usize, point: (f32, f32)) -> f32 {
    match lane {
        0 | 1 => yule_lane_distance(lane, (point.0 / SUMMIT_SCALE, point.1 / SUMMIT_SCALE)) * SUMMIT_SCALE,
        _ => summit_mid_closest(point).1,
    }
}

// 10 `(-x, -z)` point-mirrored pairs -> 20 walls on the wide `156 × 112` valley.
// Indices 0..12 (Flank Lodges & Snowling Backing Ridges),
// 12..16 (Central Lakeside Chalets), and 16..20 (Portal Shrine Woodland Cabins).
const YULE_WALL_PAIRS: [(f32, f32, f32, f32); 10] = [
    // 0..2: West/East south-mid cabin & snow-lodge row (tight 2.4m alley gap to 8..10)
    (-54.5, -49.5, 2.2, 14.8),
    // 2..4: Outer South/North jungle ridges (shielding the South/North Buff Pit from Bot/Top lanes)
    (-34.0, -18.5, 32.5, 36.5),
    // 4..6: West/East north-mid cabin & snow-lodge row (tight 2.4m alley gap to 8..10, trimmed cleanly for NW/SE hex bevel)
    (-54.5, -49.5, -20.5, -13.8),
    // 6..8: North/South bridge-approach ridges (cleanly east/west of the Frozen River & ski runs)
    (-20.0, -12.4, -36.5, -32.5),
    // 8..10: West/East center cabin & snow-lodge row backing Snowling camps
    (-54.5, -49.5, -11.4, -0.2),
    // 10..12: South/North Snowling camp backing ridges (kept well clear of groomed ski runs)
    (-9.5, -0.5, 33.8, 37.3),
    // 12..16: Central Lakeside Ski Chalets
    (-19.5, -14.5, -4.0, 0.5),
    (-4.0, 1.5, -16.5, -12.5),
    // 16..20: Jungle woodland cabins (18..20 shields the South/North Buff Pit from Mid Lane sightlines)
    (-38.0, -30.5, 5.5, 12.0),
    (-30.0, -18.5, 22.5, 26.8),
];

const fn mirrored_yule_walls() -> [(f32, f32, f32, f32); 20] {
    let mut walls = [(0.0, 0.0, 0.0, 0.0); 20];
    let mut i = 0;
    while i < YULE_WALL_PAIRS.len() {
        let (x0, x1, z0, z1) = YULE_WALL_PAIRS[i];
        walls[i * 2] = (x0, x1, z0, z1);
        walls[i * 2 + 1] = (-x1, -x0, -z1, -z0);
        i += 1;
    }
    walls
}

pub const YULE_WALLS: [(f32, f32, f32, f32); 20] = mirrored_yule_walls();
/// The 4 alley gateways between the West & East flank house rows (`YULE_WALLS[0,1,4,5,8,9]`).
/// Sealed by physical gates during the opening match hold and whenever champions are in a portal duel.
pub const YULE_HOUSE_GATES: [(f32, f32, f32, f32); 4] = [
    (-53.2, -50.8, -0.2, 2.2),
    (50.8, 53.2, -2.2, 0.2),
    (-53.2, -50.8, -13.8, -11.4),
    (50.8, 53.2, 11.4, 13.8),
];
pub const YULE_BRUSH: [(f32, f32); 18] = [
    // 0..2: NW & SE Diagonal Outer Lane bushes
    (-47.5, -36.3),
    (47.5, 36.3),
    // 2..4: North & South Outer Lane bushes
    (-19.0, -49.5),
    (19.0, 49.5),
    // 4..6: Mid River Side South/North bushes
    (-10.5, 13.2),
    (10.5, -13.2),
    // 6..8: Mid NW/SE Opposite-Side River bushes
    (-14.5, 3.0),
    (14.5, -3.0),
    // 8..10: Top & Bot Tri-Brushes
    (-14.8, 37.2),
    (14.8, -37.2),
    // 10..12: West & East Outer Lane Flank bushes
    (-69.5, 5.5),
    (69.5, -5.5),
    // 12..14: South & North Buff-Pit Ambush bushes
    (-15.5, 29.0),
    (15.5, -29.0),
    // 14..16: NW & SE Buff-Pit Ambush bushes
    (-39.5, -15.5),
    (39.5, 15.5),
    // 16..18: Upper River-Bank Pixel bushes
    (-24.0, -34.0),
    (24.0, 34.0),
];
/// Elongated wind-swept snowdrift hiding zones `(cx, cz, yaw, half_len, half_width)`
/// matching `YULE_BRUSH` 1:1 in index and `(-x, -z)` symmetry.
pub const YULE_BRUSH_DRIFTS: [(f32, f32, f32, f32, f32); 18] = [
    (-47.5, -36.3, -YULE_HEX_YAW, 3.6, 1.75),
    (47.5, 36.3, -YULE_HEX_YAW, 3.6, 1.75),
    (-19.0, -49.5, 0.0, 3.6, 1.75),
    (19.0, 49.5, 0.0, 3.6, 1.75),
    (-10.5, 13.2, -YULE_HEX_YAW, 2.75, 1.32),
    (10.5, -13.2, -YULE_HEX_YAW, 2.75, 1.32),
    (-14.5, 3.0, -YULE_HEX_YAW, 2.75, 1.32),
    (14.5, -3.0, -YULE_HEX_YAW, 2.75, 1.32),
    (-14.8, 37.2, 0.25, 2.55, 1.26),
    (14.8, -37.2, 0.25, 2.55, 1.26),
    (-69.5, 5.5, std::f32::consts::FRAC_PI_2, 3.5, 1.65),
    (69.5, -5.5, std::f32::consts::FRAC_PI_2, 3.5, 1.65),
    (-15.5, 29.0, 0.20, 2.70, 1.28),
    (15.5, -29.0, 0.20, 2.70, 1.28),
    (-39.5, -15.5, -0.55, 2.70, 1.28),
    (39.5, 15.5, -0.55, 2.70, 1.28),
    (-24.0, -34.0, -0.75, 2.70, 1.28),
    (24.0, 34.0, -0.75, 2.70, 1.28),
];

/// Signed distance (`<= 0` inside) to Yuletide hiding snowdrift `index`.
pub fn yule_brush_sdf(index: usize, x: f32, z: f32) -> f32 {
    let Some(&(cx, cz, yaw, half_len, half_w)) = YULE_BRUSH_DRIFTS.get(index) else {
        return f32::INFINITY;
    };
    let dx = x - cx;
    let dz = z - cz;
    let (s, c) = yaw.sin_cos();
    let local_x = dx * c + dz * s;
    let local_z = -dx * s + dz * c;
    // Gentle S-curve spine & snow-lobe scalloping so the drift feels wind-sculpted, not geometric.
    let bend = 0.42 * (local_x / half_len.max(1.0) * std::f32::consts::FRAC_PI_2).sin();
    let spine_x = local_x.clamp(-half_len, half_len);
    let d_base = (local_x - spine_x).hypot(local_z - bend);
    let lobe = 0.24 * (local_x * 1.15 + index as f32 * 1.7).cos()
        + 0.14 * (local_z * 1.35 - index as f32 * 0.9).sin();
    d_base - (half_w + lobe)
}

/// Signed distance (`<= 0` inside) to Summit hiding snowdrift `index`.
pub fn summit_brush_sdf(index: usize, x: f32, z: f32) -> f32 {
    let Some(&(cx, cz, yaw, half_len, half_w)) = SUMMIT_BRUSH_DRIFTS.get(index) else {
        return f32::INFINITY;
    };
    let dx = x - cx;
    let dz = z - cz;
    let (s, c) = yaw.sin_cos();
    let local_x = dx * c + dz * s;
    let local_z = -dx * s + dz * c;
    let bend = 0.42 * (local_x / half_len.max(1.0) * std::f32::consts::FRAC_PI_2).sin();
    let spine_x = local_x.clamp(-half_len, half_len);
    let d_base = (local_x - spine_x).hypot(local_z - bend);
    let lobe = 0.24 * (local_x * 1.15 + index as f32 * 1.7).cos()
        + 0.14 * (local_z * 1.35 - index as f32 * 0.9).sin();
    d_base - (half_w + lobe)
}

/// Whether `(x, z)` sits inside hiding brush `index` on `kind`.
pub fn point_in_brush(kind: MapKind, index: usize, x: f32, z: f32) -> bool {
    if kind == MapKind::Summit {
        let Some(&(cx, cz, _, half_len, half_w)) = SUMMIT_BRUSH_DRIFTS.get(index) else {
            return false;
        };
        let bound = half_len + half_w + 1.0;
        if (x - cx).abs() > bound || (z - cz).abs() > bound {
            return false;
        }
        summit_brush_sdf(index, x, z) <= 0.0
    } else if kind == MapKind::Yuletide {
        let Some(&(cx, cz, _, half_len, half_w)) = YULE_BRUSH_DRIFTS.get(index) else {
            return false;
        };
        let bound = half_len + half_w + 1.0;
        if (x - cx).abs() > bound || (z - cz).abs() > bound {
            return false;
        }
        yule_brush_sdf(index, x, z) <= 0.0
    } else {
        MapLayout::get(kind)
            .brush
            .get(index)
            .is_some_and(|&(bx, bz)| (x - bx).hypot(z - bz) < PILE_RADIUS)
    }
}

/// Visual Meshy PBR archetype for each `SUMMIT_OBB_WALLS` barrier.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SummitWallKind {
    CliffStraight,
    CliffCurve,
    BaseWall,
}

/// Tagged oriented wall on the `256 × 256` Summit 5v5 map.
#[derive(Copy, Clone, Debug)]
pub struct SummitWallSpec {
    pub obb: ObbWall,
    pub kind: SummitWallKind,
}

/// 10 `(-x, -z)` point-mirrored pairs -> 20 alpine cabin & ridge walls tuned specifically for `256 m`
/// 5v5 Snowdrift Summit (in unscaled Yuletide units before `SUMMIT_SCALE`), verified strictly clear of
/// Mid Lane, Rift/Drake pits, ski runs, camps, and bushes.
const SUMMIT_WALL_PAIRS_U: [(f32, f32, f32, f32); 10] = [
    // 0..2: West/East south-mid cabin & snow-lodge row
    (-54.5, -49.5, 2.2, 14.8),
    // 2..4: Outer South/North jungle ridges (shielding Buff Pit from outer lanes)
    (-34.0, -18.5, 34.5, 37.8),
    // 4..6: West/East north-mid cabin & snow-lodge row
    (-54.5, -49.5, -19.2, -13.8),
    // 6..8: North/South bridge-approach ridges (cleanly clear of camps 4 & 7 and river)
    (-21.2, -16.2, -37.2, -33.6),
    // 8..10: West/East center cabin & snow-lodge row backing Snowling camps
    (-54.5, -49.5, -11.4, -0.2),
    // 10..12: South/North Snowling camp backing ridges
    (-9.5, -0.5, 35.0, 38.2),
    // 12..16: Inner Jungle Chalets (pulled well clear of Mid Lane, Mid bushes, ski runs & Rift/Drake pits)
    (-20.2, -16.2, -4.6, -1.2),
    (-2.2, 1.8, -22.2, -19.0),
    // 16..20: Jungle woodland cabins (well back from Mid Lane cobblestone)
    (-38.5, -31.8, 5.8, 11.2),
    (-27.2, -19.0, 24.4, 27.2),
];

const fn build_summit_walls_u() -> [(f32, f32, f32, f32); 20] {
    let mut walls = [(0.0, 0.0, 0.0, 0.0); 20];
    let mut i = 0;
    while i < SUMMIT_WALL_PAIRS_U.len() {
        let (x0, x1, z0, z1) = SUMMIT_WALL_PAIRS_U[i];
        walls[i * 2] = (x0, x1, z0, z1);
        walls[i * 2 + 1] = (-x1, -x0, -z1, -z0);
        i += 1;
    }
    walls
}

/// All 20 `256 m` Summit cabin & ridge walls in unscaled Yuletide units (for `world_tf` rendering).
pub const SUMMIT_WALLS_U: [(f32, f32, f32, f32); 20] = build_summit_walls_u();

const fn build_summit_walls() -> [(f32, f32, f32, f32); 20] {
    let mut out = [(0.0, 0.0, 0.0, 0.0); 20];
    let mut i = 0;
    while i < SUMMIT_WALLS_U.len() {
        let (x0, x1, z0, z1) = SUMMIT_WALLS_U[i];
        out[i] = (
            x0 * SUMMIT_SCALE,
            x1 * SUMMIT_SCALE,
            z0 * SUMMIT_SCALE,
            z1 * SUMMIT_SCALE,
        );
        i += 1;
    }
    out
}

/// All 20 lighted cabin & snow-lodge walls on `256 m` Snowdrift Summit.
pub const SUMMIT_WALLS: [(f32, f32, f32, f32); 20] = build_summit_walls();

/// Symmetrical NW & SE dry-snow Sledding Parks for `256 m` Summit (in unscaled Yuletide units),
/// positioned strictly outside the NW Rift Pit, SE Glacier Drake Pit, and Frozen River ice!
pub const SUMMIT_SLEDDING_PARKS_U: [ObbWall; 2] = [
    ObbWall { cx: -33.6, cz: -21.8, hx: 2.0, hz: 3.7, yaw: YULE_SLEDDING_YAW },
    ObbWall { cx: 33.6, cz: 21.8, hx: 2.0, hz: 3.7, yaw: YULE_SLEDDING_YAW },
];

/// Scaled world-space Summit Sledding Park OBBs matching `SUMMIT_SLEDDING_PARKS_U`.
pub const SUMMIT_SLEDDING_PARKS: [ObbWall; 2] = [
    ObbWall {
        cx: -33.6 * SUMMIT_SCALE,
        cz: -21.8 * SUMMIT_SCALE,
        hx: 2.0 * SUMMIT_SCALE,
        hz: 3.7 * SUMMIT_SCALE,
        yaw: YULE_SLEDDING_YAW,
    },
    ObbWall {
        cx: 33.6 * SUMMIT_SCALE,
        cz: 21.8 * SUMMIT_SCALE,
        hx: 2.0 * SUMMIT_SCALE,
        hz: 3.7 * SUMMIT_SCALE,
        yaw: YULE_SLEDDING_YAW,
    },
];

/// 8 angled alpine corner cabins for `256 m` Summit (in unscaled Yuletide units), strictly clear
/// of Mid Lane, Sledding Parks, Tree Farms, and camps.
pub const SUMMIT_CORNER_WALLS_U: [ObbWall; 8] = [
    // 0..2: NW & SE Hex Diagonal Corner Lodges
    ObbWall { cx: -44.0, cz: -25.6, hx: 4.3, hz: 1.65, yaw: YULE_CORNER_BEVEL_YAW },
    ObbWall { cx: 44.0, cz: 25.6, hx: 4.3, hz: 1.65, yaw: YULE_CORNER_BEVEL_YAW },
    // 2..4: Mid-T1 Raptor Cabins (cleanly clear of Mid & Inner Chalets)
    ObbWall { cx: -6.8, cz: 18.8, hx: 2.8, hz: 1.30, yaw: YULE_HEX_YAW },
    ObbWall { cx: 6.8, cz: -18.8, hx: 2.8, hz: 1.30, yaw: YULE_HEX_YAW },
    // 4..6: Mid Portal-Side Cabins
    ObbWall { cx: -27.2, cz: 6.2, hx: 1.9, hz: 1.20, yaw: YULE_HEX_YAW },
    ObbWall { cx: 27.2, cz: -6.2, hx: 1.9, hz: 1.20, yaw: YULE_HEX_YAW },
    // 6..8: NW & SE Buff-Pit River Cabins
    ObbWall { cx: -29.0, cz: -9.2, hx: 1.35, hz: 2.5, yaw: YULE_SLEDDING_YAW },
    ObbWall { cx: 29.0, cz: 9.2, hx: 1.35, hz: 2.5, yaw: YULE_SLEDDING_YAW },
];

const fn scale_obbs<const N: usize>(src: [ObbWall; N]) -> [ObbWall; N] {
    let empty = ObbWall { cx: 0.0, cz: 0.0, hx: 0.0, hz: 0.0, yaw: 0.0 };
    let mut out = [empty; N];
    let mut i = 0;
    while i < N {
        let w = src[i];
        out[i] = ObbWall {
            cx: w.cx * SUMMIT_SCALE,
            cz: w.cz * SUMMIT_SCALE,
            hx: w.hx * SUMMIT_SCALE,
            hz: w.hz * SUMMIT_SCALE,
            yaw: w.yaw,
        };
        i += 1;
    }
    out
}

/// Scaled world-space Summit Corner Lodge OBBs matching `SUMMIT_CORNER_WALLS_U`.
pub const SUMMIT_CORNER_WALLS: [ObbWall; 8] = scale_obbs(SUMMIT_CORNER_WALLS_U);

/// 4 fenced Mini Christmas Tree Farms for `256 m` Summit (in unscaled Yuletide units),
/// pulled well off Mid Lane and strictly clear of Corner Lodges & Ambush Brushes.
pub const SUMMIT_TREE_FARM_WALLS_U: [ObbWall; 4] = [
    ObbWall { cx: -41.0, cz: 36.8, hx: 3.8, hz: 1.65, yaw: 0.0 },
    ObbWall { cx: 41.0, cz: -36.8, hx: 3.8, hz: 1.65, yaw: 0.0 },
    ObbWall { cx: -44.8, cz: -11.5, hx: 1.75, hz: 3.4, yaw: 0.0 },
    ObbWall { cx: 44.8, cz: 11.5, hx: 1.75, hz: 3.4, yaw: 0.0 },
];

/// Scaled world-space Summit Tree Farm OBBs matching `SUMMIT_TREE_FARM_WALLS_U`.
pub const SUMMIT_TREE_FARM_WALLS: [ObbWall; 4] = scale_obbs(SUMMIT_TREE_FARM_WALLS_U);

/// 5 `(-x, -z)` symmetric pairs (= 10 single cozy lighted jungle cottages) placed strictly in spacious
/// outer/inner Jungle quadrants on `256 m` Snowdrift Summit — zero crowding near Mid Lane, zero overlaps!
const SUMMIT_EXTRA_HOUSE_PAIRS: [ObbWall; 5] = [
    ObbWall { cx: -95.0, cz: 30.0, hx: 3.2, hz: 2.1, yaw: std::f32::consts::FRAC_PI_2 },
    ObbWall { cx: -76.5, cz: 17.5, hx: 3.2, hz: 2.1, yaw: std::f32::consts::FRAC_PI_2 },
    ObbWall { cx: -63.5, cz: 3.5, hx: 3.0, hz: 2.0, yaw: std::f32::consts::FRAC_PI_2 },
    ObbWall { cx: -61.5, cz: 53.0, hx: 3.2, hz: 2.1, yaw: 0.0 },
    ObbWall { cx: 1.5, cz: 51.5, hx: 3.2, hz: 2.1, yaw: 0.0 },
];

const fn build_summit_extra_houses() -> [ObbWall; 10] {
    let empty = ObbWall { cx: 0.0, cz: 0.0, hx: 0.0, hz: 0.0, yaw: 0.0 };
    let mut out = [empty; 10];
    let mut i = 0;
    while i < SUMMIT_EXTRA_HOUSE_PAIRS.len() {
        let w = SUMMIT_EXTRA_HOUSE_PAIRS[i];
        out[i * 2] = w;
        out[i * 2 + 1] = ObbWall {
            cx: -w.cx,
            cz: -w.cz,
            hx: w.hx,
            hz: w.hz,
            yaw: w.yaw,
        };
        i += 1;
    }
    out
}

/// All 10 extra single-cabin lighted Jungle houses added specifically for `256 m` Summit.
pub const SUMMIT_EXTRA_HOUSES: [ObbWall; 10] = build_summit_extra_houses();

const SUMMIT_OBB_COUNT: usize = YULE_LEANTO_WALLS.len()
    + SUMMIT_SLEDDING_PARKS.len()
    + SUMMIT_CORNER_WALLS.len()
    + SUMMIT_TREE_FARM_WALLS.len()
    + SUMMIT_EXTRA_HOUSES.len();

const fn build_summit_obb_walls() -> [ObbWall; SUMMIT_OBB_COUNT] {
    let empty = ObbWall { cx: 0.0, cz: 0.0, hx: 0.0, hz: 0.0, yaw: 0.0 };
    let mut out = [empty; SUMMIT_OBB_COUNT];
    let mut idx = 0;
    let mut i = 0;
    while i < YULE_LEANTO_WALLS.len() {
        // Keep Snowling camp lean-to shelters 1:1 in local size around their Summit camp center,
        // matching the visual `camp_shelter_scene` and preserving full Rift/Drake pit clearance!
        let w = YULE_LEANTO_WALLS[i];
        let c = i / 5;
        let (yule_x, yule_z) = YULE_SNOWLING_CAMPS[c];
        let (summit_x, summit_z) = SUMMIT_SNOWLING_CAMPS[c];
        out[idx] = ObbWall {
            cx: summit_x + (w.cx - yule_x),
            cz: summit_z + (w.cz - yule_z),
            hx: w.hx,
            hz: w.hz,
            yaw: w.yaw,
        };
        idx += 1;
        i += 1;
    }
    let mut p = 0;
    while p < SUMMIT_SLEDDING_PARKS.len() {
        let park = SUMMIT_SLEDDING_PARKS[p];
        out[idx] = ObbWall {
            cx: park.cx,
            cz: park.cz,
            hx: park.hx + 0.05 * SUMMIT_SCALE,
            hz: park.hz + 0.05 * SUMMIT_SCALE,
            yaw: park.yaw,
        };
        idx += 1;
        p += 1;
    }
    let mut d = 0;
    while d < SUMMIT_CORNER_WALLS.len() {
        out[idx] = SUMMIT_CORNER_WALLS[d];
        idx += 1;
        d += 1;
    }
    let mut f = 0;
    while f < SUMMIT_TREE_FARM_WALLS.len() {
        out[idx] = SUMMIT_TREE_FARM_WALLS[f];
        idx += 1;
        f += 1;
    }
    let mut j = 0;
    while j < SUMMIT_EXTRA_HOUSES.len() {
        out[idx] = SUMMIT_EXTRA_HOUSES[j];
        idx += 1;
        j += 1;
    }
    out
}

const fn build_summit_wall_specs() -> [SummitWallSpec; 10] {
    let empty = SummitWallSpec {
        obb: ObbWall { cx: 0.0, cz: 0.0, hx: 0.0, hz: 0.0, yaw: 0.0 },
        kind: SummitWallKind::CliffStraight,
    };
    let mut out = [empty; 10];
    let mut i = 0;
    while i < SUMMIT_EXTRA_HOUSES.len() {
        out[i] = SummitWallSpec {
            obb: SUMMIT_EXTRA_HOUSES[i],
            kind: SummitWallKind::BaseWall,
        };
        i += 1;
    }
    out
}

/// Tagged specs for the 10 extra Jungle lighted houses on `256 m` Summit.
pub const SUMMIT_WALL_SPECS: [SummitWallSpec; 10] = build_summit_wall_specs();
/// All oriented solid walls on `256 m` Summit (8 Snowling shelters + 2 dry Sled Parks + 8 Corner Cabins + 4 Tree Farms + 10 Jungle Cottages).
pub const SUMMIT_OBB_WALLS: [ObbWall; SUMMIT_OBB_COUNT] = build_summit_obb_walls();

/// 18 `(-x, -z)` symmetric snowdrift hiding zones for `256 m` Summit (in unscaled Yuletide units),
/// strictly on dry snow and zero-overlap with every cabin, tree farm, river rock, and camp.
pub const SUMMIT_BRUSH_DRIFTS_U: [(f32, f32, f32, f32, f32); 18] = [
    (-47.5, -36.3, -YULE_HEX_YAW, 3.3, 1.55),
    (47.5, 36.3, -YULE_HEX_YAW, 3.3, 1.55),
    (-19.0, -49.5, 0.0, 3.3, 1.55),
    (19.0, 49.5, 0.0, 3.3, 1.55),
    (-9.8, 13.2, -YULE_HEX_YAW, 2.45, 1.18),
    (9.8, -13.2, -YULE_HEX_YAW, 2.45, 1.18),
    (-14.2, 2.8, -YULE_HEX_YAW, 2.45, 1.18),
    (14.2, -2.8, -YULE_HEX_YAW, 2.45, 1.18),
    (-14.2, 39.2, 0.25, 2.35, 1.15),
    (14.2, -39.2, 0.25, 2.35, 1.15),
    (-69.5, 5.5, std::f32::consts::FRAC_PI_2, 3.3, 1.50),
    (69.5, -5.5, std::f32::consts::FRAC_PI_2, 3.3, 1.50),
    (-14.5, 30.5, 0.20, 2.35, 1.15),
    (14.5, -30.5, 0.20, 2.35, 1.15),
    (-39.2, -16.8, -0.55, 2.30, 1.12),
    (39.2, 16.8, -0.55, 2.30, 1.12),
    (-24.5, -40.2, -0.15, 2.05, 1.00),
    (24.5, 40.2, -0.15, 2.05, 1.00),
];

const fn build_summit_brush() -> [(f32, f32); 18] {
    let mut out = [(0.0, 0.0); 18];
    let mut i = 0;
    while i < SUMMIT_BRUSH_DRIFTS_U.len() {
        out[i] = (
            SUMMIT_BRUSH_DRIFTS_U[i].0 * SUMMIT_SCALE,
            SUMMIT_BRUSH_DRIFTS_U[i].1 * SUMMIT_SCALE,
        );
        i += 1;
    }
    out
}

const fn build_summit_brush_drifts() -> [(f32, f32, f32, f32, f32); 18] {
    let mut out = [(0.0, 0.0, 0.0, 0.0, 0.0); 18];
    let mut i = 0;
    while i < SUMMIT_BRUSH_DRIFTS_U.len() {
        let (cx, cz, yaw, hl, hw) = SUMMIT_BRUSH_DRIFTS_U[i];
        out[i] = (cx * SUMMIT_SCALE, cz * SUMMIT_SCALE, yaw, hl * SUMMIT_SCALE, hw * SUMMIT_SCALE);
        i += 1;
    }
    out
}

/// 18 `(-x, -z)` symmetric snowdrift hiding zones on `256 m` Summit.
pub const SUMMIT_BRUSH: [(f32, f32); 18] = build_summit_brush();
/// Elongated snowdrift shapes `(cx, cz, yaw, half_len, half_width)` matching `SUMMIT_BRUSH` 1:1.
pub const SUMMIT_BRUSH_DRIFTS: [(f32, f32, f32, f32, f32); 18] = build_summit_brush_drifts();

/// 4 symmetric Buff Snowman camps on `256 m` Summit (in unscaled Yuletide units).
pub const SUMMIT_BUFF_CAMPS_U: [(f32, f32); 4] = [
    (-35.5, -10.5),
    (35.5, 10.5),
    (21.0, -31.0),
    (-21.0, 31.0),
];

const fn build_summit_buff_camps() -> [(f32, f32); 4] {
    let mut out = [(0.0, 0.0); 4];
    let mut i = 0;
    while i < SUMMIT_BUFF_CAMPS_U.len() {
        out[i] = (
            SUMMIT_BUFF_CAMPS_U[i].0 * SUMMIT_SCALE,
            SUMMIT_BUFF_CAMPS_U[i].1 * SUMMIT_SCALE,
        );
        i += 1;
    }
    out
}

/// 4 symmetric Buff Snowman camps across the 4 Summit jungle quadrants.
pub const SUMMIT_BUFF_CAMPS: [(f32, f32); 4] = build_summit_buff_camps();

/// 8 clean symmetric Snowling jungle camps on dry snow (camps 4 & 7 well clear of NW Rift & SE Drake pits).
pub const SUMMIT_SNOWLING_CAMPS: [(f32, f32); 8] = [
    (-43.0 * SUMMIT_SCALE, -4.0 * SUMMIT_SCALE),
    (-6.0 * SUMMIT_SCALE, 27.5 * SUMMIT_SCALE),
    (6.0 * SUMMIT_SCALE, -27.5 * SUMMIT_SCALE),
    (43.0 * SUMMIT_SCALE, 4.0 * SUMMIT_SCALE),
    (-11.0 * SUMMIT_SCALE, -32.8 * SUMMIT_SCALE),
    (-44.0 * SUMMIT_SCALE, 18.0 * SUMMIT_SCALE),
    (44.0 * SUMMIT_SCALE, -18.0 * SUMMIT_SCALE),
    (11.0 * SUMMIT_SCALE, 32.8 * SUMMIT_SCALE),
];
pub const YULE_SNOWLING_CAMPS: [(f32, f32); 8] = [
    (-43.0, -4.0),
    (-6.0, 26.5),
    (6.0, -26.5),
    (43.0, 4.0),
    (-17.5, -26.5),
    (-44.0, 18.0),
    (44.0, -18.0),
    (17.5, 26.5),
];
/// Oriented rectangular wall (`yaw` matches Bevy `Quat::from_rotation_y(yaw)`).
#[derive(Copy, Clone, Debug)]
pub struct ObbWall {
    pub cx: f32,
    pub cz: f32,
    pub hx: f32,
    pub hz: f32,
    pub yaw: f32,
}

impl ObbWall {
    pub fn to_local(&self, x: f32, z: f32) -> (f32, f32) {
        let dx = x - self.cx;
        let dz = z - self.cz;
        let (s, c) = self.yaw.sin_cos();
        (dx * c - dz * s, dx * s + dz * c)
    }
    pub fn to_world(&self, lx: f32, lz: f32) -> (f32, f32) {
        let (s, c) = self.yaw.sin_cos();
        (self.cx + lx * c + lz * s, self.cz - lx * s + lz * c)
    }
    pub fn overlap(&self, x: f32, z: f32, margin: f32) -> f32 {
        let dx = x - self.cx;
        let dz = z - self.cz;
        let bound = self.hx + self.hz + margin;
        if dx.abs() > bound || dz.abs() > bound {
            return 0.0;
        }
        let (s, c) = self.yaw.sin_cos();
        let lx = dx * c - dz * s;
        let lz = dx * s + dz * c;
        (lx + self.hx + margin)
            .min(self.hx + margin - lx)
            .min(lz + self.hz + margin)
            .min(self.hz + margin - lz)
            .max(0.0)
    }
    pub fn segment_crosses(&self, from: (f32, f32), to: (f32, f32), margin: f32) -> bool {
        let bound = self.hx + self.hz + margin;
        if from.0.max(to.0) < self.cx - bound
            || from.0.min(to.0) > self.cx + bound
            || from.1.max(to.1) < self.cz - bound
            || from.1.min(to.1) > self.cz + bound
        {
            return false;
        }
        if self.yaw == 0.0 {
            return segment_crosses_wall(
                from,
                to,
                (self.cx - self.hx, self.cx + self.hx, self.cz - self.hz, self.cz + self.hz),
                margin,
            );
        }
        let (s, c) = self.yaw.sin_cos();
        let (dx0, dz0) = (from.0 - self.cx, from.1 - self.cz);
        let (dx1, dz1) = (to.0 - self.cx, to.1 - self.cz);
        let a = (dx0 * c - dz0 * s, dx0 * s + dz0 * c);
        let b = (dx1 * c - dz1 * s, dx1 * s + dz1 * c);
        segment_crosses_wall(a, b, (-self.hx, self.hx, -self.hz, self.hz), margin)
    }
    pub fn push_edges(&self, x: f32, z: f32, pad: f32) -> [(f32, (f32, f32)); 4] {
        let (lx, lz) = self.to_local(x, z);
        [
            (lx - (-self.hx - pad), self.to_world(-self.hx - pad, lz)),
            ((self.hx + pad) - lx, self.to_world(self.hx + pad, lz)),
            (lz - (-self.hz - pad), self.to_world(lx, -self.hz - pad)),
            ((self.hz + pad) - lz, self.to_world(lx, self.hz + pad)),
        ]
    }
    pub fn corners(&self, pad: f32) -> [(f32, f32); 4] {
        [
            self.to_world(-self.hx - pad, -self.hz - pad),
            self.to_world(self.hx + pad, -self.hz - pad),
            self.to_world(self.hx + pad, self.hz + pad),
            self.to_world(-self.hx - pad, self.hz + pad),
        ]
    }
}

/// Yaw of the 8 Snowling lean-to shelters (matching the snow ski bridges' `45°` diagonal angle).
pub const YULE_LEANTO_YAW: f32 = std::f32::consts::FRAC_PI_4;

const fn build_yule_leanto_walls() -> [ObbWall; YULE_SNOWLING_CAMPS.len() * 5] {
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let c = std::f32::consts::FRAC_1_SQRT_2;
    let empty = ObbWall { cx: 0.0, cz: 0.0, hx: 0.0, hz: 0.0, yaw: YULE_LEANTO_YAW };
    let mut out = [empty; YULE_SNOWLING_CAMPS.len() * 5];
    let mut i = 0;
    while i < YULE_SNOWLING_CAMPS.len() {
        let (cx, cz) = YULE_SNOWLING_CAMPS[i];
        // Back wall (`lx ∈ [-2.75, 2.75], lz ∈ [-2.57, -2.13]`).
        let (bx, bz) = (0.0f32, -2.35f32);
        out[i * 5] = ObbWall {
            cx: cx + bx * c + bz * s,
            cz: cz - bx * s + bz * c,
            hx: 2.75,
            hz: 0.22,
            yaw: YULE_LEANTO_YAW,
        };
        // Left side wing wall (`lx ∈ [-2.77, -2.33], lz ∈ [-2.35, +1.60]`).
        let (lx, lz) = (-2.55f32, -0.375f32);
        out[i * 5 + 1] = ObbWall {
            cx: cx + lx * c + lz * s,
            cz: cz - lx * s + lz * c,
            hx: 0.22,
            hz: 1.98,
            yaw: YULE_LEANTO_YAW,
        };
        // Right side wing wall (`lx ∈ [+2.33, +2.77], lz ∈ [-2.35, +1.60]`).
        let (rx, rz) = (2.55f32, -0.375f32);
        out[i * 5 + 2] = ObbWall {
            cx: cx + rx * c + rz * s,
            cz: cz - rx * s + rz * c,
            hx: 0.22,
            hz: 1.98,
            yaw: YULE_LEANTO_YAW,
        };
        // Narrowed front-left return wall (`lx ∈ [-2.75, -1.15], lz = +1.60`), leaving a snug 2.3m center doorway.
        let (flx, flz) = (-1.95f32, 1.60f32);
        out[i * 5 + 3] = ObbWall {
            cx: cx + flx * c + flz * s,
            cz: cz - flx * s + flz * c,
            hx: 0.80,
            hz: 0.22,
            yaw: YULE_LEANTO_YAW,
        };
        // Narrowed front-right return wall (`lx ∈ [+1.15, +2.75], lz = +1.60`).
        let (frx, frz) = (1.95f32, 1.60f32);
        out[i * 5 + 4] = ObbWall {
            cx: cx + frx * c + frz * s,
            cz: cz - frx * s + frz * c,
            hx: 0.80,
            hz: 0.22,
            yaw: YULE_LEANTO_YAW,
        };
        i += 1;
    }
    out
}

/// Solid oriented walls (back + 2 side wings + 2 narrowed front doorway returns per camp) for the 8 Snowling shelters.
pub const YULE_LEANTO_WALLS: [ObbWall; YULE_SNOWLING_CAMPS.len() * 5] = build_yule_leanto_walls();

/// Yaw aligning both fenced Sledding Parks parallel to the Frozen River (`sin = YULE_RIVER_DIR.0`, `cos = YULE_RIVER_DIR.1`).
pub const YULE_SLEDDING_YAW: f32 = 0.74885;

/// Symmetrical fenced NW & SE Sledding Parks running right alongside the Frozen Riverbanks
/// (replacing the old Emberhorn tree-ridge blocks on both sides).
pub const YULE_SLEDDING_PARKS: [ObbWall; 2] = [
    ObbWall { cx: -30.5, cz: -19.2, hx: 3.1, hz: 6.2, yaw: YULE_SLEDDING_YAW },
    ObbWall { cx: 30.5, cz: 19.2, hx: 3.1, hz: 6.2, yaw: YULE_SLEDDING_YAW },
];

/// Diagonal bevel yaw matching the NW/SE hexagonal edges and Mid Lane (`YULE_HEX_YAW`).
pub const YULE_CORNER_BEVEL_YAW: f32 = YULE_HEX_YAW;

/// 8 symmetrical angled alpine cabin walls forming enclosed League-style jungle quadrants
/// along the NW/SE hex bevels, Mid Lane approaches, and NW/SE Buff-Pit river flanks.
pub const YULE_CORNER_WALLS: [ObbWall; 8] = [
    // 0..2: NW & SE Hex Diagonal Corner Lodges
    ObbWall { cx: -41.5, cz: -22.5, hx: 5.8, hz: 2.1, yaw: YULE_CORNER_BEVEL_YAW },
    ObbWall { cx: 41.5, cz: 22.5, hx: 5.8, hz: 2.1, yaw: YULE_CORNER_BEVEL_YAW },
    // 2..4: Mid-T1 Raptor Cabins (classic Mid-to-Jungle quadrant wall, clear of ski runs)
    ObbWall { cx: -5.2, cz: 18.8, hx: 3.6, hz: 1.60, yaw: YULE_HEX_YAW },
    ObbWall { cx: 5.2, cz: -18.8, hx: 3.6, hz: 1.60, yaw: YULE_HEX_YAW },
    // 4..6: Mid Portal-Side Cabins (opposite side of Mid Lane, clear of ski runs)
    ObbWall { cx: -27.2, cz: 10.0, hx: 2.2, hz: 1.35, yaw: YULE_HEX_YAW },
    ObbWall { cx: 27.2, cz: -10.0, hx: 2.2, hz: 1.35, yaw: YULE_HEX_YAW },
    // 6..8: NW & SE Buff-Pit River Cabins (framing the NW/SE Buff Snowmen pits off the river, clear of ski runs)
    ObbWall { cx: -30.8, cz: -11.2, hx: 1.45, hz: 3.0, yaw: YULE_SLEDDING_YAW },
    ObbWall { cx: 30.8, cz: 11.2, hx: 1.45, hz: 3.0, yaw: YULE_SLEDDING_YAW },
];

/// 4 symmetrical fenced Mini Christmas Tree Farm jungle barriers carving clean League-style
/// choke paths between base gates, outer lanes, and buff quadrants.
pub const YULE_TREE_FARM_WALLS: [ObbWall; 4] = [
    // 0..2: SW & NE Base-Gate Tree Farms
    ObbWall { cx: -41.5, cz: 34.5, hx: 4.4, hz: 1.9, yaw: 0.0 },
    ObbWall { cx: 41.5, cz: -34.5, hx: 4.4, hz: 1.9, yaw: 0.0 },
    // 2..4: Outer West & East Jungle Tree Farms
    ObbWall { cx: -44.0, cz: -13.5, hx: 2.0, hz: 4.4, yaw: 0.0 },
    ObbWall { cx: 44.0, cz: 13.5, hx: 2.0, hz: 4.4, yaw: 0.0 },
];

const YULE_OBB_WALL_COUNT: usize = YULE_SNOWLING_CAMPS.len() * 5
    + YULE_SLEDDING_PARKS.len()
    + YULE_CORNER_WALLS.len()
    + YULE_TREE_FARM_WALLS.len();

const fn build_yule_obb_walls() -> [ObbWall; YULE_OBB_WALL_COUNT] {
    let empty = ObbWall { cx: 0.0, cz: 0.0, hx: 0.0, hz: 0.0, yaw: 0.0 };
    let mut out = [empty; YULE_OBB_WALL_COUNT];
    let mut idx = 0;
    let mut i = 0;
    while i < YULE_LEANTO_WALLS.len() {
        out[idx] = YULE_LEANTO_WALLS[i];
        idx += 1;
        i += 1;
    }
    let mut p = 0;
    while p < YULE_SLEDDING_PARKS.len() {
        let park = YULE_SLEDDING_PARKS[p];
        out[idx] = ObbWall {
            cx: park.cx,
            cz: park.cz,
            hx: park.hx + 0.05,
            hz: park.hz + 0.05,
            yaw: park.yaw,
        };
        idx += 1;
        p += 1;
    }
    let mut d = 0;
    while d < YULE_CORNER_WALLS.len() {
        out[idx] = YULE_CORNER_WALLS[d];
        idx += 1;
        d += 1;
    }
    let mut f = 0;
    while f < YULE_TREE_FARM_WALLS.len() {
        out[idx] = YULE_TREE_FARM_WALLS[f];
        idx += 1;
        f += 1;
    }
    out
}

/// All oriented solid walls on Market / Summit (8 Snowling shelters + 2 Sledding Parks + 8 Cabin Walls + 4 Tree Farms).
pub const YULE_OBB_WALLS: [ObbWall; YULE_OBB_WALL_COUNT] = build_yule_obb_walls();
pub const YULE_BUFF_CAMPS: [(f32, f32); 4] = [
    (-35.5, -10.5),
    (35.5, 10.5),
    (21.0, -29.5),
    (-21.0, 29.5),
];
pub const YULE_STREAM_RECTS: [(f32, f32, f32, f32); 0] = [];

/// Parametric arc-length extent of Market's groomed downhill snow ski runs (`s ∈ [0, YULE_SKI_RUN_LEN]`).
pub const YULE_SKI_RUN_LEN: f32 = 165.0;

const SKI_RUN_0: [(f32, f32); 18] = [
    (0.0, -62.0),
    (-2.5, -56.0),
    (-10.8, -48.5),
    (-10.8, -44.5),
    (-6.8, -36.0),
    (-7.2, -28.5),
    (-10.50, -21.15),
    (-15.5, -16.5),
    (-22.95, -9.57),
    (-25.0, -2.0),
    (-22.2, 6.0),
    (-15.6, 13.8),
    (-13.8, 22.0),
    (-14.5, 34.0),
    (-14.5, 44.5),
    (-12.5, 50.8),
    (-8.5, 53.6),
    (-4.5, 54.0),
];

const SKI_RUN_1: [(f32, f32); 18] = [
    (0.0, -62.0),
    (2.5, -56.0),
    (11.8, -48.5),
    (13.8, -44.5),
    (14.2, -34.0),
    (13.8, -22.0),
    (15.6, -13.8),
    (22.2, -6.0),
    (25.0, 2.0),
    (22.95, 9.57),
    (15.5, 16.5),
    (10.50, 21.15),
    (7.2, 28.5),
    (6.8, 36.0),
    (10.8, 44.5),
    (9.5, 50.5),
    (3.0, 53.5),
    (-4.5, 54.0),
];

struct SkiRunSample {
    x: f32,
    z: f32,
    arc: f32,
}

struct SkiRunTable {
    samples: Vec<SkiRunSample>,
    /// Coarsened smooth-spline polyline (~96 points) for fast, curve-accurate Euclidean distance queries.
    dist_pts: Vec<(f32, f32)>,
    total_len: f32,
}

fn build_ski_run_table(pts: &[(f32, f32)]) -> SkiRunTable {
    const SUBSTEPS: usize = 24;
    let n = pts.len();
    let mut samples = Vec::with_capacity((n - 1) * SUBSTEPS + 1);
    let mut arc = 0.0_f32;
    let mut prev = pts[0];
    samples.push(SkiRunSample { x: prev.0, z: prev.1, arc: 0.0 });
    for i in 0..(n - 1) {
        let p0 = if i == 0 {
            (2.0 * pts[0].0 - pts[1].0, 2.0 * pts[0].1 - pts[1].1)
        } else {
            pts[i - 1]
        };
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = if i + 2 >= n {
            (2.0 * pts[n - 1].0 - pts[n - 2].0, 2.0 * pts[n - 1].1 - pts[n - 2].1)
        } else {
            pts[i + 2]
        };
        for step in 1..=SUBSTEPS {
            let t = step as f32 / SUBSTEPS as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * (2.0 * p1.0
                    + (-p0.0 + p2.0) * t
                    + (2.0 * p0.0 - 5.0 * p1.0 + 4.0 * p2.0 - p3.0) * t2
                    + (-p0.0 + 3.0 * p1.0 - 3.0 * p2.0 + p3.0) * t3);
            let z = 0.5
                * (2.0 * p1.1
                    + (-p0.1 + p2.1) * t
                    + (2.0 * p0.1 - 5.0 * p1.1 + 4.0 * p2.1 - p3.1) * t2
                    + (-p0.1 + 3.0 * p1.1 - 3.0 * p2.1 + p3.1) * t3);
            arc += (x - prev.0).hypot(z - prev.1);
            samples.push(SkiRunSample { x, z, arc });
            prev = (x, z);
        }
    }
    let mut dist_pts = Vec::with_capacity((samples.len() / 4) + 2);
    for (idx, sample) in samples.iter().enumerate() {
        if idx % 4 == 0 || idx + 1 == samples.len() {
            dist_pts.push((sample.x, sample.z));
        }
    }
    SkiRunTable {
        total_len: arc,
        samples,
        dist_pts,
    }
}

static SKI_RUN_0_TABLE: LazyLock<SkiRunTable> = LazyLock::new(|| build_ski_run_table(&SKI_RUN_0));
static SKI_RUN_1_TABLE: LazyLock<SkiRunTable> = LazyLock::new(|| build_ski_run_table(&SKI_RUN_1));

fn ski_run_table(run: u8) -> &'static SkiRunTable {
    if run == 0 {
        &SKI_RUN_0_TABLE
    } else {
        &SKI_RUN_1_TABLE
    }
}

/// Arc-length parameterized point along Market's groomed downhill ski runs (`s ∈ [0, YULE_SKI_RUN_LEN]`).
/// Run `0` winds through the NW woods & NW Snow Bridge `(-14.5, -14.5)`;
/// Run `1` winds through the SE woods & SE Snow Bridge `(+14.5, +14.5)`.
pub fn yule_ski_run_point(run: u8, s: f32) -> (f32, f32) {
    let table = ski_run_table(run);
    let u = (s / YULE_SKI_RUN_LEN).clamp(0.0, 1.0);
    if u <= 0.0 {
        let first = &table.samples[0];
        return (first.x, first.z);
    }
    if u >= 1.0 {
        let last = &table.samples[table.samples.len() - 1];
        return (last.x, last.z);
    }
    let target = u * table.total_len;
    let idx = table
        .samples
        .partition_point(|sample| sample.arc < target)
        .clamp(1, table.samples.len() - 1);
    let a = &table.samples[idx - 1];
    let b = &table.samples[idx];
    let span = (b.arc - a.arc).max(1.0e-6);
    let alpha = ((target - a.arc) / span).clamp(0.0, 1.0);
    (a.x + (b.x - a.x) * alpha, a.z + (b.z - a.z) * alpha)
}

/// Unit forward tangent along Market's groomed downhill ski run at arc parameter `s`.
pub fn yule_ski_run_tangent(run: u8, s: f32) -> (f32, f32) {
    let s = s.clamp(0.0, YULE_SKI_RUN_LEN);
    let s0 = (s - 0.5).max(0.0);
    let s1 = (s + 0.5).min(YULE_SKI_RUN_LEN);
    let p0 = yule_ski_run_point(run, s0);
    let p1 = yule_ski_run_point(run, s1);
    let dx = p1.0 - p0.0;
    let dz = p1.1 - p0.1;
    let len = dx.hypot(dz);
    if len > 1.0e-5 {
        (dx / len, dz / len)
    } else {
        (0.0, 1.0)
    }
}

fn point_to_segment_dist(px: f32, pz: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let len_sq = dx * dx + dz * dz;
    if len_sq <= 1.0e-8 {
        return (px - a.0).hypot(pz - a.1);
    }
    let t = (((px - a.0) * dx + (pz - a.1) * dz) / len_sq).clamp(0.0, 1.0);
    (px - (a.0 + dx * t)).hypot(pz - (a.1 + dz * t))
}

/// Minimum Euclidean distance from `(x, z)` to groomed Market ski run `run` (`0` or `1`).
pub fn yule_ski_run_distance_for(run: u8, x: f32, z: f32) -> f32 {
    ski_run_table(run)
        .dist_pts
        .windows(2)
        .map(|seg| point_to_segment_dist(x, z, seg[0], seg[1]))
        .fold(f32::INFINITY, f32::min)
}

/// Minimum Euclidean distance from `(x, z)` to either groomed Market ski run spline.
pub fn yule_ski_run_distance(x: f32, z: f32) -> f32 {
    yule_ski_run_distance_for(0, x, z).min(yule_ski_run_distance_for(1, x, z))
}
const RUSH_BRUSH_1: [(f32, f32); 4] = [
    (16.5, 8.0),
    (16.5, -8.0),
    (-16.5, 8.0),
    (-16.5, -8.0),
];
const RUSH_BRUSH_2: [(f32, f32); 4] = [
    (19.0, 9.2),
    (19.0, -9.2),
    (-19.0, 9.2),
    (-19.0, -9.2),
];
const RUSH_BRUSH: [(f32, f32); 4] = [
    (22.0, 10.5),
    (22.0, -10.5),
    (-22.0, 10.5),
    (-22.0, -10.5),
];
const RUSH_BRUSH_4: [(f32, f32); 4] = [
    (24.5, 12.0),
    (24.5, -12.0),
    (-24.5, 12.0),
    (-24.5, -12.0),
];
const RUSH_BRUSH_5: [(f32, f32); 4] = [
    (27.0, 13.5),
    (27.0, -13.5),
    (-27.0, 13.5),
    (-27.0, -13.5),
];
const CLASH_STREAM_RECTS: [(f32, f32, f32, f32); 2] = [
    (-2.5, 2.5, -35.0, -9.0),
    (-2.5, 2.5, 9.0, 35.0),
];

/// The wall corners a walker turns at and which of them see one another.
pub struct WallCorners {
    nodes: Vec<(f32, f32)>,
    links: Vec<Vec<(usize, f32)>>,
}

fn build_wall_corners(walls: &[(f32, f32, f32, f32)], obb_walls: &[ObbWall]) -> WallCorners {
    let mut nodes = Vec::with_capacity((walls.len() + obb_walls.len()) * 4);
    for &(x0, x1, z0, z1) in walls {
        for x in [x0 - 0.9, x1 + 0.9] {
            for z in [z0 - 0.9, z1 + 0.9] {
                if !in_wall_in(walls, obb_walls, x, z, 0.45) && !nodes.contains(&(x, z)) {
                    nodes.push((x, z));
                }
            }
        }
    }
    for obb in obb_walls {
        for (x, z) in obb.corners(0.9) {
            if !in_wall_in(walls, obb_walls, x, z, 0.45) && !nodes.contains(&(x, z)) {
                nodes.push((x, z));
            }
        }
    }
    let links = nodes
        .iter()
        .map(|&from| {
            nodes
                .iter()
                .enumerate()
                .filter(|&(_, &to)| to != from && line_clear_in(walls, obb_walls, from, to))
                .map(|(index, &to)| (index, (from.0 - to.0).hypot(from.1 - to.1)))
                .collect()
        })
        .collect();
    WallCorners { nodes, links }
}

static CLASH_CORNERS: LazyLock<WallCorners> =
    LazyLock::new(|| build_wall_corners(&JUNGLE_WALLS, &[]));
static YULE_CORNERS: LazyLock<WallCorners> =
    LazyLock::new(|| build_wall_corners(&YULE_WALLS, &YULE_OBB_WALLS));
static SUMMIT_CORNERS: LazyLock<WallCorners> =
    LazyLock::new(|| build_wall_corners(&SUMMIT_WALLS, &SUMMIT_OBB_WALLS));
static TRAIN_CORNERS: LazyLock<WallCorners> =
    LazyLock::new(|| build_wall_corners(&TRAIN_WALLS, &[]));

/// Static geometry and routing descriptor for a Crownfall map.
pub struct MapLayout {
    pub kind: MapKind,
    pub code: &'static str,
    pub short: bool,
    pub team_size: usize,
    pub lane_count: usize,
    pub rift_pos: (f32, f32),
    pub half_width: Option<f32>,
    pub walls: &'static [(f32, f32, f32, f32)],
    pub obb_walls: &'static [ObbWall],
    pub brush: &'static [(f32, f32)],
    pub snowling_camps: &'static [(f32, f32)],
    pub buff_camps: &'static [(f32, f32)],
    pub stream_rects: &'static [(f32, f32, f32, f32)],
    pub crowns: [(f32, f32); 2],
    pub huts: [(f32, f32); 2],
    pub portals: [(f32, f32); 2],
    pub spar: [(f32, f32); 2],
    pub tower_x: [f32; 3],
    pub base_turn_x: f32,
    pub lane_gates_x: &'static [f32],
    pub boards_z: (f32, f32),
    pub lane_spawns: &'static [(f32, f32)],
    corners: Option<&'static LazyLock<WallCorners>>,
}

static CLASH_LAYOUT: MapLayout = MapLayout {
    kind: MapKind::Clash,
    code: "clash",
    short: false,
    team_size: 4,
    lane_count: 2,
    rift_pos: (0.0, 0.0),
    half_width: None,
    walls: &JUNGLE_WALLS,
    obb_walls: &[],
    brush: &BRUSH,
    snowling_camps: &SNOWLING_CAMPS,
    buff_camps: &BUFF_CAMPS,
    stream_rects: &CLASH_STREAM_RECTS,
    crowns: CROWN_POS,
    huts: HUT_POS,
    portals: PORTALS,
    spar: [(-31.0, 5.0), (31.0, 5.0)],
    tower_x: [16.0, 29.0, 34.0],
    base_turn_x: 24.0,
    lane_gates_x: &[-14.0, 14.0],
    boards_z: BOARDS_Z,
    lane_spawns: &[(32.0, -33.0), (32.0, 33.0), (32.0, 37.0), (32.0, 0.0)],
    corners: Some(&CLASH_CORNERS),
};

static SHOWDOWN_LAYOUT_1: MapLayout = MapLayout {
    kind: MapKind::Rush,
    code: "rush",
    short: true,
    team_size: 1,
    lane_count: 1,
    rift_pos: (0.0, 0.0),
    half_width: Some(12.5),
    walls: &[],
    obb_walls: &[],
    brush: &RUSH_BRUSH_1,
    snowling_camps: &[],
    buff_camps: &[],
    stream_rects: &[],
    crowns: [(-43.5, 0.0), (43.5, 0.0)],
    huts: [(-49.5, 0.0), (49.5, 0.0)],
    portals: PORTALS,
    spar: [(-37.5, 3.8), (37.5, 3.8)],
    tower_x: [13.5, 30.0, 0.0],
    base_turn_x: 31.5,
    lane_gates_x: &[-21.0, 21.0],
    boards_z: BOARDS_Z,
    lane_spawns: &[(39.0, 0.0)],
    corners: None,
};

static SHOWDOWN_LAYOUT_2: MapLayout = MapLayout {
    kind: MapKind::Rush,
    code: "rush",
    short: true,
    team_size: 2,
    lane_count: 1,
    rift_pos: (0.0, 0.0),
    half_width: Some(14.5),
    walls: &[],
    obb_walls: &[],
    brush: &RUSH_BRUSH_2,
    snowling_camps: &[],
    buff_camps: &[],
    stream_rects: &[],
    crowns: [(-50.0, 0.0), (50.0, 0.0)],
    huts: [(-57.0, 0.0), (57.0, 0.0)],
    portals: PORTALS,
    spar: [(-43.0, 4.4), (43.0, 4.4)],
    tower_x: [15.5, 34.5, 0.0],
    base_turn_x: 36.0,
    lane_gates_x: &[-24.0, 24.0],
    boards_z: BOARDS_Z,
    lane_spawns: &[(45.0, -4.0), (45.0, 4.0)],
    corners: None,
};

static RUSH_LAYOUT: MapLayout = MapLayout {
    kind: MapKind::Rush,
    code: "rush",
    short: true,
    team_size: 3,
    lane_count: 1,
    rift_pos: (0.0, 0.0),
    half_width: Some(SHORT_HALF_WIDTH),
    walls: &[],
    obb_walls: &[],
    brush: &RUSH_BRUSH,
    snowling_camps: &[],
    buff_camps: &[],
    stream_rects: &[],
    crowns: [(-58.0, 0.0), (58.0, 0.0)],
    huts: [(-66.0, 0.0), (66.0, 0.0)],
    portals: PORTALS,
    spar: [(-50.0, 5.0), (50.0, 5.0)],
    tower_x: [18.0, 40.0, 0.0],
    base_turn_x: 42.0,
    lane_gates_x: &[-28.0, 28.0],
    boards_z: BOARDS_Z,
    lane_spawns: &[(52.0, -5.0), (52.0, 5.0), (52.0, 0.0), (52.0, 0.0)],
    corners: None,
};

static SHOWDOWN_LAYOUT_4: MapLayout = MapLayout {
    kind: MapKind::Rush,
    code: "rush",
    short: true,
    team_size: 4,
    lane_count: 1,
    rift_pos: (0.0, 0.0),
    half_width: Some(19.0),
    walls: &[],
    obb_walls: &[],
    brush: &RUSH_BRUSH_4,
    snowling_camps: &[],
    buff_camps: &[],
    stream_rects: &[],
    crowns: [(-64.5, 0.0), (64.5, 0.0)],
    huts: [(-73.5, 0.0), (73.5, 0.0)],
    portals: PORTALS,
    spar: [(-55.5, 5.8), (55.5, 5.8)],
    tower_x: [20.0, 44.5, 0.0],
    base_turn_x: 46.5,
    lane_gates_x: &[-31.0, 31.0],
    boards_z: BOARDS_Z,
    lane_spawns: &[(58.0, -6.0), (58.0, 6.0), (58.0, -2.0), (58.0, 2.0)],
    corners: None,
};

static SHOWDOWN_LAYOUT_5: MapLayout = MapLayout {
    kind: MapKind::Rush,
    code: "rush",
    short: true,
    team_size: 5,
    lane_count: 1,
    rift_pos: (0.0, 0.0),
    half_width: Some(21.5),
    walls: &[],
    obb_walls: &[],
    brush: &RUSH_BRUSH_5,
    snowling_camps: &[],
    buff_camps: &[],
    stream_rects: &[],
    crowns: [(-71.0, 0.0), (71.0, 0.0)],
    huts: [(-80.5, 0.0), (80.5, 0.0)],
    portals: PORTALS,
    spar: [(-61.0, 6.5), (61.0, 6.5)],
    tower_x: [22.0, 49.0, 0.0],
    base_turn_x: 51.0,
    lane_gates_x: &[-34.0, 34.0],
    boards_z: BOARDS_Z,
    lane_spawns: &[(64.0, -7.0), (64.0, 7.0), (64.0, -3.5), (64.0, 3.5), (64.0, 0.0)],
    corners: None,
};

static YULETIDE_LAYOUT: MapLayout = MapLayout {
    kind: MapKind::Yuletide,
    code: "yuletide",
    short: false,
    team_size: 4,
    lane_count: 2,
    rift_pos: (0.0, 0.0),
    half_width: None,
    walls: &YULE_WALLS,
    obb_walls: &YULE_OBB_WALLS,
    brush: &YULE_BRUSH,
    snowling_camps: &YULE_SNOWLING_CAMPS,
    buff_camps: &YULE_BUFF_CAMPS,
    stream_rects: &YULE_STREAM_RECTS,
    crowns: [(-61.0, 41.0), (61.0, -41.0)],
    huts: [(-69.0, 48.0), (69.0, -48.0)],
    portals: [(-32.5, -1.5), (32.5, 1.5)],
    spar: [(-3.5, 1.5), (3.5, -1.5)],
    tower_x: [24.0, 44.0, 56.0],
    base_turn_x: 52.0,
    lane_gates_x: &[-24.0, 0.0, 24.0],
    boards_z: (26.0, 28.5),
    lane_spawns: &[(-62.5, 31.0), (-50.5, 43.0), (-54.0, 44.0), (-55.0, 36.0)],
    corners: Some(&YULE_CORNERS),
};

static SUMMIT_LAYOUT: MapLayout = MapLayout {
    kind: MapKind::Summit,
    code: "summit",
    short: false,
    team_size: 5,
    lane_count: 3,
    rift_pos: SUMMIT_RIFT_POS,
    half_width: None,
    walls: &SUMMIT_WALLS,
    obb_walls: &SUMMIT_OBB_WALLS,
    brush: &SUMMIT_BRUSH,
    snowling_camps: &SUMMIT_SNOWLING_CAMPS,
    buff_camps: &SUMMIT_BUFF_CAMPS,
    stream_rects: &YULE_STREAM_RECTS,
    crowns: [
        (-61.0 * SUMMIT_SCALE, 41.0 * SUMMIT_SCALE),
        (61.0 * SUMMIT_SCALE, -41.0 * SUMMIT_SCALE),
    ],
    huts: [
        (-69.0 * SUMMIT_SCALE, 48.0 * SUMMIT_SCALE),
        (69.0 * SUMMIT_SCALE, -48.0 * SUMMIT_SCALE),
    ],
    portals: [
        (-32.5 * SUMMIT_SCALE, -1.5 * SUMMIT_SCALE),
        (32.5 * SUMMIT_SCALE, 1.5 * SUMMIT_SCALE),
    ],
    spar: [
        (SUMMIT_RIFT_POS.0 - 3.5, SUMMIT_RIFT_POS.1 + 1.5),
        (SUMMIT_RIFT_POS.0 + 3.5, SUMMIT_RIFT_POS.1 - 1.5),
    ],
    tower_x: [24.0, 44.0, 56.0],
    base_turn_x: 52.0 * SUMMIT_SCALE,
    lane_gates_x: &[-24.0 * SUMMIT_SCALE, 0.0, 24.0 * SUMMIT_SCALE],
    boards_z: (26.0 * SUMMIT_SCALE, 28.5 * SUMMIT_SCALE),
    lane_spawns: &[
        (-62.5 * SUMMIT_SCALE, 31.0 * SUMMIT_SCALE), // Top
        (-50.5 * SUMMIT_SCALE, 43.0 * SUMMIT_SCALE), // Bottom Carry
        (-54.0 * SUMMIT_SCALE, 44.0 * SUMMIT_SCALE), // Bottom Support
        (-55.0 * SUMMIT_SCALE, 36.0 * SUMMIT_SCALE), // Roamer
        (-51.0 * SUMMIT_SCALE, 32.0 * SUMMIT_SCALE), // Mid
    ],
    corners: Some(&SUMMIT_CORNERS),
};

static TRAIN_LAYOUT: MapLayout = MapLayout {
    kind: MapKind::CrownTrain,
    code: "crown_train",
    short: false,
    team_size: 5,
    lane_count: 1,
    rift_pos: (0.0, 0.0),
    half_width: Some(TRAIN_HALF_Z),
    walls: &TRAIN_WALLS,
    obb_walls: &[],
    brush: &TRAIN_BRUSH,
    snowling_camps: &[],
    buff_camps: &[],
    stream_rects: &[],
    crowns: [(-102.0, 0.0), (102.0, 0.0)],
    huts: [(-110.0, 0.0), (110.0, 0.0)],
    portals: [(-26.0, -26.0), (26.0, 26.0)],
    spar: [(-57.0, 4.0), (57.0, -4.0)],
    tower_x: [25.5, 51.0, 77.52],
    base_turn_x: 84.0,
    lane_gates_x: &[-51.0, 0.0, 51.0],
    boards_z: (44.0, 46.5),
    lane_spawns: &[
        (-94.0, -8.0),
        (-94.0, 8.0),
        (-94.0, -3.5),
        (-94.0, 3.5),
        (-91.0, 0.0),
    ],
    corners: Some(&TRAIN_CORNERS),
};

fn wall_overlap_in(
    walls: &[(f32, f32, f32, f32)],
    obb_walls: &[ObbWall],
    x: f32,
    z: f32,
    margin: f32,
) -> f32 {
    let aabb = walls
        .iter()
        .map(|&(x0, x1, z0, z1)| {
            (x - (x0 - margin))
                .min(x1 + margin - x)
                .min(z - (z0 - margin))
                .min(z1 + margin - z)
                .max(0.0)
        })
        .fold(0.0, f32::max);
    let obb = obb_walls
        .iter()
        .map(|w| w.overlap(x, z, margin))
        .fold(0.0, f32::max);
    aabb.max(obb)
}

fn in_wall_in(
    walls: &[(f32, f32, f32, f32)],
    obb_walls: &[ObbWall],
    x: f32,
    z: f32,
    margin: f32,
) -> bool {
    wall_overlap_in(walls, obb_walls, x, z, margin) > 0.0
}

fn line_clear_in(
    walls: &[(f32, f32, f32, f32)],
    obb_walls: &[ObbWall],
    from: (f32, f32),
    to: (f32, f32),
) -> bool {
    walls
        .iter()
        .all(|&wall| !segment_crosses_wall(from, to, wall, 0.45))
        && obb_walls
            .iter()
            .all(|wall| !wall.segment_crosses(from, to, 0.45))
}

#[derive(Clone, Copy)]
struct FastObb {
    cx: f32,
    cz: f32,
    hx: f32,
    hz: f32,
    sin: f32,
    cos: f32,
    bx: f32,
    bz: f32,
    margin_scale: f32,
    axis_aligned: bool,
}

impl FastObb {
    fn from_wall(w: &ObbWall) -> Self {
        let (sin, cos) = w.yaw.sin_cos();
        let abs_cos = cos.abs();
        let abs_sin = sin.abs();
        Self {
            cx: w.cx,
            cz: w.cz,
            hx: w.hx,
            hz: w.hz,
            sin,
            cos,
            bx: w.hx * abs_cos + w.hz * abs_sin,
            bz: w.hx * abs_sin + w.hz * abs_cos,
            margin_scale: abs_cos + abs_sin,
            axis_aligned: w.yaw == 0.0,
        }
    }
    #[inline]
    fn overlap(&self, x: f32, z: f32, margin: f32) -> f32 {
        let dx = x - self.cx;
        let dz = z - self.cz;
        let m = margin * self.margin_scale;
        if dx.abs() > self.bx + m || dz.abs() > self.bz + m {
            return 0.0;
        }
        let lx = dx * self.cos - dz * self.sin;
        let lz = dx * self.sin + dz * self.cos;
        (lx + self.hx + margin)
            .min(self.hx + margin - lx)
            .min(lz + self.hz + margin)
            .min(self.hz + margin - lz)
            .max(0.0)
    }
    #[inline]
    fn segment_crosses(&self, from: (f32, f32), to: (f32, f32), margin: f32) -> bool {
        let m = margin * self.margin_scale;
        let bx = self.bx + m;
        let bz = self.bz + m;
        if from.0.max(to.0) < self.cx - bx
            || from.0.min(to.0) > self.cx + bx
            || from.1.max(to.1) < self.cz - bz
            || from.1.min(to.1) > self.cz + bz
        {
            return false;
        }
        if self.axis_aligned {
            return segment_crosses_wall(
                from,
                to,
                (self.cx - self.hx, self.cx + self.hx, self.cz - self.hz, self.cz + self.hz),
                margin,
            );
        }
        let (dx0, dz0) = (from.0 - self.cx, from.1 - self.cz);
        let (dx1, dz1) = (to.0 - self.cx, to.1 - self.cz);
        let a = (dx0 * self.cos - dz0 * self.sin, dx0 * self.sin + dz0 * self.cos);
        let b = (dx1 * self.cos - dz1 * self.sin, dx1 * self.sin + dz1 * self.cos);
        segment_crosses_wall(a, b, (-self.hx, self.hx, -self.hz, self.hz), margin)
    }
}

fn fast_obbs(kind: MapKind, obb_walls: &[ObbWall]) -> &'static [FastObb] {
    if obb_walls.is_empty() {
        return &[];
    }
    use std::sync::OnceLock;
    static CACHE: [OnceLock<Vec<FastObb>>; 5] = [
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
    ];
    let slot = match kind {
        MapKind::Clash => 0,
        MapKind::Rush => 1,
        MapKind::Yuletide => 2,
        MapKind::Summit => 3,
        MapKind::CrownTrain => 4,
    };
    CACHE[slot].get_or_init(|| obb_walls.iter().map(FastObb::from_wall).collect())
}

impl MapLayout {
    pub fn get(kind: MapKind) -> &'static MapLayout {
        match kind {
            MapKind::Clash => &CLASH_LAYOUT,
            MapKind::Rush => &RUSH_LAYOUT,
            MapKind::Yuletide => &YULETIDE_LAYOUT,
            MapKind::Summit => &SUMMIT_LAYOUT,
            MapKind::CrownTrain => &TRAIN_LAYOUT,
        }
    }
    pub fn get_showdown(side: usize) -> &'static MapLayout {
        match side {
            0 | 1 => &SHOWDOWN_LAYOUT_1,
            2 => &SHOWDOWN_LAYOUT_2,
            3 => &RUSH_LAYOUT,
            4 => &SHOWDOWN_LAYOUT_4,
            _ => &SHOWDOWN_LAYOUT_5,
        }
    }
    pub fn in_bounds(&self, point: (f32, f32)) -> bool {
        match self.kind {
            MapKind::Clash => point.0.hypot(point.1) <= ARENA_RADIUS,
            MapKind::Rush => {
                let (hx, hz) = showdown_dims(self.team_size);
                point.0.abs() <= hx && point.1.abs() <= hz
            }
            MapKind::Yuletide => yule_in_hex_bounds(point.0, point.1),
            MapKind::Summit => summit_in_bounds(point.0, point.1),
            MapKind::CrownTrain => {
                point.0.abs() <= TRAIN_HALF_X && point.1.abs() <= TRAIN_HALF_Z
            }
        }
    }
    pub fn clamp_bounds(&self, mut point: (f32, f32)) -> (f32, f32) {
        match self.kind {
            MapKind::Clash => {
                let radius = point.0.hypot(point.1);
                if radius > ARENA_RADIUS {
                    point.0 *= ARENA_RADIUS / radius;
                    point.1 *= ARENA_RADIUS / radius;
                }
                point
            }
            MapKind::Rush => {
                let (hx, hz) = showdown_dims(self.team_size);
                point.0 = point.0.clamp(-hx, hx);
                point.1 = point.1.clamp(-hz, hz);
                point
            }
            MapKind::Yuletide => yule_clamp_hex_bounds(point.0, point.1),
            MapKind::Summit => summit_clamp_bounds(point.0, point.1),
            MapKind::CrownTrain => (
                point.0.clamp(-TRAIN_HALF_X, TRAIN_HALF_X),
                point.1.clamp(-TRAIN_HALF_Z, TRAIN_HALF_Z),
            ),
        }
    }
    pub fn lane_z(&self, lane: usize, x: f32) -> f32 {
        match self.kind {
            MapKind::Yuletide | MapKind::Summit => yule_lane_z(lane, x),
            MapKind::CrownTrain => train_rail_point(x / TRAIN_RAIL_HALF_X).1,
            MapKind::Clash | MapKind::Rush => lane_path_z(lane, x),
        }
    }
    pub fn lane_point(&self, lane: usize, t: f32) -> (f32, f32) {
        match self.kind {
            MapKind::Yuletide => yule_lane_point(lane, t),
            MapKind::Summit => summit_lane_point(lane, t),
            MapKind::CrownTrain => train_rail_point(t.clamp(0.0, 1.0) * 2.0 - 1.0),
            MapKind::Clash | MapKind::Rush => {
                let lo = self.crowns[0].0;
                let hi = self.crowns[1].0;
                let x = lo + (hi - lo) * t.clamp(0.0, 1.0);
                (x, self.lane_z(lane, x))
            }
        }
    }
    pub fn lane_progress(&self, lane: usize, point: (f32, f32)) -> f32 {
        match self.kind {
            MapKind::Yuletide => yule_lane_progress(lane, point),
            MapKind::Summit => summit_lane_progress(lane, point),
            MapKind::CrownTrain => (train_rail_closest(point).0 + 1.0) * 0.5,
            MapKind::Clash | MapKind::Rush => {
                let _ = lane;
                let lo = self.crowns[0].0;
                let hi = self.crowns[1].0;
                ((point.0 - lo) / (hi - lo)).clamp(0.0, 1.0)
            }
        }
    }
    pub fn lane_distance(&self, lane: usize, point: (f32, f32)) -> f32 {
        match self.kind {
            MapKind::Yuletide => yule_lane_distance(lane, point),
            MapKind::Summit => summit_lane_distance(lane, point),
            MapKind::CrownTrain => train_rail_closest(point).1,
            MapKind::Clash | MapKind::Rush => {
                let cx = point.0.clamp(self.crowns[0].0, self.crowns[1].0);
                (point.0 - cx).hypot(point.1 - self.lane_z(lane, cx))
            }
        }
    }
    pub fn team_progress(&self, team: u8, point: (f32, f32)) -> f32 {
        let dir = if team == 0 { 1.0 } else { -1.0 };
        match self.kind {
            MapKind::Yuletide | MapKind::Summit => {
                (point.0 - point.1) * std::f32::consts::FRAC_1_SQRT_2 * dir
            }
            MapKind::Clash | MapKind::Rush | MapKind::CrownTrain => point.0 * dir,
        }
    }
    pub fn team_forward(&self, team: u8) -> (f32, f32) {
        let dir = if team == 0 { 1.0 } else { -1.0 };
        match self.kind {
            MapKind::Yuletide | MapKind::Summit => (
                dir * std::f32::consts::FRAC_1_SQRT_2,
                -dir * std::f32::consts::FRAC_1_SQRT_2,
            ),
            MapKind::Clash | MapKind::Rush | MapKind::CrownTrain => (dir, 0.0),
        }
    }
    pub fn wall_overlap(&self, x: f32, z: f32, margin: f32) -> f32 {
        let aabb = self
            .walls
            .iter()
            .map(|&(x0, x1, z0, z1)| {
                (x - (x0 - margin))
                    .min(x1 + margin - x)
                    .min(z - (z0 - margin))
                    .min(z1 + margin - z)
                    .max(0.0)
            })
            .fold(0.0, f32::max);
        let obb = fast_obbs(self.kind, self.obb_walls)
            .iter()
            .map(|w| w.overlap(x, z, margin))
            .fold(0.0, f32::max);
        aabb.max(obb)
    }
    pub fn in_wall(&self, x: f32, z: f32, margin: f32) -> bool {
        for &(x0, x1, z0, z1) in self.walls {
            if x > x0 - margin && x < x1 + margin && z > z0 - margin && z < z1 + margin {
                return true;
            }
        }
        fast_obbs(self.kind, self.obb_walls)
            .iter()
            .any(|w| w.overlap(x, z, margin) > 0.0)
    }
    pub fn line_clear(&self, from: (f32, f32), to: (f32, f32)) -> bool {
        self.walls
            .iter()
            .all(|&wall| !segment_crosses_wall(from, to, wall, 0.45))
            && fast_obbs(self.kind, self.obb_walls)
                .iter()
                .all(|wall| !wall.segment_crosses(from, to, 0.45))
    }
    /// Whether one point sees another over the map: a wall hides whatever is
    /// behind it, exactly where it stops a shot aimed at the wall itself.
    pub fn sight_clear(&self, from: (f32, f32), to: (f32, f32)) -> bool {
        self.walls
            .iter()
            .all(|&wall| !segment_crosses_wall(from, to, wall, 0.0))
            && fast_obbs(self.kind, self.obb_walls)
                .iter()
                .all(|wall| !wall.segment_crosses(from, to, 0.0))
    }
    /// Whether no hiding brush lies strictly between `from` and `to`.
    /// Standing inside a brush always lets you see out of it (and inside it),
    /// while an observer outside a brush cannot see through it to someone hiding behind it.
    pub fn brush_sight_clear(&self, from: (f32, f32), to: (f32, f32)) -> bool {
        let min_x = from.0.min(to.0);
        let max_x = from.0.max(to.0);
        let min_z = from.1.min(to.1);
        let max_z = from.1.max(to.1);
        match self.kind {
            MapKind::Summit | MapKind::Yuletide => {
                let drifts: &[(f32, f32, f32, f32, f32)] = if self.kind == MapKind::Summit {
                    &SUMMIT_BRUSH_DRIFTS
                } else {
                    &YULE_BRUSH_DRIFTS
                };
                for (index, &(cx, cz, yaw, half_len, half_w)) in drifts.iter().enumerate() {
                    let bound = half_len + half_w + 0.5;
                    if max_x < cx - bound || min_x > cx + bound || max_z < cz - bound || min_z > cz + bound {
                        continue;
                    }
                    // Inside the brush: you see out of it, and seeing into a brush is checked separately.
                    if point_in_brush(self.kind, index, from.0, from.1)
                        || point_in_brush(self.kind, index, to.0, to.1)
                    {
                        continue;
                    }
                    let (s, c) = yaw.sin_cos();
                    let (dx0, dz0) = (from.0 - cx, from.1 - cz);
                    let (dx1, dz1) = (to.0 - cx, to.1 - cz);
                    let a = (dx0 * c + dz0 * s, -dx0 * s + dz0 * c);
                    let b = (dx1 * c + dz1 * s, -dx1 * s + dz1 * c);
                    if segment_crosses_wall(a, b, (-half_len, half_len, -half_w, half_w), 0.0) {
                        return false;
                    }
                }
                true
            }
            _ => {
                let r = PILE_RADIUS;
                let r2 = r * r;
                for &(bx, bz) in self.brush {
                    if max_x < bx - r || min_x > bx + r || max_z < bz - r || min_z > bz + r {
                        continue;
                    }
                    let d_from2 = (from.0 - bx).powi(2) + (from.1 - bz).powi(2);
                    let d_to2 = (to.0 - bx).powi(2) + (to.1 - bz).powi(2);
                    if d_from2 < r2 || d_to2 < r2 {
                        continue;
                    }
                    if gap_to_segment(from, to, (bx, bz)) < r {
                        return false;
                    }
                }
                true
            }
        }
    }
    /// Full fog-of-war line of sight: unobstructed by both solid walls and intervening bushes.
    pub fn vision_clear(&self, from: (f32, f32), to: (f32, f32)) -> bool {
        self.sight_clear(from, to) && self.brush_sight_clear(from, to)
    }
    pub fn walk_target(&self, mut target: (f32, f32)) -> (f32, f32) {
        if self.walls.is_empty() && self.obb_walls.is_empty() {
            return if self.kind.is_yule_valley() {
                self.clamp_bounds(target)
            } else {
                target
            };
        }
        // Walls touch one another, so the nearest edge of one may lie inside
        // the next: take the nearest edge that is open ground.
        for _ in 0..4 {
            let mut nearest: Option<(f32, (f32, f32))> = None;
            let mut nearest_open: Option<(f32, (f32, f32))> = None;
            for &(x0, x1, z0, z1) in self.walls {
                if target.0 <= x0 - 0.45
                    || target.0 >= x1 + 0.45
                    || target.1 <= z0 - 0.45
                    || target.1 >= z1 + 0.45
                {
                    continue;
                }
                for edge in [
                    (target.0 - (x0 - 0.9), (x0 - 0.9, target.1)),
                    ((x1 + 0.9) - target.0, (x1 + 0.9, target.1)),
                    (target.1 - (z0 - 0.9), (target.0, z0 - 0.9)),
                    ((z1 + 0.9) - target.1, (target.0, z1 + 0.9)),
                ] {
                    if nearest.is_none_or(|best| edge.0 < best.0) {
                        nearest = Some(edge);
                    }
                    if self.in_bounds(edge.1)
                        && !self.in_wall(edge.1.0, edge.1.1, 0.45)
                        && nearest_open.is_none_or(|best| edge.0 < best.0)
                    {
                        nearest_open = Some(edge);
                    }
                }
            }
            for obb in self.obb_walls {
                if obb.overlap(target.0, target.1, 0.45) <= 0.0 {
                    continue;
                }
                for edge in obb.push_edges(target.0, target.1, 0.9) {
                    if nearest.is_none_or(|best| edge.0 < best.0) {
                        nearest = Some(edge);
                    }
                    if self.in_bounds(edge.1)
                        && !self.in_wall(edge.1.0, edge.1.1, 0.45)
                        && nearest_open.is_none_or(|best| edge.0 < best.0)
                    {
                        nearest_open = Some(edge);
                    }
                }
            }
            match (nearest_open, nearest) {
                (Some((_, open)), _) => return self.clamp_bounds(open),
                (None, Some((_, edge))) => target = edge,
                (None, None) => return self.clamp_bounds(target),
            }
        }
        self.clamp_bounds(target)
    }
    fn best_corner(&self, from: (f32, f32), target: (f32, f32)) -> Option<(f32, f32)> {
        let corners = &**self.corners?;
        let count = corners.nodes.len();
        let reach = |a: (f32, f32), b: (f32, f32)| {
            let dx = a.0 - b.0;
            let dz = a.1 - b.1;
            dx.mul_add(dx, dz * dz).sqrt()
        };
        const HERE: usize = usize::MAX - 1;
        // Reuse thread-local scratch buffers so A* does ZERO heap allocations per path query!
        thread_local! {
            static SCRATCH: std::cell::RefCell<(Vec<f32>, Vec<f32>, Vec<f32>, Vec<usize>, Vec<bool>)> =
                const { std::cell::RefCell::new((Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new())) };
        }
        SCRATCH.with(|cell| {
            let mut s = cell.borrow_mut();
            let (to_goal, direct, cost, first, closed) = &mut *s;
            to_goal.clear();
            direct.clear();
            cost.clear();
            first.clear();
            closed.clear();
            to_goal.extend(corners.nodes.iter().map(|&node| reach(node, target)));
            direct.extend(corners.nodes.iter().map(|&node| reach(from, node)));
            cost.resize(count, f32::INFINITY);
            first.resize(count, usize::MAX);
            closed.resize(count, false);

            let best_end = f32::INFINITY;
            let mut best_first = usize::MAX;
            loop {
                let mut current = usize::MAX;
                let mut best_f = best_end;
                for index in 0..count {
                    if closed[index] {
                        continue;
                    }
                    let g = cost[index].min(direct[index]);
                    let f = g + to_goal[index];
                    if f < best_f {
                        best_f = f;
                        current = index;
                    }
                }
                if current == usize::MAX {
                    break;
                }
                if direct[current] < cost[current] {
                    if self.line_clear(from, corners.nodes[current]) {
                        cost[current] = direct[current];
                        first[current] = if direct[current] < 0.02 { HERE } else { current };
                    }
                    direct[current] = f32::INFINITY;
                    continue;
                }
                closed[current] = true;
                // Because Euclidean `to_goal` is an admissible A* heuristic, the first popped node
                // with direct sight to `target` is guaranteed optimal — return immediately!
                if self.line_clear(corners.nodes[current], target) {
                    best_first = first[current];
                    break;
                }
                let cur_cost = cost[current];
                let cur_first = first[current];
                for &(next, step) in &corners.links[current] {
                    if closed[next] {
                        continue;
                    }
                    let through = cur_cost + step;
                    if through < cost[next] {
                        cost[next] = through;
                        first[next] = if cur_first == HERE { next } else { cur_first };
                    }
                }
            }
            (best_first < HERE).then(|| corners.nodes[best_first])
        })
    }
    /// Nearest open point outside any wall `from` is pressed against.
    fn escape_point(&self, from: (f32, f32)) -> (f32, f32) {
        let walk = self.walk_target(from);
        if (walk.0 - from.0).hypot(walk.1 - from.1) > 0.05 {
            return walk;
        }
        let margin = 0.53;
        let mut best: Option<(f32, (f32, f32))> = None;
        for &(x0, x1, z0, z1) in self.walls {
            if from.0 < x0 - margin
                || from.0 > x1 + margin
                || from.1 < z0 - margin
                || from.1 > z1 + margin
            {
                continue;
            }
            for (dist, pt) in [
                (from.0 - (x0 - margin), (x0 - 0.55, from.1)),
                ((x1 + margin) - from.0, (x1 + 0.55, from.1)),
                (from.1 - (z0 - margin), (from.0, z0 - 0.55)),
                ((z1 + margin) - from.1, (from.0, z1 + 0.55)),
            ] {
                if !self.in_wall(pt.0, pt.1, 0.45) && best.is_none_or(|b| dist < b.0) {
                    best = Some((dist, pt));
                }
            }
        }
        for obb in self.obb_walls {
            if obb.overlap(from.0, from.1, margin) <= 0.0 {
                continue;
            }
            for (dist, pt) in obb.push_edges(from.0, from.1, 0.55) {
                if !self.in_wall(pt.0, pt.1, 0.45) && best.is_none_or(|b| dist < b.0) {
                    best = Some((dist, pt));
                }
            }
        }
        best.map_or(from, |(_, pt)| pt)
    }
    pub fn path_waypoint(&self, from: (f32, f32), target: (f32, f32)) -> (f32, f32) {
        if (self.walls.is_empty() && self.obb_walls.is_empty()) || self.line_clear(from, target) {
            return target;
        }
        if let Some(next) = self.best_corner(from, target) {
            return next;
        }
        let safe = self.escape_point(from);
        if (safe.0 - from.0).hypot(safe.1 - from.1) > 0.05 {
            if let Some(next) = self.best_corner(safe, target) {
                if self.line_clear(from, next) {
                    return next;
                }
            }
            return safe;
        }
        self.best_corner(safe, target).unwrap_or(target)
    }
    pub fn on_stream(&self, x: f32, z: f32) -> bool {
        match self.kind {
            MapKind::Yuletide => yule_on_river(x, z),
            MapKind::Summit => summit_on_river(x, z),
            MapKind::Clash | MapKind::Rush | MapKind::CrownTrain => self
                .stream_rects
                .iter()
                .any(|&(x0, x1, z0, z1)| x >= x0 && x <= x1 && z >= z0 && z <= z1),
        }
    }
    pub fn at_hut(&self, team: u8, x: f32, z: f32) -> bool {
        let hut = self.huts[usize::from(team.min(1))];
        (x - hut.0).hypot(z - hut.1) < FOUNTAIN_RADIUS
    }
    pub(super) fn fountain_spawn(&self, team: u8, slot: usize) -> (f32, f32) {
        if self.kind == MapKind::Summit {
            let offset = (slot as f32 - (self.team_size as f32 - 1.0) * 0.5) * 1.4;
            if team == 0 {
                (-107.0 + offset * 0.7, 107.0 + offset * 0.7)
            } else {
                (107.0 - offset * 0.7, -107.0 - offset * 0.7)
            }
        } else if self.kind == MapKind::Yuletide {
            let offset = (slot as f32 - (self.team_size as f32 - 1.0) * 0.5) * 1.1;
            if team == 0 {
                (-66.8 + offset * 0.6, 46.2 + offset * 0.8)
            } else {
                (66.8 - offset * 0.6, -46.2 - offset * 0.8)
            }
        } else if self.kind == MapKind::CrownTrain {
            let sign = if team == 0 { 1.0 } else { -1.0 };
            (
                self.huts[usize::from(team.min(1))].0,
                sign * (slot as f32 - (self.team_size as f32 - 1.0) * 0.5) * 1.6,
            )
        } else {
            (
                self.huts[usize::from(team.min(1))].0,
                (slot as f32 - (self.team_size as f32 - 1.0) * 0.5) * 1.6,
            )
        }
    }
    pub(super) fn draft_spawn(&self, team: u8, slot: usize) -> (f32, f32) {
        if self.kind == MapKind::Yuletide {
            let offset = (slot as f32 - (self.team_size as f32 - 1.0) * 0.5) * 1.4;
            if team == 0 {
                (-7.0 + offset * 0.5, 4.5 + offset * 0.7)
            } else {
                (7.0 - offset * 0.5, -4.5 - offset * 0.7)
            }
        } else if self.kind == MapKind::Summit {
            let offset = (slot as f32 - (self.team_size as f32 - 1.0) * 0.5) * 1.1;
            let (rx, rz) = SUMMIT_RIFT_POS;
            if team == 0 {
                (rx - 3.5 + offset * 0.5, rz + 4.5 + offset * 0.5)
            } else {
                (rx + 3.5 - offset * 0.5, rz - 4.5 - offset * 0.5)
            }
        } else if self.kind == MapKind::CrownTrain {
            let offset = (slot as f32 - (self.team_size as f32 - 1.0) * 0.5) * 1.6;
            if team == 0 {
                (-66.0, 2.0 + offset)
            } else {
                (66.0, -2.0 - offset)
            }
        } else if self.short {
            (if team == 0 { -54.0 } else { 54.0 }, 2.5 + slot as f32 * 1.7)
        } else {
            draft_spawn(team, slot)
        }
    }
    pub(super) fn draft_bot_spawn(
        &self,
        index: usize,
        count: usize,
        team: u8,
        kind: usize,
        role: usize,
        seed: u64,
    ) -> (f32, f32) {
        if (self.kind.is_yule_valley() || self.short || self.kind == MapKind::CrownTrain) && kind == 1 {
            self.fountain_spawn(team, role)
        } else {
            spawn(index, count, team, kind, role, seed)
        }
    }
    pub(super) fn lane_spawn(
        &self,
        index: usize,
        count: usize,
        p: &Fighter,
        kind: usize,
        seed: u64,
    ) -> (f32, f32) {
        if self.kind.is_yule_valley() && kind == 1 {
            return match p.position {
                Some(position) => {
                    let (bx, bz) = self.lane_spawns[position.min(self.lane_spawns.len() - 1)];
                    if p.team == 0 { (bx, bz) } else { (-bx, -bz) }
                }
                None => self.fountain_spawn(p.team, p.slot),
            };
        }
        if (self.short || self.kind == MapKind::CrownTrain) && kind == 1 {
            return self.fountain_spawn(p.team, p.slot);
        }
        match p.position {
            Some(position) if kind == 1 => {
                let side = if p.team == 0 { -1.0 } else { 1.0 };
                let (x_abs, z) = self.lane_spawns[position.min(self.lane_spawns.len() - 1)];
                (side * x_abs, z)
            }
            _ => spawn(index, count, p.team, kind, p.role, seed),
        }
    }
    pub(super) fn initial_towers(&self, player_count: usize, tuning: &Tuning) -> Vec<Tower> {
        let mut towers = Vec::with_capacity(14);
        if self.short || player_count == SHORT_FORMAT {
            for team in 0..2u8 {
                let sign = if team == 0 { -1.0 } else { 1.0 };
                for (tier, x) in [(0u8, self.tower_x[0]), (1u8, self.tower_x[1])] {
                    towers.push(Tower::new(
                        team,
                        Some(SHORT_LANE),
                        tier,
                        sign * x,
                        0.0,
                        tuning.short_tower_hp[usize::from(tier)],
                    ));
                }
            }
            return towers;
        }
        let share = structure_share(player_count, tuning);
        if self.kind == MapKind::CrownTrain {
            // 4 Checkpoint Gates on the S-curve rail (2 per side: Outer, Inner).
            for team in 0..2u8 {
                let sign = if team == 0 { -1.0 } else { 1.0 };
                for (tier, &gate_s) in TRAIN_GATE_S.iter().enumerate() {
                    let (gx, gz) = train_rail_point(sign * gate_s);
                    towers.push(Tower::new(
                        team,
                        Some(0),
                        tier as u8,
                        gx,
                        gz,
                        tuning.tower_hp[tier] * share,
                    ));
                }
            }
            return towers;
        }
        if self.kind == MapKind::Summit {
            // 3 towers per lane (Outer T1 -> Inner T2 -> Base-Gate T3) across Top, Bot, and Mid
            // plus 1 Base Crown Guard tower per team = 20 towers total (100% (-x, -z) symmetric).
            let side_ts: [f32; 3] = [0.39, 0.24, 0.09];
            let mid_ts: [f32; 3] = [0.38, 0.25, 0.13];
            let base_towers = [(-99.5, 66.9), (99.5, -66.9)];
            for team in 0..2u8 {
                for lane in if player_count < 4 { 1..2 } else { 0..3 } {
                    let ts = if lane == 2 { &mid_ts } else { &side_ts };
                    for (slot, &bt) in ts.iter().enumerate() {
                        let t = if team == 0 { bt } else { 1.0 - bt };
                        let (x, z) = summit_lane_point(lane, t);
                        let tier = if slot == 0 { 0u8 } else { 1u8 };
                        towers.push(Tower::new(
                            team,
                            Some(lane),
                            tier,
                            x,
                            z,
                            tuning.tower_hp[usize::from(tier)] * share,
                        ));
                    }
                }
                let (bx, bz) = base_towers[usize::from(team)];
                towers.push(Tower::new(
                    team,
                    None,
                    2,
                    bx,
                    bz,
                    tuning.tower_hp[2] * share,
                ));
            }
            return towers;
        }
        if self.kind == MapKind::Yuletide {
            // 3 towers per side lane (Outer -> Mid-Inner -> Base-Gate) directly on the hexagonal
            // lane centerline, equidistant from `t = 0.5` river bridges and spaced `< 2 × TOWER_RANGE`
            // (`22.8m`) apart while staying clear of both ski runs.
            let blue_ts: [f32; 3] = [0.330, 0.215, 0.105];
            let base_towers = [(-51.0, 32.0), (51.0, -32.0)];
            for team in 0..2u8 {
                for lane in if player_count < 4 { 1..2 } else { 0..2 } {
                    for (slot, &bt) in blue_ts.iter().enumerate() {
                        let t = if team == 0 { bt } else { 1.0 - bt };
                        let (x, z) = yule_lane_point(lane, t);
                        let tier = if slot == 0 { 0u8 } else { 1u8 };
                        towers.push(Tower::new(
                            team,
                            Some(lane),
                            tier,
                            x,
                            z,
                            tuning.tower_hp[usize::from(tier)] * share,
                        ));
                    }
                }
                if self.kind == MapKind::Summit && player_count >= 4 {
                    let mid_ts = if team == 0 {
                        [(0u8, 0.32_f32), (1u8, 0.16_f32)]
                    } else {
                        [(0u8, 0.68_f32), (1u8, 0.84_f32)]
                    };
                    for (tier, t) in mid_ts {
                        let (x, z) = self.lane_point(2, t);
                        towers.push(Tower::new(
                            team,
                            Some(2),
                            tier,
                            x,
                            z,
                            tuning.tower_hp[usize::from(tier)] * share,
                        ));
                    }
                }
                let (bx, bz) = base_towers[usize::from(team)];
                towers.push(Tower::new(
                    team,
                    None,
                    2,
                    bx,
                    bz,
                    tuning.tower_hp[2] * share,
                ));
            }
            return towers;
        }
        for team in 0..2u8 {
            let sign = if team == 0 { -1.0 } else { 1.0 };
            for lane in if player_count < 4 { 1..2 } else { 0..2 } {
                for tier in 0..2u8 {
                    let x = sign * self.tower_x[usize::from(tier)];
                    towers.push(Tower::new(
                        team,
                        Some(lane),
                        tier,
                        x,
                        self.lane_z(lane, x),
                        tuning.tower_hp[usize::from(tier)] * share,
                    ));
                }
            }
            towers.push(Tower::new(
                team,
                None,
                2,
                sign * self.tower_x[2],
                0.0,
                tuning.tower_hp[2] * share,
            ));
        }
        towers
    }
    pub fn nearest_gate_x(&self, x: f32) -> f32 {
        self.lane_gates_x
            .iter()
            .copied()
            .min_by(|a, b| {
                (a - x)
                    .abs()
                    .total_cmp(&(b - x).abs())
                    .then_with(|| b.total_cmp(a))
            })
            .unwrap_or(x)
    }
    pub(super) fn bot_path(&self, p: &Fighter, target: (f32, f32)) -> (f32, f32) {
        self.path_waypoint((p.runner.x, p.runner.z), self.walk_target(target))
    }
    pub(super) fn gank_waypoint(&self, p: &Fighter, target: (f32, f32)) -> (f32, f32) {
        if self.short {
            return target;
        }
        if self.kind.is_yule_valley() || self.kind == MapKind::CrownTrain {
            return self.bot_path(p, target);
        }
        let pile = self.brush[0];
        let (pile_x, pile_z) = (pile.0.abs(), pile.1.abs());
        let brush_x = if p.team == 0 { -pile_x } else { pile_x };
        let waypoint = if p.runner.z.abs() < pile_z - 2.5 && target.1.abs() > self.boards_z.1 {
            (brush_x, target.1.signum() * pile_z)
        } else if p.runner.z.abs() < self.boards_z.1 && target.1.abs() > self.boards_z.1 {
            let gap_x = if self.kind == MapKind::Clash {
                if p.team == 0 { -GATE_X } else { GATE_X }
            } else {
                self.nearest_gate_x(p.runner.x)
            };
            (gap_x, target.1.signum() * (self.boards_z.1 + 2.0))
        } else {
            target
        };
        self.path_waypoint((p.runner.x, p.runner.z), waypoint)
    }
    pub(super) fn bot_lane_path(&self, p: &Fighter, lane: usize, target: (f32, f32)) -> (f32, f32) {
        if self.kind.is_yule_valley() || self.kind == MapKind::CrownTrain {
            if lane >= self.lane_count {
                return self.bot_path(p, target);
            }
            let pos = (p.runner.x, p.runner.z);
            let my_t = self.lane_progress(lane, pos);
            let my_dist = self.lane_distance(lane, pos);
            let target_t = self.lane_progress(lane, target);
            let target_dist = self.lane_distance(lane, target);
            if self.line_clear(pos, target) && (pos.0 - target.0).hypot(pos.1 - target.1) <= 12.0 {
                return self.bot_path(p, target);
            }
            if my_dist > 8.0 && target_dist <= 8.0 {
                let entry = self.lane_point(lane, my_t);
                return self.bot_path(p, entry);
            }
            if (target_t - my_t).abs() > 0.08 {
                let step_t = (my_t + (target_t - my_t).signum() * 0.06).clamp(0.0, 1.0);
                return self.bot_path(p, self.lane_point(lane, step_t));
            }
            return self.bot_path(p, target);
        }
        let side = if p.team == 0 { -1.0 } else { 1.0 };
        let x = p.runner.x;
        let z = p.runner.z;
        let lane_sign = lane_sign(lane);
        let road_edge = self.boards_z.1 + 2.5;
        // Leave the base by its road instead of cutting across the pond.
        if lane_sign != 0.0 && x * side > 29.5 && z.abs() < road_edge + 5.0 {
            return if (z - lane_sign * road_edge).abs() > 6.0 {
                self.bot_path(p, (side * 35.0, lane_sign * road_edge))
            } else {
                let entry_x = side * 33.0;
                (entry_x, self.lane_z(lane, entry_x))
            };
        }
        let road_z = self.lane_z(lane, x);
        if (z - road_z).abs() > 8.0 && (lane_sign == 0.0 || z * lane_sign < self.boards_z.1 + 1.5)
        {
            let entry_x = self.nearest_gate_x(x);
            return self.bot_path(p, (entry_x, self.lane_z(lane, entry_x)));
        }
        if (target.0 - x).abs() > 9.0 {
            let next_x = x + (target.0 - x).signum() * 7.0;
            return (next_x, self.lane_z(lane, next_x));
        }
        self.bot_path(p, target)
    }
    pub(super) fn dash_landing(
        &self,
        from: (f32, f32),
        yaw: f32,
        range: f32,
    ) -> Option<(f32, f32)> {
        let (dx, dz) = direction(yaw);
        let steps = (range / 0.1).ceil().max(1.0) as usize;
        // A dash may vault a wall when its full landing is clear. If it ends
        // inside a wall or beyond the arena, use the furthest valid landing.
        for step in (1..=steps).rev() {
            let travel = range * step as f32 / steps as f32;
            let landing = (from.0 + dx * travel, from.1 + dz * travel);
            if travel >= 0.15
                && self.in_bounds(landing)
                && !self.in_wall(landing.0, landing.1, 0.45)
            {
                return Some(landing);
            }
        }
        None
    }
}

pub(super) fn distance(a: &Fighter, b: &Fighter) -> f32 {
    (a.runner.x - b.runner.x).hypot(a.runner.z - b.runner.z)
}
pub(super) fn direction(yaw: f32) -> (f32, f32) {
    (yaw.sin(), yaw.cos())
}
pub(super) fn point_in_beam(
    from: (f32, f32),
    to: (f32, f32),
    point: (f32, f32),
    width: f32,
) -> bool {
    let (dx, dz) = (to.0 - from.0, to.1 - from.1);
    let length_sq = dx * dx + dz * dz;
    if length_sq < 0.01 {
        return false;
    }
    let along = ((point.0 - from.0) * dx + (point.1 - from.1) * dz) / length_sq;
    if !(0.0..=1.0).contains(&along) {
        return false;
    }
    (point.0 - from.0 - along * dx).hypot(point.1 - from.1 - along * dz) <= width
}
pub(super) fn inside_jungle_wall(x: f32, z: f32, margin: f32) -> bool {
    MapLayout::get(MapKind::Clash).in_wall(x, z, margin)
}
pub(super) fn dash_landing(
    short: bool,
    from: (f32, f32),
    yaw: f32,
    range: f32,
) -> Option<(f32, f32)> {
    let kind = if short { MapKind::Rush } else { MapKind::Clash };
    MapLayout::get(kind).dash_landing(from, yaw, range)
}
pub(super) fn segment_crosses_wall(
    from: (f32, f32),
    to: (f32, f32),
    wall: (f32, f32, f32, f32),
    margin: f32,
) -> bool {
    let (x0, x1, z0, z1) = wall;
    let mut enter = 0.0_f32;
    let mut exit = 1.0_f32;
    for (start, end, low, high) in [
        (from.0, to.0, x0 - margin, x1 + margin),
        (from.1, to.1, z0 - margin, z1 + margin),
    ] {
        let distance = end - start;
        if distance.abs() < 0.0001 {
            if start > low && start < high {
                continue;
            }
            return false;
        }
        let a = (low - start) / distance;
        let b = (high - start) / distance;
        enter = enter.max(a.min(b));
        exit = exit.min(a.max(b));
        if enter >= exit {
            return false;
        }
    }
    true
}
// Rush is played on its own walled lane, where none of the Clash walls
// stand: the rules ask through these, which know the format.
pub(super) fn in_wall(short: bool, x: f32, z: f32, margin: f32) -> bool {
    !short && inside_jungle_wall(x, z, margin)
}
pub fn line_clear(short: bool, from: (f32, f32), to: (f32, f32)) -> bool {
    short || crownfall_line_clear(from, to)
}
pub fn walk_target(short: bool, target: (f32, f32)) -> (f32, f32) {
    if short {
        target
    } else {
        crownfall_walk_target(target)
    }
}
pub(super) fn path_waypoint(short: bool, from: (f32, f32), target: (f32, f32)) -> (f32, f32) {
    if short {
        target
    } else {
        crownfall_path_waypoint(from, target)
    }
}
pub fn crownfall_line_clear(from: (f32, f32), to: (f32, f32)) -> bool {
    MapLayout::get(MapKind::Clash).line_clear(from, to)
}
/// Whether one point sees another over the map: a wall hides whatever is
/// behind it, exactly where it stops a shot aimed at the wall itself.
pub fn crownfall_sight_clear(from: (f32, f32), to: (f32, f32)) -> bool {
    MapLayout::get(MapKind::Clash).sight_clear(from, to)
}
pub fn crownfall_walk_target(target: (f32, f32)) -> (f32, f32) {
    MapLayout::get(MapKind::Clash).walk_target(target)
}

/// The next point to walk to on the shortest way round the walls. Sight
/// from the start to a corner is only tested once that corner is the best
/// one left, so a walk across the map tests a handful of corners.
pub fn crownfall_path_waypoint(from: (f32, f32), target: (f32, f32)) -> (f32, f32) {
    MapLayout::get(MapKind::Clash).path_waypoint(from, target)
}
/// The side gates in the boards between a lane and the pond are here.
pub const GATE_X: f32 = 14.0;
/// The boards between the lanes and the pond stand between these distances
/// from the middle line.
pub(super) const BOARDS_Z: (f32, f32) = (22.0, 24.5);
pub(super) fn bot_path(short: bool, p: &Fighter, target: (f32, f32)) -> (f32, f32) {
    path_waypoint(short, (p.runner.x, p.runner.z), walk_target(short, target))
}
/// How far ahead of its walk a bot looks for a wall.
pub(super) const BOT_WALL_LOOK: f32 = 1.6;
impl PetArena {
    /// A bot steers straight at whoever it is chasing or fleeing, and the
    /// pond is full of walls: one about to walk into a wall takes the way
    /// round it instead, toward its target when it is walking at one and
    /// otherwise toward the ground the same way on.
    pub(super) fn bot_round_walls(&self, seat: u8, mut input: Input) -> Input {
        if self.kind != 1 || self.short || self.time < DRAFT {
            return input;
        }
        let layout = self.layout();
        let Some(p) = self.players.iter().find(|p| p.seat == seat) else {
            return input;
        };
        let push = input.stick.x.hypot(input.stick.z);
        if push < 0.1 {
            return input;
        }
        let from = (p.runner.x, p.runner.z);
        let (dx, dz) = (input.stick.x / push, input.stick.z / push);
        if layout.line_clear(
            from,
            (from.0 + dx * BOT_WALL_LOOK, from.1 + dz * BOT_WALL_LOOK),
        ) {
            return input;
        }
        let target = match input.arena_target {
            Some(ArenaTarget::Champion { seat }) => self
                .players
                .iter()
                .find(|other| other.seat == seat)
                .map(|other| (other.runner.x, other.runner.z)),
            Some(ArenaTarget::Minion { id }) => self
                .minions
                .iter()
                .find(|m| m.id == id)
                .map(|m| (m.x, m.z)),
            Some(ArenaTarget::Tower { index }) => self
                .towers
                .get(usize::from(index))
                .map(|tower| (tower.x, tower.z)),
            _ => None,
        }
        .filter(|at| {
            let (tx, tz) = (at.0 - from.0, at.1 - from.1);
            tx * dx + tz * dz > 0.5 * tx.hypot(tz)
        });
        let goal = layout.walk_target(target.unwrap_or((from.0 + dx * 12.0, from.1 + dz * 12.0)));
        let turn = layout.path_waypoint(from, goal);
        let (wx, wz) = (turn.0 - from.0, turn.1 - from.1);
        let reach = wx.hypot(wz);
        if reach > 0.05
            && (layout.line_clear(from, turn)
                || layout.in_wall(from.0, from.1, 0.46) && !layout.in_wall(turn.0, turn.1, 0.45))
        {
            input.stick = Stick {
                x: wx / reach * push,
                z: wz / reach * push,
            };
        }
        input
    }
}
pub(super) fn bot_lane_path(
    short: bool,
    p: &Fighter,
    lane: usize,
    target: (f32, f32),
) -> (f32, f32) {
    let kind = if short { MapKind::Rush } else { MapKind::Clash };
    MapLayout::get(kind).bot_lane_path(p, lane, target)
}
/// Where the ten Clash towers stand.
pub fn clash_tower_sites() -> Vec<(f32, f32)> {
    initial_towers(8, &Tuning::default())
        .iter()
        .map(|tower| (tower.x, tower.z))
        .collect()
}
pub(super) fn initial_towers(player_count: usize, tuning: &Tuning) -> Vec<Tower> {
    let kind = if player_count == SHORT_FORMAT {
        MapKind::Rush
    } else {
        MapKind::Clash
    };
    MapLayout::get(kind).initial_towers(player_count, tuning)
}
pub(super) fn spawn(
    index: usize,
    count: usize,
    team: u8,
    kind: usize,
    role: usize,
    seed: u64,
) -> (f32, f32) {
    if kind == 1 {
        let side = if team == 0 { -1.0 } else { 1.0 };
        (side * 36.0, (role as f32 - 1.5) * 3.4)
    } else {
        let angle = index as f32 * std::f32::consts::TAU / count.max(1) as f32
            + (seed % 32) as f32 * std::f32::consts::TAU / 32.0;
        (angle.cos() * 4.4, angle.sin() * 4.4)
    }
}
/// Inside a team's own warming hut.
pub fn at_hut(team: u8, x: f32, z: f32) -> bool {
    MapLayout::get(MapKind::Clash).at_hut(team, x, z)
}
pub(super) fn draft_spawn(team: u8, slot: usize) -> (f32, f32) {
    (if team == 0 { -33.5 } else { 33.5 }, 2.5 + slot as f32 * 1.7)
}
pub(super) fn lane_spawn(
    index: usize,
    count: usize,
    p: &Fighter,
    kind: usize,
    seed: u64,
) -> (f32, f32) {
    MapLayout::get(MapKind::Clash).lane_spawn(index, count, p, kind, seed)
}
