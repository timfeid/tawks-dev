//! NHL hockey streams integration for the shared TV picker & Watch Party.
//!
//! 1:1 port of web `apps/tawks/src/lib/hockey/{onhockey.ts, tv-games.ts}` and
//! `apps/tawks/src/lib/components/hockey/{nhl-streams.svelte, nhl-game-card.svelte}`.
//!
//! Hockey streams come from two sources that get merged and deduped with Soundhouse `tv_sports`:
//! 1. `tv_guide.nhl_games` from Soundhouse (live OnHockey feeds)
//! 2. `GET <web_base_url>/api/nhl/streams?date=YYYY-MM-DD` (America/New_York date, NHL24ALL feeds)

use super::{
    close_tv_picker, mutate_state, notify_ui_subscribers, soundhouse::send_sh, TvGameEntry,
};
use crate::stack;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NhlFeedEntry {
    pub id: i64,
    pub flavor_id: String,
    pub label: String,
    pub live: bool,
    pub premium: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NhlStreamGameEntry {
    pub id: i64,
    pub nhl_id: String,
    pub title: String,
    pub date: String,
    pub feeds: Vec<NhlFeedEntry>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MergedNhlGame {
    pub game: NhlStreamGameEntry,
    pub tv_game: Option<TvGameEntry>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NhlBroadcastOption {
    pub key: String,
    pub label: String,
    pub is_tv: bool,
    pub channel_key: String,
    pub prime: bool,
    pub feed: Option<NhlFeedEntry>,
    pub disabled: bool,
}

/// Fold common accented Latin characters to ASCII lowercase for language matching.
fn fold_latin_lower(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'Ç' | 'ç' => 'c',
            'È' | 'É' | 'Ê' | 'Ë' | 'è' | 'é' | 'ê' | 'ë' => 'e',
            'Ì' | 'Í' | 'Î' | 'Ï' | 'ì' | 'í' | 'î' | 'ï' => 'i',
            'Ñ' | 'ñ' => 'n',
            'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'Ù' | 'Ú' | 'Û' | 'Ü' | 'ù' | 'ú' | 'û' | 'ü' => 'u',
            'Ý' | 'Ÿ' | 'ý' | 'ÿ' => 'y',
            other => other.to_ascii_lowercase(),
        };
        out.push(mapped);
    }
    out
}

/// Exact port of `isEnglishNhlFeed(label)` from `origin/main` `apps/tawks/src/lib/hockey/streams.ts`.
pub fn is_english_nhl_feed(label: &str) -> bool {
    let plain = fold_latin_lower(label);
    if plain.contains("match!") {
        return false;
    }
    let words: Vec<&str> = plain
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    for (i, w) in words.iter().enumerate() {
        let next = words.get(i + 1).copied().unwrap_or("");
        // Multi-word broadcasters
        if (*w == "espn" && next == "deportes")
            || (*w == "match" && next == "tv")
            || (*w == "nova" && next == "sport")
            || (*w == "rds" && next == "info")
            || (*w == "tva" && (next == "sport" || next == "sports"))
        {
            return false;
        }
        // RDS / RDS2 / TVA / TVAS / TVAS2
        if let Some(rest) = w.strip_prefix("rds") {
            if rest.bytes().all(|b| b.is_ascii_digit()) {
                return false;
            }
        }
        if let Some(rest) = w.strip_prefix("tvas") {
            if rest.bytes().all(|b| b.is_ascii_digit()) {
                return false;
            }
        }
        if let Some(rest) = w.strip_prefix("tva") {
            if rest.bytes().all(|b| b.is_ascii_digit())
                || rest
                    .strip_prefix("sports")
                    .or_else(|| rest.strip_prefix("sport"))
                    .map(|r| r.bytes().all(|b| b.is_ascii_digit()))
                    .unwrap_or(false)
            {
                return false;
            }
        }
        if matches!(
            *w,
            "matchtv"
                | "okko"
                | "kinopoisk"
                | "movistar"
                | "french"
                | "francais"
                | "quebec"
                | "russian"
                | "spanish"
                | "espanol"
                | "german"
                | "deutsch"
                | "czech"
                | "slovak"
                | "finnish"
                | "swedish"
                | "norwegian"
                | "danish"
                | "polish"
                | "latvian"
                | "ukrainian"
                | "italian"
                | "portuguese"
                | "fr"
                | "ru"
                | "es"
        ) {
            return false;
        }
    }
    true
}

/// Exact port of `nhlFeedSide(label)` from `origin/main` `apps/tawks/src/lib/hockey/streams.ts`.
pub fn nhl_feed_side(label: &str) -> Option<&'static str> {
    for part in label.split('·') {
        let lower = part.trim().to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("home") {
            if rest.is_empty() || !rest.as_bytes()[0].is_ascii_alphanumeric() {
                return Some("home");
            }
        }
        if let Some(rest) = lower.strip_prefix("away") {
            if rest.is_empty() || !rest.as_bytes()[0].is_ascii_alphanumeric() {
                return Some("away");
            }
        }
    }
    None
}

