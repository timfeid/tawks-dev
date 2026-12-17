//! Cross-lobby challenge codes and quick matchmaking for Snowdrift formats.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use rand::Rng;

const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const CODE_LEN: usize = 4;

/// Supported Snowdrift formats for cross-lobby and standalone play.
pub fn valid_format(f: &str) -> bool {
    matches!(
        f,
        "pet_teamfight"
            | "pet_yuletide"
            | "pet_summit"
            | "pet_crowntrain"
            | "pet_crownrush"
            | "pet_crownduel"
            | "pet_crownrush_2"
            | "pet_crownrush_4"
            | "pet_crownrush_5"
    )
}

/// Number of players per team for a Snowdrift format.
pub fn team_cap(format: &str) -> usize {
    match format {
        "pet_crownduel" => 1,
        "pet_crownrush_2" => 2,
        "pet_crownrush" => 3,
        "pet_crownrush_4" | "pet_teamfight" | "pet_yuletide" => 4,
        "pet_crownrush_5" | "pet_summit" | "pet_crowntrain" => 5,
        _ => 4,
    }
}

#[derive(Clone, Debug)]
struct ChallengeEntry {
    lobby_id: String,
    format: String,
}

/// Registry of active 4-character lobby-vs-lobby challenge codes.
#[derive(Default, Debug)]
pub struct ChallengeRegistry {
    by_code: HashMap<String, ChallengeEntry>,
    by_lobby: HashMap<String, String>,
}

impl ChallengeRegistry {
    /// Creates a unique 4-char uppercase code for `lobby_id`, replacing any prior
    /// challenge from that lobby.
    pub fn create(&mut self, lobby_id: &str, format: &str) -> String {
        self.cancel(lobby_id);
        let mut rng = rand::rng();
        let code = loop {
            let mut buf = String::with_capacity(CODE_LEN);
            for _ in 0..CODE_LEN {
                let idx = rng.random_range(0..CODE_ALPHABET.len());
                buf.push(CODE_ALPHABET[idx] as char);
            }
            if !self.by_code.contains_key(&buf) {
                break buf;
            }
        };
        self.by_code.insert(
            code.clone(),
            ChallengeEntry {
                lobby_id: lobby_id.to_string(),
                format: format.to_string(),
            },
        );
        self.by_lobby.insert(lobby_id.to_string(), code.clone());
        code
    }

    /// Consumes a challenge by case-insensitive trimmed `code`. Rejects joining
    /// your own lobby and removes the code only on a valid match.
    pub fn take_by_code(
        &mut self,
        code: &str,
        joining_lobby_id: &str,
    ) -> Result<(String, String), String> {
        let normalized = code.trim().to_ascii_uppercase();
        if normalized.is_empty() {
            return Err("Enter a challenge code.".to_string());
        }
        let Some(entry) = self.by_code.get(&normalized) else {
            return Err("Challenge code not found or expired.".to_string());
        };
        if entry.lobby_id == joining_lobby_id {
            return Err("You cannot join your own lobby's challenge.".to_string());
        }
        let entry = self.by_code.remove(&normalized).unwrap();
        self.by_lobby.remove(&entry.lobby_id);
        Ok((entry.lobby_id, entry.format))
    }

    /// Cancels any active challenge created by `lobby_id`.
    pub fn cancel(&mut self, lobby_id: &str) -> bool {
        let Some(code) = self.by_lobby.remove(lobby_id) else {
            return false;
        };
        self.by_code.remove(&code);
        true
    }

    /// Returns `(code, format)` if `lobby_id` has an active challenge.
    pub fn active_for(&self, lobby_id: &str) -> Option<(&str, &str)> {
        let code = self.by_lobby.get(lobby_id)?;
        let entry = self.by_code.get(code)?;
        Some((code.as_str(), entry.format.as_str()))
    }

    /// Returns the format for `code` without consuming it, if active.
    pub fn active_format_for_code(&self, code: &str) -> Option<&str> {
        let normalized = code.trim().to_ascii_uppercase();
        self.by_code.get(&normalized).map(|e| e.format.as_str())
    }
}

