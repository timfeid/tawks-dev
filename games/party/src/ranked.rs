//! Snowdrift ranked rating engine, tier/division mapping, and in-memory fallback store.

use std::collections::{HashMap, HashSet};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

pub const DEFAULT_MMR: i32 = 1200;
pub const MMR_FLOOR: i32 = 200;
pub const PLACEMENTS_NEEDED: u8 = 5;

/// Normalizes a Snowdrift bout format key to its ranked queue key.
pub fn queue_key(format: &str) -> &'static str {
    match format {
        "pet_crownduel" => "snowdrift-duel",
        "pet_crownrush" | "pet_crownrush_2" | "pet_crownrush_4" | "pet_crownrush_5" => {
            "snowdrift-rush"
        }
        "pet_summit" | "pet_crowntrain" | "pet_yuletide" | "pet_teamfight" | _ => "snowdrift",
    }
}

/// Normalizes either a queue key (`"snowdrift-duel"`) or bout format key (`"pet_crownduel"`)
/// to a canonical Snowdrift ranked queue key. Defaults empty/unknown values to `"snowdrift"`.
pub fn normalize_queue(queue: &str) -> &'static str {
    match queue.trim() {
        "snowdrift-duel" | "pet_crownduel" => "snowdrift-duel",
        "snowdrift-rush"
        | "pet_crownrush"
        | "pet_crownrush_2"
        | "pet_crownrush_4"
        | "pet_crownrush_5" => "snowdrift-rush",
        _ => "snowdrift",
    }
}

/// Normalizes a leaderboard scope to `"global"`, `"friends"`, or `"lobby"`.
pub fn normalize_scope(scope: Option<&str>) -> &'static str {
    match scope.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("friends") => "friends",
        Some("lobby") => "lobby",
        _ => "global",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropsKind {
    Gg,
    Clutch,
    TeamPlayer,
}

impl PropsKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "gg" => Some(Self::Gg),
            "clutch" => Some(Self::Clutch),
            "team_player" => Some(Self::TeamPlayer),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gg => "gg",
            Self::Clutch => "clutch",
            Self::TeamPlayer => "team_player",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatProps {
    pub seat: u8,
    pub gg: u32,
    pub clutch: u32,
    pub team_player: u32,
    pub total: u32,
    pub lifetime_total: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropsSummary {
    pub user_id: String,
    pub gg_count: u64,
    pub clutch_count: u64,
    pub team_player_count: u64,
    pub total_props: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Tier {
    Unranked,
    Frost,
    Drift,
    Glaze,
    Rime,
    Glacier,
    Summit,
    Crown,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Unranked => "Unranked",
            Tier::Frost => "Frost",
            Tier::Drift => "Drift",
            Tier::Glaze => "Glaze",
            Tier::Rime => "Rime",
            Tier::Glacier => "Glacier",
            Tier::Summit => "Summit",
            Tier::Crown => "Crown",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "frost" => Tier::Frost,
            "drift" => Tier::Drift,
            "glaze" => Tier::Glaze,
            "rime" => Tier::Rime,
            "glacier" => Tier::Glacier,
            "summit" => Tier::Summit,
            "crown" => Tier::Crown,
            _ => Tier::Unranked,
        }
    }

    pub fn from_mmr(mmr: i32) -> Self {
        match mmr {
            ..=999 => Tier::Frost,
            1000..=1199 => Tier::Drift,
            1200..=1399 => Tier::Glaze,
            1400..=1599 => Tier::Rime,
            1600..=1799 => Tier::Glacier,
            1800..=1999 => Tier::Summit,
            2000.. => Tier::Crown,
        }
    }
}

/// Computes `(tier, division, rp)` from `mmr` and `placements_played`.
///
/// While `placements_played < PLACEMENTS_NEEDED`, returns `(Tier::Unranked, 0, 0)`.
/// For `Crown` (`2000+`), division is `1` and RP is open `mmr - 2000`.
/// Below `Crown`, divisions are `4, 3, 2, 1` (each 50 MMR wide) and `rp = ((mmr % 50) * 2).clamp(0, 99)`.
pub fn division_and_rp(mmr: i32, placements_played: u8) -> (Tier, u8, i32) {
    if placements_played < PLACEMENTS_NEEDED {
        return (Tier::Unranked, 0, 0);
    }
    let m = mmr.max(0);
    if m >= 2000 {
        return (Tier::Crown, 1, m - 2000);
    }
    let tier = Tier::from_mmr(m);
    let tier_floor = if m < 1000 { 800 } else { (m / 200) * 200 };
    let div_offset = ((m - tier_floor).max(0) / 50).min(3);
    let division = (4 - div_offset) as u8;
    let rp = ((m % 50) * 2).clamp(0, 99);
    (tier, division, rp)
}