/// Picks the best English NHL24ALL feeds from both sides (home and away),
/// keeping a free general/national feed available when home/away require premium.
pub fn select_nhl24all_feeds(feeds: &[NhlFeedEntry], premium: bool) -> Vec<NhlFeedEntry> {
    let english: Vec<&NhlFeedEntry> = feeds
        .iter()
        .filter(|f| is_english_nhl_feed(&f.label))
        .collect();
    if english.is_empty() {
        return Vec::new();
    }
    let has_live = english.iter().any(|f| f.live);
    let pool: Vec<&NhlFeedEntry> = if has_live {
        english.into_iter().filter(|f| f.live).collect()
    } else {
        english
    };
    let score = |f: &NhlFeedEntry| -> u8 {
        (if f.live { 0 } else { 4 })
            + (if !f.premium || premium { 0 } else { 2 })
            + (if f.premium { 1 } else { 0 })
    };
    let best = |side_want: Option<&str>| -> Option<NhlFeedEntry> {
        let mut winner: Option<&NhlFeedEntry> = None;
        for &cand in &pool {
            if nhl_feed_side(&cand.label) != side_want {
                continue;
            }
            if winner.map(|w| score(cand) < score(w)).unwrap_or(true) {
                winner = Some(cand);
            }
        }
        winner.cloned()
    };
    let mut chosen = Vec::new();
    if let Some(h) = best(Some("home")) {
        chosen.push(h);
    }
    if let Some(a) = best(Some("away")) {
        chosen.push(a);
    }
    if let Some(other) = best(None) {
        if chosen.len() < 2 || (!other.premium && chosen.iter().all(|f| f.premium)) {
            chosen.push(other);
        }
    }
    let side_rank = |f: &NhlFeedEntry| -> u8 {
        match nhl_feed_side(&f.label) {
            Some("home") => 0,
            Some("away") => 1,
            _ => 2,
        }
    };
    chosen.sort_by_key(|f| ((f.premium && !premium) as u8, side_rank(f)));
    chosen
}

/// Flip to `true` (or set `TV_ONHOCKEY_ENABLED=1` on tv_agent) to re-enable OnHockey feeds later.
pub const ONHOCKEY_ENABLED: bool = true;

impl MergedNhlGame {
    pub fn onhockey_feeds(&self) -> Vec<NhlFeedEntry> {
        if !ONHOCKEY_ENABLED {
            return Vec::new();
        }
        self.game
            .feeds
            .iter()
            .filter(|f| f.flavor_id.starts_with("onhockey.") && is_english_nhl_feed(&f.label))
            .cloned()
            .collect()
    }

    pub fn nhl24all_feeds(&self, premium: bool) -> Vec<NhlFeedEntry> {
        let non_oh: Vec<NhlFeedEntry> = self
            .game
            .feeds
            .iter()
            .filter(|f| !f.flavor_id.starts_with("onhockey."))
            .cloned()
            .collect();
        select_nhl24all_feeds(&non_oh, premium)
    }

    pub fn preferred_feed(&self, premium: bool) -> Option<NhlFeedEntry> {
        if let Some(oh) = self.onhockey_feeds().into_iter().next() {
            return Some(oh);
        }
        let nhl24all = self.nhl24all_feeds(premium);
        nhl24all
            .iter()
            .find(|f| !f.premium || premium)
            .or_else(|| nhl24all.first())
            .cloned()
    }

    pub fn is_live(&self) -> bool {
        self.tv_game.as_ref().map(|g| g.live).unwrap_or(false)
            || self.game.feeds.iter().any(|f| f.live)
    }

    pub fn tv_label(&self) -> String {
        let Some(tv) = &self.tv_game else {
            return String::new();
        };
        if tv.channel_key.starts_with("yttv-event:") {
            "YouTube TV · ESPN+".into()
        } else if !tv.channel_key.is_empty() {
            format!("YouTube TV · {}", tv.channel_key)
        } else if tv.prime {
            "Prime Video".into()
        } else {
            "YouTube TV".into()
        }
    }

    pub fn subtitle(&self, premium: bool) -> String {
        let status = if self.is_live() { "Live" } else { "Replay" };
        let source = if self.tv_game.is_some() {
            self.tv_label()
        } else if let Some(pref) = self.preferred_feed(premium) {
            let side_tag = match nhl_feed_side(&pref.label) {
                Some("home") => " · Home",
                Some("away") => " · Away",
                _ => "",
            };
            if pref.flavor_id.starts_with("onhockey.") {
                format!("OnHockey{side_tag}")
            } else {
                format!("NHL24ALL · 360p{side_tag}")
            }
        } else {
            "Unavailable".into()
        };
        format!("NHL · {status} · {source}")
    }

    pub fn can_watch(&self, premium: bool) -> bool {
        if self.tv_game.is_some() {
            return true;
        }
        match self.preferred_feed(premium) {
            Some(pref) => !pref.premium || premium,
            None => false,
        }
    }