/// Default MMR assigned when no ranked profile MMR is provided.
pub const DEFAULT_AVG_MMR: i32 = 1200;

/// Expanding MMR tolerance for ranked matchmaking: `150 + (wait_secs / 10) * 50`, capped at `600`.
pub fn mmr_tolerance(wait_secs: u64) -> i32 {
    (150 + (wait_secs / 10).saturating_mul(50)).min(600) as i32
}

/// One lobby waiting in the quick matchmaking queue.
#[derive(Clone, Debug)]
pub struct QueuedLobby {
    pub lobby_id: String,
    pub format: String,
    pub ranked: bool,
    pub player_count: usize,
    pub avg_mmr: i32,
    pub enqueued_at: Instant,
}

/// Snapshot of queue progress for a queued lobby.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueueSnapshot {
    pub format: String,
    pub ranked: bool,
    pub elapsed_secs: u32,
    pub queued_players: usize,
    pub needed_players: usize,
    pub status: String,
}

/// A matched pair of Blue and Red lobby groups ready for a cross-lobby match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchedPair {
    pub format: String,
    pub ranked: bool,
    pub blue_lobbies: Vec<String>,
    pub red_lobbies: Vec<String>,
}

/// Quick matchmaking queue that packs intact lobbies into Blue and Red teams.
#[derive(Default, Debug)]
pub struct Matchmaker {
    queue: Vec<QueuedLobby>,
}

impl Matchmaker {
    /// Adds or replaces `lobby_id` in the queue with default MMR (`1200`).
    pub fn enqueue(
        &mut self,
        lobby_id: String,
        format: String,
        ranked: bool,
        player_count: usize,
    ) -> Result<(), String> {
        self.enqueue_at_with_mmr(
            lobby_id,
            format,
            ranked,
            player_count,
            DEFAULT_AVG_MMR,
            Instant::now(),
        )
    }

    /// Adds or replaces `lobby_id` in the queue with explicit `avg_mmr`.
    pub fn enqueue_with_mmr(
        &mut self,
        lobby_id: String,
        format: String,
        ranked: bool,
        player_count: usize,
        avg_mmr: i32,
    ) -> Result<(), String> {
        self.enqueue_at_with_mmr(
            lobby_id,
            format,
            ranked,
            player_count,
            avg_mmr,
            Instant::now(),
        )
    }

    pub fn enqueue_at(
        &mut self,
        lobby_id: String,
        format: String,
        ranked: bool,
        player_count: usize,
        enqueued_at: Instant,
    ) -> Result<(), String> {
        self.enqueue_at_with_mmr(
            lobby_id,
            format,
            ranked,
            player_count,
            DEFAULT_AVG_MMR,
            enqueued_at,
        )
    }

    pub fn enqueue_at_with_mmr(
        &mut self,
        lobby_id: String,
        format: String,
        ranked: bool,
        player_count: usize,
        avg_mmr: i32,
        enqueued_at: Instant,
    ) -> Result<(), String> {
        if !valid_format(&format) {
            return Err("Unsupported Snowdrift format.".to_string());
        }
        let cap = team_cap(&format);
        if player_count == 0 {
            return Err("Your lobby needs at least one player to queue.".to_string());
        }
        if player_count > cap {
            return Err(format!(
                "Too many players ({player_count}) for {format} (max {cap} per team)."
            ));
        }
        self.dequeue(&lobby_id);
        self.queue.push(QueuedLobby {
            lobby_id,
            format,
            ranked,
            player_count,
            avg_mmr,
            enqueued_at,
        });
        Ok(())
    }

    /// Updates the player count of an already queued lobby, or dequeues if 0 / over cap.
    pub fn update_player_count(&mut self, lobby_id: &str, player_count: usize) -> bool {
        let Some(pos) = self.queue.iter().position(|q| q.lobby_id == lobby_id) else {
            return false;
        };
        let cap = team_cap(&self.queue[pos].format);
        if player_count == 0 || player_count > cap {
            self.queue.remove(pos);
            return false;
        }
        self.queue[pos].player_count = player_count;
        true
    }