/// Formats a human-readable rank label, e.g. `"Unranked"`, `"Glaze II"`, `"Summit I"`, `"Crown"`.
pub fn display_label(tier: Tier, division: u8, placements_played: u8) -> String {
    if tier == Tier::Unranked || placements_played < PLACEMENTS_NEEDED {
        return "Unranked".to_string();
    }
    if tier == Tier::Crown {
        return "Crown".to_string();
    }
    let roman = match division {
        1 => "I",
        2 => "II",
        3 => "III",
        _ => "IV",
    };
    format!("{} {roman}", tier.as_str())
}

fn total_rp(mmr: i32) -> i32 {
    let m = mmr.max(0);
    if m >= 2000 {
        4000 + (m - 2000)
    } else {
        m * 2
    }
}

fn rank_order(tier: Tier, division: u8) -> u16 {
    if tier == Tier::Unranked {
        return 0;
    }
    let div_score = if tier == Tier::Crown {
        4
    } else {
        5u16.saturating_sub(u16::from(division)).clamp(1, 4)
    };
    (tier as u16) * 10 + div_score
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankProfile {
    pub user_id: String,
    pub queue: String,
    pub mmr: i32,
    pub peak_mmr: i32,
    pub rp: i32,
    pub tier: String,
    pub division: u8,
    pub label: String,
    pub games: u32,
    pub wins: u32,
    pub losses: u32,
    pub placements_played: u8,
    pub placements_needed: u8,
    pub win_streak: u32,
    pub provisional: bool,
}

impl RankProfile {
    pub fn new(user_id: impl Into<String>, queue: impl Into<String>) -> Self {
        let user_id = user_id.into();
        let queue = normalize_queue(&queue.into()).to_string();
        let (tier, division, rp) = division_and_rp(DEFAULT_MMR, 0);
        let label = display_label(tier, division, 0);
        Self {
            user_id,
            queue,
            mmr: DEFAULT_MMR,
            peak_mmr: DEFAULT_MMR,
            rp,
            tier: tier.as_str().to_string(),
            division,
            label,
            games: 0,
            wins: 0,
            losses: 0,
            placements_played: 0,
            placements_needed: PLACEMENTS_NEEDED,
            win_streak: 0,
            provisional: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankDelta {
    pub user_id: String,
    pub team: u8,
    pub won: bool,
    pub mmr_before: i32,
    pub mmr_after: i32,
    pub rp_before: i32,
    pub rp_after: i32,
    pub rp_delta: i32,
    pub tier_before: String,
    pub div_before: u8,
    pub label_before: String,
    pub tier_after: String,
    pub div_after: u8,
    pub label_after: String,
    pub promoted: bool,
    pub demoted: bool,
    pub placements_played: u8,
    pub placements_needed: u8,
    #[serde(default)]
    pub base_rp: i32,
    #[serde(default)]
    pub upset_rp: i32,
    #[serde(default)]
    pub streak_rp: i32,
    #[serde(default)]
    pub win_streak: u32,
    #[serde(default)]
    pub is_placement: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaderEntry {
    pub rank: u32,
    pub user_id: String,
    pub name: String,
    pub tier: String,
    pub division: u8,
    pub label: String,
    pub mmr: i32,
    pub rp: i32,
    pub wins: u32,
    pub losses: u32,
}

/// Computes post-match MMR/RP deltas for each participant `(profile, team)`.
///
/// Uses team average MMR to compute expected Elo `1 / (1 + 10^((opp - own)/400))`,
/// `K = 48` during the first 5 placements else `K = 24`, `+4` MMR bonus on `win_streak >= 3`,
/// and an MMR floor of `200`.
pub fn compute_match_deltas(profiles: &[(RankProfile, u8)], winner_team: u8) -> Vec<RankDelta> {
    let team_avg = |team: u8| -> f64 {
        let mut sum = 0i64;
        let mut count = 0i64;
        for (p, t) in profiles {
            if *t == team {
                sum += i64::from(p.mmr);
                count += 1;
            }
        }
        if count == 0 {
            f64::from(DEFAULT_MMR)
        } else {
            sum as f64 / count as f64
        }
    };
    let avg_0 = team_avg(0);
    let avg_1 = team_avg(1);

    profiles
        .iter()
        .map(|(p, team)| {
            let own_avg = if *team == 0 { avg_0 } else { avg_1 };
            let opp_avg = if *team == 0 { avg_1 } else { avg_0 };
            let expected = 1.0 / (1.0 + 10.0_f64.powf((opp_avg - own_avg) / 400.0));
            let won = *team == winner_team;
            let actual: f64 = if won { 1.0 } else { 0.0 };
            let placements_before = p.placements_played;
            let is_placement = placements_before < PLACEMENTS_NEEDED;
            let k: f64 = if is_placement {
                48.0
            } else {
                24.0
            };
            let new_streak = if won { p.win_streak + 1 } else { 0 };
            let streak_bonus = if won && new_streak >= 3 { 4 } else { 0 };
            let even_mmr_delta = (k * (actual - 0.5)).round() as i32;
            let elo_mmr_delta = (k * (actual - expected)).round() as i32;
            let raw_delta = elo_mmr_delta + streak_bonus;
            let mmr_before = p.mmr;
            let mmr_after = (mmr_before + raw_delta).max(MMR_FLOOR);

            let placements_after = (placements_before + 1).min(PLACEMENTS_NEEDED);
            let tier_before_enum = Tier::from_str_lossy(&p.tier);
            let (tier_after_enum, div_after, rp_after) =
                division_and_rp(mmr_after, placements_after);
            let label_after = display_label(tier_after_enum, div_after, placements_after);

            let rp_before = p.rp;
            let rp_delta = if placements_after < PLACEMENTS_NEEDED {
                0
            } else if is_placement {
                rp_after - rp_before
            } else {
                total_rp(mmr_after) - total_rp(mmr_before)
            };

            let (base_rp, upset_rp, streak_rp) = if is_placement {
                (rp_delta, 0, 0)
            } else {
                let mmr_with_base = (mmr_before + even_mmr_delta).max(MMR_FLOOR);
                let mmr_with_upset = (mmr_before + elo_mmr_delta).max(MMR_FLOOR);
                (
                    total_rp(mmr_with_base) - total_rp(mmr_before),
                    total_rp(mmr_with_upset) - total_rp(mmr_with_base),
                    total_rp(mmr_after) - total_rp(mmr_with_upset),
                )
            };

            let (promoted, demoted) = if placements_before >= PLACEMENTS_NEEDED {
                let ord_before = rank_order(tier_before_enum, p.division);
                let ord_after = rank_order(tier_after_enum, div_after);
                (ord_after > ord_before, ord_after < ord_before)
            } else {
                (false, false)
            };

            RankDelta {
                user_id: p.user_id.clone(),
                team: *team,
                won,
                mmr_before,
                mmr_after,
                rp_before,
                rp_after,
                rp_delta,
                tier_before: p.tier.clone(),
                div_before: p.division,
                label_before: p.label.clone(),
                tier_after: tier_after_enum.as_str().to_string(),
                div_after,
                label_after,
                promoted,
                demoted,
                placements_played: placements_after,
                placements_needed: PLACEMENTS_NEEDED,
                base_rp,
                upset_rp,
                streak_rp,
                win_streak: new_streak,
                is_placement,
            }
        })
        .collect()
}

/// Derives `(base_rp, upset_rp, streak_rp)` when translating a delta from the web API.
pub(crate) fn derive_rp_breakdown(
    mmr_before: i32,
    mmr_after: i32,
    rp_delta: i32,
    won: bool,
    win_streak: u32,
    is_placement: bool,
) -> (i32, i32, i32) {
    if is_placement {
        return (rp_delta, 0, 0);
    }
    let even_mmr_delta = if won { 12 } else { -12 };
    let streak_bonus = if won && win_streak >= 3 { 4 } else { 0 };
    let mmr_with_base = (mmr_before + even_mmr_delta).max(MMR_FLOOR);
    let base_rp = total_rp(mmr_with_base) - total_rp(mmr_before);
    let mmr_without_streak = (mmr_after - streak_bonus).max(MMR_FLOOR);
    let streak_rp = total_rp(mmr_after) - total_rp(mmr_without_streak);
    let upset_rp = rp_delta - base_rp - streak_rp;
    (base_rp, upset_rp, streak_rp)
}

#[derive(Clone, Debug)]
struct StoredProfile {
    name: String,
    profile: RankProfile,
}

#[derive(Default, Debug)]
struct StoreState {
    profiles: HashMap<(String, String), StoredProfile>,
    recorded: HashMap<(String, u32), Vec<RankDelta>>,
    props: HashMap<String, PropsSummary>,
    prop_events: HashSet<(String, String, String)>,
    friends: HashMap<String, HashSet<String>>,
}

/// Thread-safe in-memory ranked store used locally and as fallback when the web API is unavailable.
#[derive(Default, Debug)]
pub struct InMemoryRankedStore {
    inner: RwLock<StoreState>,
}

impl InMemoryRankedStore {
    /// Returns the player's ranked profile for `queue`, creating a default unranked one if needed.
    pub fn profile(&self, user_id: &str, name: &str, queue: &str) -> RankProfile {
        let queue = normalize_queue(queue);
        let key = (queue.to_string(), user_id.to_string());
        {
            let guard = self.inner.read().unwrap();
            if let Some(existing) = guard.profiles.get(&key) {
                if name.is_empty() || existing.name == name {
                    return existing.profile.clone();
                }
            }
        }
        let mut guard = self.inner.write().unwrap();
        let entry = guard.profiles.entry(key).or_insert_with(|| StoredProfile {
            name: if name.is_empty() {
                user_id.to_string()
            } else {
                name.to_string()
            },
            profile: RankProfile::new(user_id, queue),
        });
        if !name.is_empty() {
            entry.name = name.to_string();
        }
        entry.profile.clone()
    }

    /// Records a ranked match result and applies MMR/RP deltas.
    /// Idempotent on `(match_id, bout_number)`.
    pub fn record_match(
        &self,
        match_id: &str,
        bout_number: u32,
        queue: &str,
        winner_team: u8,
        participants: &[(String, u8)],
    ) -> Vec<RankDelta> {
        let queue = normalize_queue(queue);
        let dedup_key = (match_id.to_string(), bout_number);
        let mut guard = self.inner.write().unwrap();
        if let Some(existing) = guard.recorded.get(&dedup_key) {
            return existing.clone();
        }

        let mut inputs = Vec::with_capacity(participants.len());
        for (user_id, team) in participants {
            let pkey = (queue.to_string(), user_id.clone());
            let stored = guard.profiles.entry(pkey).or_insert_with(|| StoredProfile {
                name: user_id.clone(),
                profile: RankProfile::new(user_id, queue),
            });
            inputs.push((stored.profile.clone(), *team));
        }

        let deltas = compute_match_deltas(&inputs, winner_team);
        for delta in &deltas {
            let pkey = (queue.to_string(), delta.user_id.clone());
            if let Some(stored) = guard.profiles.get_mut(&pkey) {
                let p = &mut stored.profile;
                p.mmr = delta.mmr_after;
                p.peak_mmr = p.peak_mmr.max(delta.mmr_after);
                p.rp = delta.rp_after;
                p.tier = delta.tier_after.clone();
                p.division = delta.div_after;
                p.label = delta.label_after.clone();
                p.games += 1;
                if delta.won {
                    p.wins += 1;
                    p.win_streak += 1;
                } else {
                    p.losses += 1;
                    p.win_streak = 0;
                }
                p.placements_played = delta.placements_played;
                p.provisional = p.placements_played < p.placements_needed;
            }
        }

        guard.recorded.insert(dedup_key, deltas.clone());
        deltas
    }

    /// Returns `(top_entries, me)` sorted by MMR descending (then wins descending),
    /// optionally restricted to `among_user_ids`.
    pub fn leaderboard(
        &self,
        queue: &str,
        viewer_id: &str,
        limit: usize,
        among_user_ids: Option<&[String]>,
    ) -> (Vec<LeaderEntry>, Option<LeaderEntry>) {
        if matches!(among_user_ids, Some(ids) if ids.is_empty()) {
            return (Vec::new(), None);
        }
        let queue = normalize_queue(queue);
        let guard = self.inner.read().unwrap();
        let mut rows: Vec<&StoredProfile> = guard
            .profiles
            .iter()
            .filter(|((q, uid), stored)| {
                q == queue
                    && stored.profile.games > 0
                    && among_user_ids.is_none_or(|ids| ids.iter().any(|id| id == uid))
            })
            .map(|(_, stored)| stored)
            .collect();
        rows.sort_by(|a, b| {
            b.profile
                .mmr
                .cmp(&a.profile.mmr)
                .then_with(|| b.profile.wins.cmp(&a.profile.wins))
                .then_with(|| b.profile.games.cmp(&a.profile.games))
                .then_with(|| a.profile.user_id.cmp(&b.profile.user_id))
        });

        let mut entries = Vec::with_capacity(rows.len().min(limit));
        let mut me = None;
        for (idx, stored) in rows.iter().enumerate() {
            let entry = LeaderEntry {
                rank: (idx + 1) as u32,
                user_id: stored.profile.user_id.clone(),
                name: stored.name.clone(),
                tier: stored.profile.tier.clone(),
                division: stored.profile.division,
                label: stored.profile.label.clone(),
                mmr: stored.profile.mmr,
                rp: stored.profile.rp,
                wins: stored.profile.wins,
                losses: stored.profile.losses,
            };
            if !viewer_id.is_empty() && stored.profile.user_id == viewer_id {
                me = Some(entry.clone());
            }
            if idx < limit {
                entries.push(entry);
            }
        }
        (entries, me)
    }

    /// Registers a symmetric friendship in the local in-memory store (used by offline fallback/tests).
    pub fn add_friend(&self, user_a: &str, user_b: &str) {
        if user_a == user_b || user_a.is_empty() || user_b.is_empty() {
            return;
        }
        let mut guard = self.inner.write().unwrap();
        guard
            .friends
            .entry(user_a.to_string())
            .or_default()
            .insert(user_b.to_string());
        guard
            .friends
            .entry(user_b.to_string())
            .or_default()
            .insert(user_a.to_string());
    }

    /// Returns known friends for `user_id` (excluding `user_id` unless added), or empty if none recorded.
    pub fn known_friends(&self, user_id: &str) -> Vec<String> {
        let guard = self.inner.read().unwrap();
        guard
            .friends
            .get(user_id)
            .map(|set| set.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Records a commendation idempotently on `(match_id, giver_user_id, recipient_user_id)`.
    pub fn give_props(
        &self,
        match_id: &str,
        giver_user_id: &str,
        recipient_user_id: &str,
        kind: PropsKind,
    ) -> Result<PropsSummary, String> {
        if match_id.trim().is_empty() {
            return Err("Invalid match_id".into());
        }
        if giver_user_id.trim().is_empty() || recipient_user_id.trim().is_empty() {
            return Err("Invalid user_id".into());
        }
        if giver_user_id == recipient_user_id {
            return Err("Cannot give props to yourself".into());
        }
        let mut guard = self.inner.write().unwrap();
        let event_key = (
            match_id.to_string(),
            giver_user_id.to_string(),
            recipient_user_id.to_string(),
        );
        if guard.prop_events.insert(event_key) {
            let entry = guard
                .props
                .entry(recipient_user_id.to_string())
                .or_insert_with(|| PropsSummary {
                    user_id: recipient_user_id.to_string(),
                    ..Default::default()
                });
            match kind {
                PropsKind::Gg => entry.gg_count += 1,
                PropsKind::Clutch => entry.clutch_count += 1,
                PropsKind::TeamPlayer => entry.team_player_count += 1,
            }
            entry.total_props += 1;
        }
        Ok(guard
            .props
            .get(recipient_user_id)
            .cloned()
            .unwrap_or_else(|| PropsSummary {
                user_id: recipient_user_id.to_string(),
                ..Default::default()
            }))
    }

    pub fn props_summaries(&self, user_ids: &[String]) -> Vec<PropsSummary> {
        let guard = self.inner.read().unwrap();
        user_ids
            .iter()
            .map(|uid| {
                guard
                    .props
                    .get(uid)
                    .cloned()
                    .unwrap_or_else(|| PropsSummary {
                        user_id: uid.clone(),
                        ..Default::default()
                    })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_key_normalizes_formats() {
        assert_eq!(queue_key("pet_crownduel"), "snowdrift-duel");
        assert_eq!(queue_key("pet_crownrush"), "snowdrift-rush");
        assert_eq!(queue_key("pet_teamfight"), "snowdrift");
        assert_eq!(queue_key("pet_yuletide"), "snowdrift");
        assert_eq!(queue_key("other"), "snowdrift");
        assert_eq!(normalize_queue(""), "snowdrift");
        assert_eq!(normalize_queue("snowdrift-duel"), "snowdrift-duel");
        assert_eq!(normalize_queue("snowdrift-rush"), "snowdrift-rush");
    }

    #[test]
    fn tier_boundaries_and_divisions_match_spec() {
        assert_eq!(division_and_rp(1500, 0), (Tier::Unranked, 0, 0));
        assert_eq!(display_label(Tier::Glaze, 2, 4), "Unranked");
        assert_eq!(display_label(Tier::Unranked, 0, 5), "Unranked");

        assert_eq!(division_and_rp(200, 5), (Tier::Frost, 4, 0));
        assert_eq!(division_and_rp(849, 5), (Tier::Frost, 4, 98));
        assert_eq!(division_and_rp(850, 5), (Tier::Frost, 3, 0));
        assert_eq!(division_and_rp(950, 5), (Tier::Frost, 1, 0));
        assert_eq!(division_and_rp(999, 5), (Tier::Frost, 1, 98));

        assert_eq!(division_and_rp(1000, 5), (Tier::Drift, 4, 0));
        assert_eq!(division_and_rp(1199, 5), (Tier::Drift, 1, 98));

        assert_eq!(division_and_rp(1200, 5), (Tier::Glaze, 4, 0));
        assert_eq!(division_and_rp(1325, 5), (Tier::Glaze, 2, 50));
        assert_eq!(display_label(Tier::Glaze, 2, 5), "Glaze II");

        assert_eq!(division_and_rp(1400, 5), (Tier::Rime, 4, 0));
        assert_eq!(division_and_rp(1600, 5), (Tier::Glacier, 4, 0));
        assert_eq!(division_and_rp(1800, 5), (Tier::Summit, 4, 0));
        assert_eq!(division_and_rp(1950, 5), (Tier::Summit, 1, 0));
        assert_eq!(display_label(Tier::Summit, 1, 5), "Summit I");

        assert_eq!(division_and_rp(2000, 5), (Tier::Crown, 1, 0));
        assert_eq!(division_and_rp(2275, 5), (Tier::Crown, 1, 275));
        assert_eq!(display_label(Tier::Crown, 1, 5), "Crown");
    }

    #[test]
    fn placements_use_k48_and_reveal_on_fifth_match() {
        let store = InMemoryRankedStore::default();
        for bout in 1..=4 {
            let deltas = store.record_match(
                "m-place",
                bout,
                "snowdrift",
                0,
                &[("alice".into(), 0), ("bob".into(), 1)],
            );
            let a = &deltas[0];
            assert!(a.won);
            assert_eq!(a.placements_played, bout as u8);
            assert_eq!(a.label_before, "Unranked");
            assert_eq!(a.label_after, "Unranked");
            if bout == 1 {
                assert_eq!(a.mmr_after - a.mmr_before, 24); // K=48 * 0.5
            } else {
                assert!(a.mmr_after > a.mmr_before);
            }
            assert!(!a.promoted && !a.demoted);
        }

        let fifth = store.record_match(
            "m-place",
            5,
            "snowdrift",
            0,
            &[("alice".into(), 0), ("bob".into(), 1)],
        );
        let a = &fifth[0];
        assert_eq!(a.placements_played, 5);
        assert_eq!(a.label_before, "Unranked");
        assert_ne!(a.label_after, "Unranked");
        assert!(!a.promoted, "placement reveal is not a promotion");
        assert!(a.rp_delta > 0);
        let alice = store.profile("alice", "Alice", "snowdrift");
        assert!(!alice.provisional);
        assert_eq!(alice.wins, 5);
        assert_eq!(alice.games, 5);
    }

    #[test]
    fn post_placement_elo_win_streak_bonus_and_mmr_floor() {
        let mut p_streak2 = RankProfile::new("a", "snowdrift");
        p_streak2.placements_played = 5;
        p_streak2.provisional = false;
        p_streak2.win_streak = 2;
        p_streak2.tier = "Glaze".into();
        p_streak2.division = 4;
        p_streak2.label = "Glaze IV".into();

        let mut p_opp = RankProfile::new("b", "snowdrift");
        p_opp.placements_played = 5;
        p_opp.provisional = false;
        p_opp.tier = "Glaze".into();
        p_opp.division = 4;
        p_opp.label = "Glaze IV".into();

        let deltas = compute_match_deltas(&[(p_streak2, 0), (p_opp, 1)], 0);
        // K=24 * 0.5 = +12, plus +4 win streak bonus on 3rd win = +16
        assert_eq!(deltas[0].mmr_after - deltas[0].mmr_before, 16);
        assert_eq!(deltas[0].rp_delta, 32);
        // Loser: K=24 * -0.5 = -12
        assert_eq!(deltas[1].mmr_after - deltas[1].mmr_before, -12);
        assert_eq!(deltas[1].rp_delta, -24);

        // MMR floor 200
        let mut low = RankProfile::new("low", "snowdrift");
        low.mmr = 205;
        low.placements_played = 5;
        low.provisional = false;
        low.tier = "Frost".into();
        low.division = 4;
        low.label = "Frost IV".into();
        let mut high = RankProfile::new("high", "snowdrift");
        high.mmr = 205;
        high.placements_played = 5;
        let floor_deltas = compute_match_deltas(&[(low, 0), (high, 1)], 1);
        assert_eq!(floor_deltas[0].mmr_after, MMR_FLOOR);
    }

    #[test]
    fn store_is_idempotent_and_sorts_leaderboard() {
        let store = InMemoryRankedStore::default();
        store.profile("alice", "Alice", "snowdrift");
        store.profile("bob", "Bob", "snowdrift");
        store.profile("carol", "Carol", "snowdrift");

        let d1 = store.record_match(
            "mm-1",
            1,
            "snowdrift",
            0,
            &[("alice".into(), 0), ("bob".into(), 1)],
        );
        let d1_dup = store.record_match(
            "mm-1",
            1,
            "snowdrift",
            0,
            &[("alice".into(), 0), ("bob".into(), 1)],
        );
        assert_eq!(d1, d1_dup);
        assert_eq!(store.profile("alice", "Alice", "snowdrift").games, 1);

        // Carol never played, so excluded from leaderboard
        let (entries, me) = store.leaderboard("snowdrift", "bob", 10, None);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].user_id, "alice");
        assert_eq!(entries[0].rank, 1);
        assert_eq!(entries[1].user_id, "bob");
        assert_eq!(entries[1].rank, 2);
        assert_eq!(me.as_ref().map(|m| m.user_id.as_str()), Some("bob"));
        assert_eq!(me.as_ref().map(|m| m.rank), Some(2));
    }

    #[test]
    fn rank_delta_rp_breakdown_satisfies_exact_sum_invariant() {
        let make_profile = |id: &str, mmr: i32, placements: u8, streak: u32| -> RankProfile {
            let mut p = RankProfile::new(id, "snowdrift");
            p.mmr = mmr;
            p.placements_played = placements;
            p.provisional = placements < PLACEMENTS_NEEDED;
            p.win_streak = streak;
            let (tier, division, rp) = division_and_rp(mmr, placements);
            p.tier = tier.as_str().to_string();
            p.division = division;
            p.rp = rp;
            p.label = display_label(tier, division, placements);
            p
        };

        // Placements 1..=5
        let store = InMemoryRankedStore::default();
        for bout in 1..=5 {
            let ds = store.record_match(
                "m-inv-place",
                bout,
                "snowdrift",
                0,
                &[("a".into(), 0), ("b".into(), 1)],
            );
            for d in ds {
                assert!(d.is_placement);
                assert_eq!(d.base_rp + d.upset_rp + d.streak_rp, d.rp_delta);
            }
        }

        // Even win with streak >= 3
        let a = make_profile("a", 1200, 5, 2);
        let b = make_profile("b", 1200, 5, 0);
        let ds = compute_match_deltas(&[(a, 0), (b, 1)], 0);
        assert!(!ds[0].is_placement);
        assert_eq!(ds[0].win_streak, 3);
        assert_eq!(ds[0].base_rp, 24);
        assert_eq!(ds[0].upset_rp, 0);
        assert_eq!(ds[0].streak_rp, 8);
        assert_eq!(ds[0].base_rp + ds[0].upset_rp + ds[0].streak_rp, ds[0].rp_delta);
        assert_eq!(ds[1].base_rp, -24);
        assert_eq!(ds[1].upset_rp, 0);
        assert_eq!(ds[1].streak_rp, 0);
        assert_eq!(ds[1].base_rp + ds[1].upset_rp + ds[1].streak_rp, ds[1].rp_delta);

        // Upset win (underdog beats stronger foe) & favored loss
        let underdog = make_profile("underdog", 1100, 5, 0);
        let favorite = make_profile("favorite", 1500, 5, 4);
        let upset_win = compute_match_deltas(&[(underdog.clone(), 0), (favorite.clone(), 1)], 0);
        assert!(upset_win[0].upset_rp > 0);
        assert!(upset_win[1].upset_rp < 0);
        for d in &upset_win {
            assert_eq!(d.base_rp + d.upset_rp + d.streak_rp, d.rp_delta);
        }

        // Loss to stronger foe mitigates penalty (positive upset_rp)
        let underdog_loss = compute_match_deltas(&[(underdog, 0), (favorite, 1)], 1);
        assert!(underdog_loss[0].upset_rp > 0);
        assert!(underdog_loss[1].upset_rp < 0);
        for d in &underdog_loss {
            assert_eq!(d.base_rp + d.upset_rp + d.streak_rp, d.rp_delta);
        }

        // Crown boundary crossing + streak
        let near_crown = make_profile("near", 1995, 5, 3);
        let crown_opp = make_profile("crown", 2050, 5, 0);
        let cross = compute_match_deltas(&[(near_crown, 0), (crown_opp, 1)], 0);
        for d in &cross {
            assert_eq!(d.base_rp + d.upset_rp + d.streak_rp, d.rp_delta);
        }

        // MMR floor clamping
        let low = make_profile("low", 205, 5, 0);
        let high = make_profile("high", 400, 5, 0);
        let floored = compute_match_deltas(&[(low, 0), (high, 1)], 1);
        assert_eq!(floored[0].mmr_after, MMR_FLOOR);
        for d in &floored {
            assert_eq!(d.base_rp + d.upset_rp + d.streak_rp, d.rp_delta);
        }
    }

    #[test]
    fn in_memory_store_props_and_scoped_leaderboard() {
        let store = InMemoryRankedStore::default();
        store.record_match("m1", 1, "snowdrift", 0, &[("a".into(), 0), ("b".into(), 1)]);
        store.record_match("m2", 1, "snowdrift", 0, &[("a".into(), 0), ("c".into(), 1)]);

        // Cohort filter re-ranks within cohort (`c` lost to higher-MMR `a`, so `c` > `b` MMR)
        let cohort = vec!["b".to_string(), "c".to_string()];
        let (entries, me) = store.leaderboard("snowdrift", "b", 10, Some(&cohort));
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].user_id, "c");
        assert_eq!(entries[0].rank, 1);
        assert_eq!(entries[1].user_id, "b");
        assert_eq!(entries[1].rank, 2);
        assert_eq!(me.as_ref().map(|m| m.rank), Some(2));

        // Props idempotency and self-vote rejection
        assert!(store.give_props("m1", "a", "a", PropsKind::Gg).is_err());
        let s1 = store.give_props("m1", "a", "b", PropsKind::Clutch).unwrap();
        assert_eq!(s1.clutch_count, 1);
        assert_eq!(s1.total_props, 1);
        let s1_dup = store.give_props("m1", "a", "b", PropsKind::Gg).unwrap();
        assert_eq!(s1_dup.total_props, 1);
        assert_eq!(s1_dup.gg_count, 0);
    }
}