    pub fn matches_query(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        let feeds_label: String = self
            .game
            .feeds
            .iter()
            .map(|f| f.label.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let tv_title = self
            .tv_game
            .as_ref()
            .map(|g| g.title.as_str())
            .unwrap_or("");
        let tv_short = self
            .tv_game
            .as_ref()
            .map(|g| g.short.as_str())
            .unwrap_or("");
        let tv_ch = self
            .tv_game
            .as_ref()
            .map(|g| g.channel_key.as_str())
            .unwrap_or("");
        let haystack = format!(
            "nhl hockey {} {} {} {} {}",
            self.game.title, feeds_label, tv_title, tv_short, tv_ch
        )
        .to_lowercase();
        q.split_whitespace().all(|word| haystack.contains(word))
    }

    pub fn away_team(&self) -> String {
        self.game
            .title
            .split(" at ")
            .next()
            .unwrap_or("")
            .trim()
            .to_string()
    }

    pub fn home_team(&self) -> String {
        self.game
            .title
            .split(" at ")
            .nth(1)
            .unwrap_or("")
            .trim()
            .to_string()
    }

    /// Best English broadcast option for a specific side (`"home"` or `"away"`),
    /// preferring OnHockey first, then playable NHL24ALL, then locked premium as fallback.
    pub fn option_for_side(&self, side: &str, premium: bool) -> Option<NhlBroadcastOption> {
        if let Some(oh) = self
            .onhockey_feeds()
            .into_iter()
            .find(|f| nhl_feed_side(&f.label) == Some(side))
        {
            return Some(NhlBroadcastOption {
                key: format!("oh:{}:{}", oh.id, oh.flavor_id),
                label: oh.label.clone(),
                is_tv: false,
                channel_key: String::new(),
                prime: false,
                feed: Some(oh),
                disabled: false,
            });
        }
        let nhl24all = self.nhl24all_feeds(premium);
        let picked = nhl24all
            .iter()
            .find(|f| nhl_feed_side(&f.label) == Some(side) && (!f.premium || premium))
            .or_else(|| nhl24all.iter().find(|f| nhl_feed_side(&f.label) == Some(side)))
            .cloned()?;
        let disabled = picked.premium && !premium;
        Some(NhlBroadcastOption {
            key: format!("fb:{}:{}", picked.id, picked.flavor_id),
            label: format!("NHL24ALL · 360p · {}", picked.label),
            is_tv: false,
            channel_key: String::new(),
            prime: false,
            feed: Some(picked),
            disabled,
        })
    }

    pub fn away_option(&self, premium: bool) -> Option<NhlBroadcastOption> {
        self.option_for_side("away", premium)
    }

    pub fn home_option(&self, premium: bool) -> Option<NhlBroadcastOption> {
        self.option_for_side("home", premium)
    }

    pub fn broadcast_options(&self, premium: bool) -> Vec<NhlBroadcastOption> {
        let mut opts = Vec::new();
        if let Some(tv) = &self.tv_game {
            opts.push(NhlBroadcastOption {
                key: format!("tv:{}", tv.id),
                label: self.tv_label(),
                is_tv: true,
                channel_key: tv.channel_key.clone(),
                prime: tv.prime,
                feed: None,
                disabled: false,
            });
        }
        for feed in self.onhockey_feeds() {
            opts.push(NhlBroadcastOption {
                key: format!("oh:{}:{}", feed.id, feed.flavor_id),
                label: feed.label.clone(),
                is_tv: false,
                channel_key: String::new(),
                prime: false,
                feed: Some(feed),
                disabled: false,
            });
        }
        for feed in self.nhl24all_feeds(premium) {
            let disabled = feed.premium && !premium;
            opts.push(NhlBroadcastOption {
                key: format!("fb:{}:{}", feed.id, feed.flavor_id),
                label: format!("NHL24ALL · 360p · {}", feed.label),
                is_tv: false,
                channel_key: String::new(),
                prime: false,
                feed: Some(feed),
                disabled,
            });
        }
        opts
    }
}

/// Validates an `onhockey.*` flavor locator before forwarding the channel key to Soundhouse
/// (Soundhouse / the media agent resolves the stream URL server-side).
pub fn is_valid_onhockey_flavor(flavor_id: &str) -> bool {
    if let Some(rest) = flavor_id.strip_prefix("onhockey.") {
        if let Some(digits) = rest.strip_prefix("ch") {
            return (1..=5).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
        }
        if let Some(digits) = rest.strip_prefix("wiki.") {
            return (1..=4).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
        }
        if let Some(folded) = rest.strip_prefix("kine.") {
            let mut unfolded_len = 0usize;
            let mut chars = folded.chars();
            let mut valid = !folded.is_empty();
            while let Some(c) = chars.next() {
                if c == '-' {
                    match chars.next() {
                        Some(next) if next.is_ascii_lowercase() => {
                            unfolded_len += 1;
                        }
                        _ => {
                            valid = false;
                            break;
                        }
                    }
                } else if c.is_ascii_lowercase() || c.is_ascii_digit() {
                    unfolded_len += 1;
                } else {
                    valid = false;
                    break;
                }
            }
            return valid && (10..=40).contains(&unfolded_len);
        }
    }
    false
}

/// Exact port of `mergeOnhockey(games, live)` in `apps/tawks/src/lib/hockey/onhockey.ts`.
pub fn merge_onhockey(
    games: &[NhlStreamGameEntry],
    live: &[NhlStreamGameEntry],
) -> Vec<NhlStreamGameEntry> {
    let mut out = Vec::with_capacity(games.len() + live.len());
    for game in games {
        if let Some(matched) = live
            .iter()
            .find(|c| c.title == game.title && c.date == game.date)
        {
            let mut feeds = Vec::with_capacity(matched.feeds.len() + game.feeds.len());
            feeds.extend(matched.feeds.iter().cloned());
            feeds.extend(game.feeds.iter().cloned());
            let mut merged = game.clone();
            merged.feeds = feeds;
            out.push(merged);
        } else {
            out.push(game.clone());
        }
    }
    for game in live {
        if !games
            .iter()
            .any(|c| c.title == game.title && c.date == game.date)
        {
            out.push(game.clone());
        }
    }
    out
}

fn team_alias(code: &str) -> &str {
    match code {
        "LA" => "LAK",
        "NJ" => "NJD",
        "SJ" => "SJS",
        "TB" => "TBL",
        other => other,
    }
}

pub fn matchup_key(value: &str) -> String {
    let upper = value.trim().to_uppercase();
    let tokens: Vec<&str> = upper.split_whitespace().collect();
    if let Some(sep_idx) = tokens.iter().position(|t| *t == "AT" || *t == "@") {
        let left = tokens[..sep_idx].join(" ");
        let right = tokens[sep_idx + 1..].join(" ");
        if !left.is_empty() && !right.is_empty() && !right.contains(" AT ") && !right.contains(" @ ")
        {
            return format!("{}:{}", team_alias(&left), team_alias(&right));
        }
    }
    String::new()
}

/// Exact port of `mergeTvNhlGames(streamGames, tvGames)` in `apps/tawks/src/lib/hockey/tv-games.ts`.
pub fn merge_tv_nhl_games(
    stream_games: &[NhlStreamGameEntry],
    tv_games: &[TvGameEntry],
) -> Vec<MergedNhlGame> {
    let nhl: Vec<&TvGameEntry> = tv_games
        .iter()
        .filter(|g| g.league == "NHL" && !g.channel_key.is_empty() && !matchup_key(&g.short).is_empty())
        .collect();
    let mut used = HashSet::new();
    let mut merged = Vec::with_capacity(stream_games.len() + nhl.len());
    for game in stream_games {
        let gm_key = matchup_key(&game.title);
        let tv_game = if gm_key.is_empty() {
            None
        } else {
            nhl.iter()
                .find(|c| matchup_key(&c.short) == gm_key)
                .copied()
                .cloned()
        };
        if let Some(ref tg) = tv_game {
            used.insert(tg.id.clone());
        }
        merged.push(MergedNhlGame {
            game: game.clone(),
            tv_game,
        });
    }
    for (idx, tv_game) in nhl.iter().enumerate() {
        if used.contains(&tv_game.id) {
            continue;
        }
        let title = tv_game.short.replace(" @ ", " at ");
        merged.push(MergedNhlGame {
            game: NhlStreamGameEntry {
                id: -((idx as i64) + 1),
                nhl_id: String::new(),
                title,
                date: String::new(),
                feeds: Vec::new(),
            },
            tv_game: Some((*tv_game).clone()),
        });
    }
    merged
}

/// Convenience helper combining `tv_nhl_api_games`, `tv_nhl_live_games`, and `tv_games`.
pub fn merged_nhl_games_for_state(
    api_games: &[NhlStreamGameEntry],
    live_games: &[NhlStreamGameEntry],
    tv_games: &[TvGameEntry],
) -> Vec<MergedNhlGame> {
    let combined = if ONHOCKEY_ENABLED {
        merge_onhockey(api_games, live_games)
    } else {
        api_games.to_vec()
    };
    merge_tv_nhl_games(&combined, tv_games)
}

/// Parse an array of `NhlStreamGame` JSON objects (accepting both camelCase and snake_case keys).
pub fn parse_nhl_stream_games(val: &Value) -> Vec<NhlStreamGameEntry> {
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for g in arr {
        let Some(id) = g.get("id").and_then(|x| x.as_i64()) else {
            continue;
        };
        let title = g
            .get("title")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if title.is_empty() {
            continue;
        }
        let nhl_id = g
            .get("nhlId")
            .or_else(|| g.get("nhl_id"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let date = g
            .get("date")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let mut feeds = Vec::new();
        if let Some(farr) = g.get("feeds").and_then(|x| x.as_array()) {
            for f in farr {
                let Some(fid) = f.get("id").and_then(|x| x.as_i64()) else {
                    continue;
                };
                let flavor_id = f
                    .get("flavorId")
                    .or_else(|| f.get("flavor_id"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                if flavor_id.is_empty() {
                    continue;
                }
                let label = f
                    .get("label")
                    .and_then(|x| x.as_str())
                    .unwrap_or(&flavor_id)
                    .to_string();
                let live = f.get("live").and_then(|x| x.as_bool()).unwrap_or(false);
                let premium = f.get("premium").and_then(|x| x.as_bool()).unwrap_or(false);
                feeds.push(NhlFeedEntry {
                    id: fid,
                    flavor_id,
                    label,
                    live,
                    premium,
                });
            }
        }
        out.push(NhlStreamGameEntry {
            id,
            nhl_id,
            title,
            date,
            feeds,
        });
    }
    out
}

/// Howard Hinnant civil-from-days algorithm (days since 1970-01-01 -> (year, month 1..=12, day 1..=31)).
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    (year, m as u32, d as u32)
}

fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = (y as i64) - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + (doe as i64) - 719_468
}

/// Day of week from days since 1970-01-01 (0 = Sunday .. 6 = Saturday; 1970-01-01 was Thursday = 4).
fn weekday_from_days(days: i64) -> i64 {
    (days + 4).rem_euclid(7)
}

/// Returns `YYYY-MM-DD` in `America/New_York` (US Eastern Time, accounting for EDT/EST DST).
pub fn eastern_ymd_from_unix_secs(unix_secs: i64) -> String {
    let utc_days = unix_secs.div_euclid(86_400);
    let (year, _, _) = civil_from_days(utc_days);
    // 2nd Sunday of March at 02:00 EST (07:00 UTC)
    let mar1 = days_from_civil(year, 3, 1);
    let first_sun_mar = mar1 + (7 - weekday_from_days(mar1)) % 7;
    let dst_start_utc = (first_sun_mar + 7) * 86_400 + 7 * 3600;
    // 1st Sunday of November at 02:00 EDT (06:00 UTC)
    let nov1 = days_from_civil(year, 11, 1);
    let first_sun_nov = nov1 + (7 - weekday_from_days(nov1)) % 7;
    let dst_end_utc = first_sun_nov * 86_400 + 6 * 3600;

    let offset_secs = if unix_secs >= dst_start_utc && unix_secs < dst_end_utc {
        -4 * 3600
    } else {
        -5 * 3600
    };
    let local_days = (unix_secs + offset_secs).div_euclid(86_400);
    let (ly, lm, ld) = civil_from_days(local_days);
    format!("{ly:04}-{lm:02}-{ld:02}")
}

pub fn eastern_today_ymd() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    eastern_ymd_from_unix_secs(secs)
}

static NHL_FETCH_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
static NHL_LAST_FETCH_SECS: AtomicU64 = AtomicU64::new(0);

/// Fetch today's NHL streams from `<web_base_url>/api/nhl/streams?date=YYYY-MM-DD` (America/New_York).
pub fn fetch_nhl_streams_bg(force: bool) {
    if cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return;
    }
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let prev = NHL_LAST_FETCH_SECS.load(Ordering::Relaxed);
    if !force && now_secs.saturating_sub(prev) < 15 {
        return;
    }
    if NHL_FETCH_IN_FLIGHT
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    mutate_state(|s| {
        s.tv_nhl_loading = true;
        s.tv_nhl_error.clear();
    });
    notify_ui_subscribers();

    forma_core::spawn_bg(move || {
        let date = eastern_today_ymd();
        let base = stack::web_base_url();
        let url = format!("{}/api/nhl/streams?date={date}", base.trim_end_matches('/'));
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(10))
            .build();
        let result = agent
            .get(&url)
            .set("Accept", "application/json")
            .call();
        match result {
            Ok(resp) => match resp.into_json::<Value>() {
                Ok(body) => {
                    let games = body
                        .get("games")
                        .map(parse_nhl_stream_games)
                        .unwrap_or_default();
                    let premium = body
                        .get("premium")
                        .and_then(|x| x.as_bool())
                        .unwrap_or(false);
                    NHL_LAST_FETCH_SECS.store(now_secs, Ordering::Relaxed);
                    mutate_state(|s| {
                        s.tv_nhl_api_games = games;
                        s.tv_nhl_premium = premium;
                        s.tv_nhl_loading = false;
                        s.tv_nhl_error.clear();
                    });
                }
                Err(e) => {
                    mutate_state(|s| {
                        s.tv_nhl_loading = false;
                        s.tv_nhl_error = format!("Invalid NHL streams response: {e}");
                    });
                }
            },
            Err(e) => {
                mutate_state(|s| {
                    s.tv_nhl_loading = false;
                    s.tv_nhl_error = format!("Streams are temporarily unavailable ({e})");
                });
            }
        }
        NHL_FETCH_IN_FLIGHT.store(false, Ordering::SeqCst);
        notify_ui_subscribers();
    });
}