    /// Removes `lobby_id` from the queue if present.
    pub fn dequeue(&mut self, lobby_id: &str) -> bool {
        let before = self.queue.len();
        self.queue.retain(|q| q.lobby_id != lobby_id);
        self.queue.len() != before
    }

    /// Current queue status for `lobby_id`, if queued.
    pub fn status_for(&self, lobby_id: &str) -> Option<QueueSnapshot> {
        self.status_for_at(lobby_id, Instant::now())
    }

    pub fn status_for_at(&self, lobby_id: &str, now: Instant) -> Option<QueueSnapshot> {
        let entry = self.queue.iter().find(|q| q.lobby_id == lobby_id)?;
        Some(self.snapshot_for_entry(entry, now))
    }

    /// Returns snapshots for all currently queued lobbies.
    pub fn all_statuses_at(&self, now: Instant) -> Vec<(String, QueueSnapshot)> {
        self.queue
            .iter()
            .map(|entry| (entry.lobby_id.clone(), self.snapshot_for_entry(entry, now)))
            .collect()
    }

    fn snapshot_for_entry(&self, entry: &QueuedLobby, now: Instant) -> QueueSnapshot {
        let queued_players = self
            .queue
            .iter()
            .filter(|q| q.format == entry.format && q.ranked == entry.ranked)
            .map(|q| q.player_count)
            .sum();
        let needed_players = team_cap(&entry.format) * 2;
        QueueSnapshot {
            format: entry.format.clone(),
            ranked: entry.ranked,
            elapsed_secs: now.saturating_duration_since(entry.enqueued_at).as_secs() as u32,
            queued_players,
            needed_players,
            status: "searching".to_string(),
        }
    }

    /// Pops ready matches from the queue without ever splitting a lobby across teams.
    pub fn poll_matches(&mut self, fill_timeout: Duration) -> Vec<MatchedPair> {
        self.poll_matches_at(fill_timeout, Instant::now())
    }

    pub fn poll_matches_at(&mut self, fill_timeout: Duration, now: Instant) -> Vec<MatchedPair> {
        let mut groups: BTreeMap<(String, bool), Vec<QueuedLobby>> = BTreeMap::new();
        for entry in self.queue.drain(..) {
            groups
                .entry((entry.format.clone(), entry.ranked))
                .or_default()
                .push(entry);
        }

        let mut matched = Vec::new();
        let mut remaining = Vec::new();

        for ((format, ranked), mut entries) in groups {
            entries.sort_by_key(|e| e.enqueued_at);
            let cap = team_cap(&format);

            if ranked {
                // 1. Ranked full matches paired by closest MMR within expanding tolerance.
                let mut anchor = 0usize;
                while anchor < entries.len() {
                    if let Some((blue_idx, red_idx)) =
                        find_ranked_full_match(&entries, anchor, cap, now)
                    {
                        matched.push(extract_pair(&mut entries, &format, true, blue_idx, red_idx));
                        anchor = 0;
                    } else {
                        anchor += 1;
                    }
                }

                // 2. Ranked partial matches after fill_timeout: require both Blue and Red
                //    human lobbies within expanding MMR tolerance, NEVER bot-backfill.
                let mut anchor = 0usize;
                while anchor < entries.len() {
                    let wait = now.saturating_duration_since(entries[anchor].enqueued_at);
                    if wait < fill_timeout {
                        anchor += 1;
                        continue;
                    }
                    if let Some((blue_idx, red_idx)) =
                        find_ranked_partial_match(&entries, anchor, cap, now)
                    {
                        matched.push(extract_pair(&mut entries, &format, true, blue_idx, red_idx));
                        anchor = 0;
                    } else {
                        anchor += 1;
                    }
                }
            } else {
                // 1. Emit all immediate full matches (`blue_players == cap && red_players == cap`).
                while let Some((blue_idx, red_idx)) = find_full_match(&entries, cap) {
                    matched.push(extract_pair(&mut entries, &format, false, blue_idx, red_idx));
                }

                // 2. While the oldest remaining lobby has waited >= fill_timeout, pack a partial match.
                while let Some(oldest) = entries.first() {
                    if now.saturating_duration_since(oldest.enqueued_at) < fill_timeout {
                        break;
                    }
                    let (blue_idx, red_idx) = pack_balanced(&entries, cap);
                    if blue_idx.is_empty() {
                        break;
                    }
                    matched.push(extract_pair(&mut entries, &format, false, blue_idx, red_idx));
                }
            }

            remaining.extend(entries);
        }

        self.queue = remaining;
        matched
    }
}

/// Finds two disjoint subsets of `entries` whose `player_count` sums each equal `cap`.
/// Prioritizes lower-index (older) lobbies.
fn find_full_match(entries: &[QueuedLobby], cap: usize) -> Option<(Vec<usize>, Vec<usize>)> {
    let total: usize = entries.iter().map(|e| e.player_count).sum();
    if total < cap * 2 {
        return None;
    }
    let window = entries.len().min(24);
    let mut used = vec![false; window];
    let mut blue = Vec::new();
    find_pair_recursive(entries, window, cap, 0, 0, &mut used, &mut blue)
}

fn find_pair_recursive(
    entries: &[QueuedLobby],
    window: usize,
    cap: usize,
    start: usize,
    sum: usize,
    used: &mut [bool],
    blue: &mut Vec<usize>,
) -> Option<(Vec<usize>, Vec<usize>)> {
    if sum == cap {
        let mut red = Vec::new();
        if find_subset_sum(entries, window, cap, 0, 0, used, &mut red) {
            return Some((blue.clone(), red));
        }
        return None;
    }
    for idx in start..window {
        if used[idx] {
            continue;
        }
        let next = sum + entries[idx].player_count;
        if next > cap {
            continue;
        }
        used[idx] = true;
        blue.push(idx);
        if let Some(pair) = find_pair_recursive(entries, window, cap, idx + 1, next, used, blue) {
            return Some(pair);
        }
        blue.pop();
        used[idx] = false;
    }
    None
}

fn find_subset_sum(
    entries: &[QueuedLobby],
    window: usize,
    target: usize,
    start: usize,
    sum: usize,
    used: &[bool],
    out: &mut Vec<usize>,
) -> bool {
    if sum == target {
        return true;
    }
    for idx in start..window {
        if used[idx] {
            continue;
        }
        let next = sum + entries[idx].player_count;
        if next > target {
            continue;
        }
        out.push(idx);
        if find_subset_sum(entries, window, target, idx + 1, next, used, out) {
            return true;
        }
        out.pop();
    }
    false
}

/// Packs lobbies onto Blue (`<= cap`) and Red (`<= cap`) without splitting any lobby,
/// placing each lobby onto whichever team currently has fewer players (Blue on tie).
fn pack_balanced(entries: &[QueuedLobby], cap: usize) -> (Vec<usize>, Vec<usize>) {
    let mut blue = Vec::new();
    let mut red = Vec::new();
    let mut blue_players = 0usize;
    let mut red_players = 0usize;

    for (idx, entry) in entries.iter().enumerate() {
        let count = entry.player_count;
        let fits_blue = blue_players + count <= cap;
        let fits_red = red_players + count <= cap;
        match (fits_blue, fits_red) {
            (true, true) => {
                if blue_players <= red_players {
                    blue.push(idx);
                    blue_players += count;
                } else {
                    red.push(idx);
                    red_players += count;
                }
            }
            (true, false) => {
                blue.push(idx);
                blue_players += count;
            }
            (false, true) => {
                red.push(idx);
                red_players += count;
            }
            (false, false) => {}
        }
    }
    (blue, red)
}