/// Build the exact Soundhouse `tv_start` message for an NHL stream (`tv.svelte.ts:262-268`).
pub fn build_tv_start_nhl_payload(feed_id: i64, flavor_id: &str, url: &str) -> Value {
    json!({
        "type": "tv_start",
        "source": {
            "kind": "live",
            "channel": format!("nhl:{feed_id}:{flavor_id}"),
            "stream": {
                "id": feed_id,
                "flavor_id": flavor_id,
                "url": url,
            }
        }
    })
}

/// If the shared TV is currently tuned to an NHL feed (`nhl:<id>:<flavor>`), find the
/// opposite side's playable broadcast (`Home` <-> `Away`) so TvBar can offer a 1-click switch.
pub fn active_nhl_opposite_side(
    s: &super::LobbyStateSnapshot,
) -> Option<(String, String, NhlBroadcastOption)> {
    if !s.tv_on || !s.tv_channel_key.starts_with("nhl:") {
        return None;
    }
    let mut parts = s.tv_channel_key.splitn(3, ':');
    let _nhl = parts.next()?;
    let active_id: i64 = parts.next()?.parse().ok()?;
    let active_flavor = parts.next()?;
    let games = merged_nhl_games_for_state(&s.tv_nhl_api_games, &s.tv_nhl_live_games, &s.tv_games);
    for entry in games {
        let Some(cur_feed) = entry
            .game
            .feeds
            .iter()
            .find(|f| f.id == active_id && f.flavor_id == active_flavor)
        else {
            continue;
        };
        let cur_side = nhl_feed_side(&cur_feed.label)?;
        let opp_side = if cur_side == "home" { "away" } else { "home" };
        let opt = entry.option_for_side(opp_side, s.tv_nhl_premium)?;
        if opt.disabled {
            return None;
        }
        let team = if opp_side == "away" {
            entry.away_team()
        } else {
            entry.home_team()
        };
        let btn_label = if team.is_empty() {
            if opp_side == "away" { "Away feed".into() } else { "Home feed".into() }
        } else if opp_side == "away" {
            format!("{team} Away")
        } else {
            format!("{team} Home")
        };
        return Some((btn_label, entry.game.title, opt));
    }
    None
}