fn extract_pair(
    entries: &mut Vec<QueuedLobby>,
    format: &str,
    ranked: bool,
    blue_idx: Vec<usize>,
    red_idx: Vec<usize>,
) -> MatchedPair {
    let mut blue_lobbies = Vec::with_capacity(blue_idx.len());
    let mut red_lobbies = Vec::with_capacity(red_idx.len());
    let mut remove = vec![false; entries.len()];
    for idx in blue_idx {
        blue_lobbies.push(entries[idx].lobby_id.clone());
        remove[idx] = true;
    }
    for idx in red_idx {
        red_lobbies.push(entries[idx].lobby_id.clone());
        remove[idx] = true;
    }
    let mut idx = 0usize;
    entries.retain(|_| {
        let keep = !remove[idx];
        idx += 1;
        keep
    });
    MatchedPair {
        format: format.to_string(),
        ranked,
        blue_lobbies,
        red_lobbies,
    }
}

fn lobby_tolerance(entry: &QueuedLobby, now: Instant) -> i32 {
    let wait_secs = now.saturating_duration_since(entry.enqueued_at).as_secs();
    mmr_tolerance(wait_secs)
}

fn team_avg_mmr(entries: &[QueuedLobby], idxs: &[usize]) -> f64 {
    let mut sum = 0i64;
    let mut count = 0i64;
    for &idx in idxs {
        let e = &entries[idx];
        sum += i64::from(e.avg_mmr) * (e.player_count as i64);
        count += e.player_count as i64;
    }
    if count == 0 {
        f64::from(DEFAULT_AVG_MMR)
    } else {
        sum as f64 / count as f64
    }
}

fn match_within_mmr_tolerance(
    entries: &[QueuedLobby],
    blue: &[usize],
    red: &[usize],
    now: Instant,
) -> Option<(i32, i32)> {
    if blue.is_empty() || red.is_empty() {
        return None;
    }
    let mut min_mmr = i32::MAX;
    let mut max_mmr = i32::MIN;
    let mut max_tol = 0i32;
    for &idx in blue.iter().chain(red.iter()) {
        let e = &entries[idx];
        min_mmr = min_mmr.min(e.avg_mmr);
        max_mmr = max_mmr.max(e.avg_mmr);
        max_tol = max_tol.max(lobby_tolerance(e, now));
    }
    let spread = max_mmr - min_mmr;
    let team_diff = (team_avg_mmr(entries, blue) - team_avg_mmr(entries, red)).abs().round() as i32;
    if spread <= max_tol && team_diff <= max_tol {
        Some((team_diff, spread))
    } else {
        None
    }
}

fn find_ranked_full_match(
    entries: &[QueuedLobby],
    anchor: usize,
    cap: usize,
    now: Instant,
) -> Option<(Vec<usize>, Vec<usize>)> {
    let total: usize = entries.iter().map(|e| e.player_count).sum();
    if total < cap * 2 {
        return None;
    }
    let anchor_mmr = entries[anchor].avg_mmr;
    let anchor_tol = lobby_tolerance(&entries[anchor], now);

    // Fast path for 1v1 (`cap == 1`): pick closest opponent within tolerance.
    if cap == 1 {
        let mut best: Option<(i32, usize)> = None;
        for (idx, e) in entries.iter().enumerate() {
            if idx == anchor {
                continue;
            }
            let diff = (e.avg_mmr - anchor_mmr).abs();
            let tol = anchor_tol.max(lobby_tolerance(e, now));
            if diff <= tol && best.is_none_or(|(b_diff, _)| diff < b_diff) {
                best = Some((diff, idx));
            }
        }
        return best.map(|(_, opp)| (vec![anchor], vec![opp]));
    }

    // Multi-player formats: gather candidates sorted by MMR closeness to `anchor`.
    let mut cands: Vec<usize> = (0..entries.len())
        .filter(|&idx| {
            if idx == anchor {
                return false;
            }
            let tol = anchor_tol.max(lobby_tolerance(&entries[idx], now));
            (entries[idx].avg_mmr - anchor_mmr).abs() <= tol
        })
        .collect();
    cands.sort_by_key(|&idx| (entries[idx].avg_mmr - anchor_mmr).abs());

    let mut ordered = Vec::with_capacity(1 + cands.len().min(23));
    ordered.push(anchor);
    ordered.extend(cands.into_iter().take(23));

    let sub_entries: Vec<QueuedLobby> = ordered.iter().map(|&idx| entries[idx].clone()).collect();
    let window = sub_entries.len();
    let mut used = vec![false; window];
    used[0] = true;
    let mut blue = vec![0usize];
    let mut best: Option<((i32, i32), Vec<usize>, Vec<usize>)> = None;
    find_ranked_pair_recursive(
        &sub_entries,
        window,
        cap,
        1,
        sub_entries[0].player_count,
        &mut used,
        &mut blue,
        now,
        &mut best,
    );
    best.map(|(_, b, r)| {
        (
            b.into_iter().map(|i| ordered[i]).collect(),
            r.into_iter().map(|i| ordered[i]).collect(),
        )
    })
}