/// Convenience helper: tune the preferred broadcast for a merged NHL game (matching `nhl-game-card.svelte`).
pub fn tv_start_merged_nhl_default(entry: &MergedNhlGame, premium: bool) {
    if let Some(tv) = &entry.tv_game {
        if !tv.channel_key.is_empty() {
            super::tv_start_live_channel(&tv.channel_key);
        } else if tv.prime {
            super::tv_start_app("prime");
        }
        close_tv_picker();
        crate::tawks_runtime::toast_info(&format!("Tuning TV to {}", entry.game.title));
    } else if let Some(pref) = entry.preferred_feed(premium) {
        if pref.premium && !premium {
            crate::tawks_runtime::toast_info("This NHL feed requires a premium code.");
            return;
        }
        tv_start_nhl_feed(pref, entry.game.title.clone());
    }
}

/// Convenience helper: tune a specific broadcast option from an NHL game's broadcast chooser.
pub fn tv_start_nhl_option(opt: &NhlBroadcastOption, game_title: &str) {
    if opt.disabled {
        crate::tawks_runtime::toast_info("This NHL feed requires a premium code.");
        return;
    }
    if opt.is_tv {
        if !opt.channel_key.is_empty() {
            super::tv_start_live_channel(&opt.channel_key);
        } else if opt.prime {
            super::tv_start_app("prime");
        }
        close_tv_picker();
        crate::tawks_runtime::toast_info(&format!("Tuning TV to {game_title}"));
    } else if let Some(feed) = &opt.feed {
        tv_start_nhl_feed(feed.clone(), game_title.to_string());
    }
}

/// Watch a specific NHL feed on the shared lobby/Watch Party TV.
/// - OnHockey feeds (`onhockey.*`): compute embed URL locally and send `tv_start` immediately.
/// - NHL24ALL feeds: resolve playback URL via `POST <web_base_url>/api/nhl/streams` on a bg thread
///   (retrying up to 5 times while `wait == true`), then send `tv_start`.
pub fn tv_start_nhl_feed(feed: NhlFeedEntry, game_title: String) {
    if feed.flavor_id.starts_with("onhockey.") {
        if is_valid_onhockey_flavor(&feed.flavor_id) {
            let payload = json!({
                "type": "tv_start",
                "source": {
                    "kind": "live",
                    "channel": format!("nhl:{}:{}", feed.id, feed.flavor_id),
                }
            });
            send_sh(payload);
            close_tv_picker();
            crate::tawks_runtime::toast_info(&format!("Tuning TV to {game_title}"));
        } else {
            let err = "Unsupported live feed".to_string();
            mutate_state(|s| s.tv_nhl_error = err.clone());
            notify_ui_subscribers();
            crate::tawks_runtime::toast_info(&err);
        }
        return;
    }

    if cfg!(test) {
        return;
    }

    mutate_state(|s| {
        s.tv_nhl_resolving = true;
        s.tv_nhl_error.clear();
    });
    notify_ui_subscribers();
    crate::tawks_runtime::toast_info(&format!("Loading NHL feed for {game_title}…"));

    forma_core::spawn_bg(move || {
        let base = stack::web_base_url();
        let origin = base.trim_end_matches('/').to_string();
        let endpoint = format!("{origin}/api/nhl/streams");
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(15))
            .build();
        let mut last_err = String::from("This feed is still warming up. Try again shortly.");
        let mut resolved_url: Option<String> = None;

        for attempt in 0..5 {
            let res = agent
                .post(&endpoint)
                .set("Origin", &origin)
                .set("Content-Type", "application/json")
                .send_json(json!({
                    "id": feed.id,
                    "flavorId": feed.flavor_id,
                }));
            match res {
                Ok(resp) => match resp.into_json::<Value>() {
                    Ok(info) => {
                        let wait = info.get("wait").and_then(|x| x.as_bool()).unwrap_or(false);
                        if !wait {
                            if let Some(url) = info.get("url").and_then(|x| x.as_str()) {
                                if !url.is_empty() {
                                    resolved_url = Some(url.to_string());
                                    break;
                                }
                            }
                            last_err = "Invalid stream URL returned.".into();
                            break;
                        }
                        if attempt < 4 {
                            std::thread::sleep(Duration::from_secs(2));
                        }
                    }
                    Err(e) => {
                        last_err = format!("Unable to parse NHL stream info: {e}");
                        break;
                    }
                },
                Err(ureq::Error::Status(_, resp)) => {
                    if let Ok(body) = resp.into_json::<Value>() {
                        if let Some(msg) = body.get("error").and_then(|x| x.as_str()) {
                            last_err = msg.to_string();
                            break;
                        }
                    }
                    last_err = "Unable to load this NHL feed.".into();
                    break;
                }
                Err(e) => {
                    last_err = format!("Unable to load this NHL feed ({e})");
                    break;
                }
            }
        }

        if let Some(url) = resolved_url {
            send_sh(build_tv_start_nhl_payload(feed.id, &feed.flavor_id, &url));
            mutate_state(|s| {
                s.tv_nhl_resolving = false;
                s.tv_nhl_error.clear();
                s.tv_picker_open = false;
            });
            notify_ui_subscribers();
            crate::tawks_runtime::toast_info(&format!("Tuning TV to {game_title}"));
        } else {
            mutate_state(|s| {
                s.tv_nhl_resolving = false;
                s.tv_nhl_error = last_err.clone();
            });
            notify_ui_subscribers();
            crate::tawks_runtime::toast_info(&last_err);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onhockey_flavor_validator_accepts_valid_locators() {
        assert!(is_valid_onhockey_flavor("onhockey.ch42"));
        assert!(is_valid_onhockey_flavor("onhockey.wiki.5"));
        assert!(is_valid_onhockey_flavor("onhockey.kine.a-bc12-de34-fg5"));
        assert!(!is_valid_onhockey_flavor("onhockey.ch123456"));
        assert!(!is_valid_onhockey_flavor("onhockey.wiki."));
        assert!(!is_valid_onhockey_flavor("onhockey.wiki.12345"));
        assert!(!is_valid_onhockey_flavor("onhockey.wiki.5a"));
        assert!(!is_valid_onhockey_flavor("onhockey.kine.short"));
        assert!(!is_valid_onhockey_flavor("free.live.sportsnet"));
    }

    #[test]
    fn merge_onhockey_and_tv_games_dedupes_aliases_and_keeps_all_nhl_games() {
        let api_json = json!([
            {
                "id": 8127,
                "nhlId": "2026020483",
                "title": "CBJ at TBL",
                "date": "2026-12-07",
                "feeds": [
                    { "id": 121627, "flavorId": "free.live.sportsnet", "label": "SPORTSNET · Free", "live": true, "premium": false }
                ]
            },
            {
                "id": 8128,
                "nhlId": "2026020484",
                "title": "NJD at NYR",
                "date": "2026-12-07",
                "feeds": [
                    { "id": 121628, "flavorId": "free.live.sportsnet", "label": "SPORTSNET · Free", "live": true, "premium": false }
                ]
            }
        ]);
        let live_json = json!([
            {
                "id": 9001,
                "nhl_id": "",
                "title": "NJD at NYR",
                "date": "2026-12-07",
                "feeds": [
                    { "id": 9001, "flavor_id": "onhockey.ch12", "label": "OnHockey · MSG", "live": true, "premium": false }
                ]
            }
        ]);
        let api_games = parse_nhl_stream_games(&api_json);
        let live_games = parse_nhl_stream_games(&live_json);
        let tv_games = vec![TvGameEntry {
            id: "nhl-cbj-tb".into(),
            league: "NHL".into(),
            title: "Columbus Blue Jackets at Tampa Bay Lightning".into(),
            short: "CBJ @ TB".into(),
            detail: "13:00 - 1st".into(),
            live: true,
            channel_key: "yttv-event:123".into(),
            prime: false,
        }];

        // Verify merge_onhockey still combines OnHockey feeds directly when re-enabled
        let combined_with_oh = merge_onhockey(&api_games, &live_games);
        assert_eq!(combined_with_oh[1].feeds[0].flavor_id, "onhockey.ch12");

        let merged = merged_nhl_games_for_state(&api_games, &live_games, &tv_games);
        assert_eq!(merged.len(), 2);

        // CBJ @ TB merged with CBJ at TBL via TB -> TBL alias
        assert_eq!(merged[0].game.title, "CBJ at TBL");
        assert!(merged[0].tv_game.is_some());
        assert_eq!(merged[0].subtitle(false), "NHL · Live · YouTube TV · ESPN+");
        assert_eq!(merged[0].broadcast_options(false).len(), 2);

        // NJD at NYR prefers OnHockey feed over NHL24ALL fallback
        assert_eq!(merged[1].game.title, "NJD at NYR");
        assert!(merged[1].tv_game.is_none());
        assert_eq!(merged[1].subtitle(false), "NHL · Live · OnHockey");
        assert_eq!(
            merged[1].preferred_feed(false).unwrap().flavor_id,
            "onhockey.ch12"
        );
        assert_eq!(merged[1].broadcast_options(false).len(), 2);
        assert!(merged[1].matches_query("nyr"));
        assert!(merged[1].matches_query("nhl"));
        assert!(!merged[1].matches_query("oilers"));
    }

    #[test]
    fn eastern_ymd_respects_est_and_edt() {
        // 2026-12-08 02:30 UTC -> 2026-12-07 21:30 EST
        let dec_utc = days_from_civil(2026, 12, 8) * 86_400 + 2 * 3600 + 30 * 60;
        assert_eq!(eastern_ymd_from_unix_secs(dec_utc), "2026-12-07");

        // 2026-07-05 03:30 UTC -> 2026-07-04 23:30 EDT (UTC-4)
        let jul_utc = days_from_civil(2026, 7, 5) * 86_400 + 3 * 3600 + 30 * 60;
        assert_eq!(eastern_ymd_from_unix_secs(jul_utc), "2026-07-04");

        // 2026-07-05 04:30 UTC -> 2026-07-05 00:30 EDT
        let jul_next_utc = days_from_civil(2026, 7, 5) * 86_400 + 4 * 3600 + 30 * 60;
        assert_eq!(eastern_ymd_from_unix_secs(jul_next_utc), "2026-07-05");
    }

    #[test]
    fn filters_non_english_and_selects_home_away_feeds() {
        for label in [
            "SPORTSNET · SN · Live · Free",
            "ESPN · Home · Live · Premium",
            "ESPN · Away · Live · Premium",
            "OnHockey · Home · CBJHN · Live",
            "OnHockey · Away · FDSNDET · Live",
        ] {
            assert!(is_english_nhl_feed(label), "expected English: {label}");
        }
        for label in [
            "SPORTSNET · SN (French) · Live · Free",
            "SPORTSNET · SN (Français) · Replay · Free",
            "OnHockey · Home · RDS · Live",
            "OnHockey · Home · TVA Sports · Live",
            "ESPN Deportes · Live · Premium",
            "OnHockey · Russian · Live",
        ] {
            assert!(!is_english_nhl_feed(label), "expected non-English: {label}");
        }

        let feeds = vec![
            NhlFeedEntry { id: 1, flavor_id: "free.live.sportsnet".into(), label: "SPORTSNET · SN (French) · Live · Free".into(), live: true, premium: false },
            NhlFeedEntry { id: 2, flavor_id: "premium.live.espn".into(), label: "ESPN · Away · Live · Premium".into(), live: true, premium: true },
            NhlFeedEntry { id: 3, flavor_id: "premium.live.espn".into(), label: "ESPN · Home · Live · Premium".into(), live: true, premium: true },
            NhlFeedEntry { id: 4, flavor_id: "premium.live.sportsnet".into(), label: "SPORTSNET · SN · Live · Premium".into(), live: true, premium: true },
            NhlFeedEntry { id: 4, flavor_id: "free.live.sportsnet".into(), label: "SPORTSNET · SN · Live · Free".into(), live: true, premium: false },
            NhlFeedEntry { id: 5, flavor_id: "free.vod.sportsnet".into(), label: "SPORTSNET · SN · Replay · Free".into(), live: false, premium: false },
        ];

        // Without premium: free English SN first (playable), then Home and Away.
        let free_pick: Vec<String> = select_nhl24all_feeds(&feeds, false)
            .into_iter()
            .map(|f| format!("{}:{}", f.id, f.flavor_id))
            .collect();
        assert_eq!(
            free_pick,
            vec!["4:free.live.sportsnet", "3:premium.live.espn", "2:premium.live.espn"]
        );

        // With premium: Home and Away first, plus free SN.
        let prem_pick: Vec<String> = select_nhl24all_feeds(&feeds, true)
            .into_iter()
            .map(|f| format!("{}:{}", f.id, f.flavor_id))
            .collect();
        assert_eq!(
            prem_pick,
            vec!["3:premium.live.espn", "2:premium.live.espn", "4:free.live.sportsnet"]
        );

        // When both Home & Away are free, skip redundant general feed.
        let free_both = vec![
            NhlFeedEntry { id: 10, flavor_id: "free.live.home".into(), label: "ESPN · Home · Live · Free".into(), live: true, premium: false },
            NhlFeedEntry { id: 11, flavor_id: "free.live.away".into(), label: "ESPN · Away · Live · Free".into(), live: true, premium: false },
            NhlFeedEntry { id: 12, flavor_id: "free.live.sn".into(), label: "SPORTSNET · SN · Live · Free".into(), live: true, premium: false },
        ];
        let both_ids: Vec<i64> = select_nhl24all_feeds(&free_both, false)
            .into_iter()
            .map(|f| f.id)
            .collect();
        assert_eq!(both_ids, vec![10, 11]);
    }

    #[test]
    fn side_options_and_active_opposite_side_switch_work() {
        let game = NhlStreamGameEntry {
            id: 8127,
            nhl_id: "2026020483".into(),
            title: "CBJ at TBL".into(),
            date: "2026-12-07".into(),
            feeds: vec![
                NhlFeedEntry {
                    id: 9001,
                    flavor_id: "onhockey.ch10".into(),
                    label: "OnHockey · Home · The Spot · Live".into(),
                    live: true,
                    premium: false,
                },
                NhlFeedEntry {
                    id: 9002,
                    flavor_id: "onhockey.ch11".into(),
                    label: "OnHockey · Away · FDSNOH · Live".into(),
                    live: true,
                    premium: false,
                },
            ],
        };
        let entry = MergedNhlGame {
            game: game.clone(),
            tv_game: None,
        };
        assert_eq!(entry.away_team(), "CBJ");
        assert_eq!(entry.home_team(), "TBL");
        assert_eq!(
            entry.away_option(false).unwrap().feed.unwrap().flavor_id,
            "onhockey.ch11"
        );
        assert_eq!(
            entry.home_option(false).unwrap().feed.unwrap().flavor_id,
            "onhockey.ch10"
        );

        let mut snap = super::super::LobbyStateSnapshot::default();
        snap.tv_on = true;
        snap.tv_channel_key = "nhl:9001:onhockey.ch10".into();
        snap.tv_nhl_live_games = vec![game];
        let (lbl, title, opp) = active_nhl_opposite_side(&snap).expect("expected opposite Away feed");
        assert_eq!(lbl, "CBJ Away");
        assert_eq!(title, "CBJ at TBL");
        assert_eq!(opp.feed.unwrap().flavor_id, "onhockey.ch11");
    }

    #[test]
    fn tv_start_nhl_payload_matches_soundhouse_protocol() {
        let payload = build_tv_start_nhl_payload(
            121627,
            "free.live.sportsnet",
            "https://cdn.example.com/live.m3u8",
        );
        assert_eq!(payload["type"], "tv_start");
        assert_eq!(payload["source"]["kind"], "live");
        assert_eq!(payload["source"]["channel"], "nhl:121627:free.live.sportsnet");
        assert_eq!(payload["source"]["stream"]["id"], 121627);
        assert_eq!(payload["source"]["stream"]["flavor_id"], "free.live.sportsnet");
        assert_eq!(
            payload["source"]["stream"]["url"],
            "https://cdn.example.com/live.m3u8"
        );
    }
}