#[allow(clippy::too_many_arguments)]
fn find_ranked_pair_recursive(
    entries: &[QueuedLobby],
    window: usize,
    cap: usize,
    start: usize,
    sum: usize,
    used: &mut [bool],
    blue: &mut Vec<usize>,
    now: Instant,
    best: &mut Option<((i32, i32), Vec<usize>, Vec<usize>)>,
) {
    if sum == cap {
        let mut red = Vec::new();
        if find_subset_sum(entries, window, cap, 0, 0, used, &mut red) {
            if let Some(score) = match_within_mmr_tolerance(entries, blue, &red, now) {
                if best.as_ref().is_none_or(|(b_score, _, _)| score < *b_score) {
                    *best = Some((score, blue.clone(), red));
                }
            }
        }
        return;
    }
    for idx in start..window {
        if used[idx] {
            continue;
        }
        let next = sum + entries[idx].player_count;
        if next > cap {
            continue;
        }
        used[idx] = true;
        blue.push(idx);
        find_ranked_pair_recursive(entries, window, cap, idx + 1, next, used, blue, now, best);
        blue.pop();
        used[idx] = false;
    }
}

fn find_ranked_partial_match(
    entries: &[QueuedLobby],
    anchor: usize,
    cap: usize,
    now: Instant,
) -> Option<(Vec<usize>, Vec<usize>)> {
    let anchor_mmr = entries[anchor].avg_mmr;
    let anchor_tol = lobby_tolerance(&entries[anchor], now);

    let mut cands: Vec<usize> = (0..entries.len())
        .filter(|&idx| {
            if idx == anchor {
                return false;
            }
            let tol = anchor_tol.max(lobby_tolerance(&entries[idx], now));
            (entries[idx].avg_mmr - anchor_mmr).abs() <= tol
        })
        .collect();
    cands.sort_by_key(|&idx| (entries[idx].avg_mmr - anchor_mmr).abs());
    if cands.is_empty() {
        return None;
    }

    let mut ordered = Vec::with_capacity(1 + cands.len());
    ordered.push(anchor);
    ordered.extend(cands);
    let sub_entries: Vec<QueuedLobby> = ordered.iter().map(|&idx| entries[idx].clone()).collect();
    let (blue_sub, red_sub) = pack_balanced(&sub_entries, cap);
    if blue_sub.is_empty() || red_sub.is_empty() {
        return None;
    }
    let blue: Vec<usize> = blue_sub.into_iter().map(|i| ordered[i]).collect();
    let red: Vec<usize> = red_sub.into_iter().map(|i| ordered[i]).collect();
    match_within_mmr_tolerance(entries, &blue, &red, now)?;
    Some((blue, red))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_validation_and_caps() {
        assert!(valid_format("pet_teamfight"));
        assert!(valid_format("pet_yuletide"));
        assert!(valid_format("pet_summit"));
        assert!(valid_format("pet_crownrush"));
        assert!(valid_format("pet_crownduel"));
        assert!(!valid_format("bumper"));
        assert_eq!(team_cap("pet_crownduel"), 1);
        assert_eq!(team_cap("pet_crownrush"), 3);
        assert_eq!(team_cap("pet_teamfight"), 4);
        assert_eq!(team_cap("pet_yuletide"), 4);
        assert_eq!(team_cap("pet_summit"), 5);
    }

    #[test]
    fn challenge_registry_generates_valid_codes_and_prevents_self_join() {
        let mut reg = ChallengeRegistry::default();
        let code = reg.create("lobby-a", "pet_teamfight");
        assert_eq!(code.len(), 4);
        assert!(code.chars().all(|c| {
            c.is_ascii_uppercase() || ('2'..='9').contains(&c)
        }));
        assert!(!code.contains('0') && !code.contains('O') && !code.contains('1') && !code.contains('I'));

        // Self-join fails and keeps code active.
        assert!(reg.take_by_code(&code, "lobby-a").is_err());
        assert!(reg.active_for("lobby-a").is_some());

        // Case-insensitive trimmed lookup succeeds and consumes code.
        let lower = format!("  {}  ", code.to_ascii_lowercase());
        let (host, format) = reg.take_by_code(&lower, "lobby-b").unwrap();
        assert_eq!(host, "lobby-a");
        assert_eq!(format, "pet_teamfight");
        assert!(reg.active_for("lobby-a").is_none());
        assert!(reg.take_by_code(&code, "lobby-c").is_err());

        // Creating a new challenge replaces prior one; cancel removes it.
        let c1 = reg.create("lobby-a", "pet_crownrush");
        let c2 = reg.create("lobby-a", "pet_crownduel");
        assert!(reg.take_by_code(&c1, "lobby-b").is_err());
        assert!(reg.cancel("lobby-a"));
        assert!(!reg.cancel("lobby-a"));
        assert!(reg.take_by_code(&c2, "lobby-b").is_err());
    }

    #[test]
    fn matchmaker_packs_parties_without_splitting_and_hits_full_caps() {
        let mut mm = Matchmaker::default();
        let t0 = Instant::now();
        // Clash (cap 4): lobbies of 3, 2, 2, 1 -> [3, 1] vs [2, 2].
        mm.enqueue_at("l-3".into(), "pet_teamfight".into(), false, 3, t0).unwrap();
        mm.enqueue_at("l-2a".into(), "pet_teamfight".into(), false, 2, t0).unwrap();
        mm.enqueue_at("l-2b".into(), "pet_teamfight".into(), false, 2, t0).unwrap();
        assert!(mm.poll_matches_at(Duration::from_secs(15), t0).is_empty());

        mm.enqueue_at("l-1".into(), "pet_teamfight".into(), false, 1, t0).unwrap();
        let matches = mm.poll_matches_at(Duration::from_secs(15), t0);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].blue_lobbies, vec!["l-3", "l-1"]);
        assert_eq!(matches[0].red_lobbies, vec!["l-2a", "l-2b"]);
        assert!(mm.status_for("l-3").is_none());
    }

    #[test]
    fn matchmaker_respects_duel_and_rush_caps() {
        let mut mm = Matchmaker::default();
        let t0 = Instant::now();
        assert!(mm.enqueue_at("too-big".into(), "pet_crownduel".into(), true, 2, t0).is_err());
        mm.enqueue_at("d1".into(), "pet_crownduel".into(), true, 1, t0).unwrap();
        mm.enqueue_at("d2".into(), "pet_crownduel".into(), true, 1, t0).unwrap();
        mm.enqueue_at("r1".into(), "pet_crownrush".into(), false, 3, t0).unwrap();
        mm.enqueue_at("r2".into(), "pet_crownrush".into(), false, 3, t0).unwrap();
        let matches = mm.poll_matches_at(Duration::from_secs(15), t0);
        assert_eq!(matches.len(), 2);
        assert!(matches.iter().any(|m| m.format == "pet_crownduel" && m.blue_lobbies == vec!["d1"] && m.red_lobbies == vec!["d2"]));
        assert!(matches.iter().any(|m| m.format == "pet_crownrush" && m.blue_lobbies == vec!["r1"] && m.red_lobbies == vec!["r2"]));
    }

    #[test]
    fn matchmaker_timeout_backfills_unranked_with_bots_but_ranked_requires_opponent() {
        let mut mm = Matchmaker::default();
        let t0 = Instant::now();
        let timeout = Duration::from_secs(15);
        mm.enqueue_at("solo-unranked".into(), "pet_teamfight".into(), false, 2, t0).unwrap();
        mm.enqueue_at("solo-ranked".into(), "pet_teamfight".into(), true, 2, t0).unwrap();

        // Before timeout: neither pops.
        assert!(mm.poll_matches_at(timeout, t0 + Duration::from_secs(10)).is_empty());

        // After timeout: unranked solo party pops with empty Red (bot backfill),
        // while ranked stays queued until an opponent lobby joins.
        let matches = mm.poll_matches_at(timeout, t0 + Duration::from_secs(15));
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].ranked, false);
        assert_eq!(matches[0].blue_lobbies, vec!["solo-unranked"]);
        assert!(matches[0].red_lobbies.is_empty());
        assert!(mm.status_for("solo-ranked").is_some());

        // Opponent arrives for ranked -> pops immediately after timeout!
        mm.enqueue_at("opp-ranked".into(), "pet_teamfight".into(), true, 1, t0 + Duration::from_secs(16)).unwrap();
        let matches = mm.poll_matches_at(timeout, t0 + Duration::from_secs(16));
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].ranked, true);
        assert_eq!(matches[0].blue_lobbies, vec!["solo-ranked"]);
        assert_eq!(matches[0].red_lobbies, vec!["opp-ranked"]);
    }

    #[test]
    fn ranked_matchmaking_pairs_closest_mmr_and_expands_tolerance_over_time() {
        let mut mm = Matchmaker::default();
        let t0 = Instant::now();
        let timeout = Duration::from_secs(15);

        // 1200 vs 1450 (diff 250 > initial 150) do not match immediately;
        // 1210 joins and pairs immediately with 1200 (diff 10 <= 150).
        mm.enqueue_at_with_mmr("l-1200".into(), "pet_crownduel".into(), true, 1, 1200, t0).unwrap();
        mm.enqueue_at_with_mmr("l-1450".into(), "pet_crownduel".into(), true, 1, 1450, t0).unwrap();
        assert!(mm.poll_matches_at(timeout, t0).is_empty());

        mm.enqueue_at_with_mmr("l-1210".into(), "pet_crownduel".into(), true, 1, 1210, t0).unwrap();
        let matches = mm.poll_matches_at(timeout, t0);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].blue_lobbies, vec!["l-1200"]);
        assert_eq!(matches[0].red_lobbies, vec!["l-1210"]);
        assert!(mm.status_for("l-1450").is_some());

        // Add l-1700 (diff 250 from l-1450): does not match at t0, matches once wait >= 20s (tol = 250).
        mm.enqueue_at_with_mmr("l-1700".into(), "pet_crownduel".into(), true, 1, 1700, t0).unwrap();
        assert!(mm.poll_matches_at(timeout, t0 + Duration::from_secs(19)).is_empty());
        let expanded = mm.poll_matches_at(timeout, t0 + Duration::from_secs(20));
        assert_eq!(expanded.len(), 1);
        assert_eq!(expanded[0].blue_lobbies, vec!["l-1450"]);
        assert_eq!(expanded[0].red_lobbies, vec!["l-1700"]);

        // Wide gap (> 600 cap) never matches even after very long wait.
        mm.enqueue_at_with_mmr("bronze".into(), "pet_teamfight".into(), true, 2, 800, t0).unwrap();
        mm.enqueue_at_with_mmr("crown".into(), "pet_teamfight".into(), true, 2, 2100, t0).unwrap();
        assert!(mm.poll_matches_at(timeout, t0 + Duration::from_secs(300)).is_empty());
    }
}
