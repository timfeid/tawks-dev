//! Live backend data loaders & rich formatting helpers for Tawks shell pages,
//! `BotTicker`, rich chat reactions/markdown/pins, notifications, profile cards, and local notes.

use crate::stack;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq)]
pub struct TickerEntry {
    pub away: String,
    pub home: String,
    pub away_logo: String,
    pub home_logo: String,
    pub away_color: String,
    pub home_color: String,
    pub away_score: String,
    pub home_score: String,
    pub status: String,
    pub is_live: bool,
    pub has_scores: bool,
    pub href: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReactionPill {
    pub emoji: String,
    pub count: usize,
    pub reacted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScheduleItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub time_label: String,
    pub badge: String,
    pub is_live: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RequestItem {
    pub id: String,
    pub title: String,
    pub body: String,
    pub status: String,
    pub votes: i64,
    pub author: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub struct BotItem {
    pub id: String,
    pub name: String,
    pub description: String,
    pub status: String,
    pub handle: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NotificationItem {
    pub id: String,
    pub title: String,
    pub body: String,
    pub time: String,
    pub unread: bool,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct CardLayerSpec {
    pub id: String,
    pub intensity: f32,
    pub color: String,
    pub blend: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct CardLookSpec {
    pub accent: String,
    pub base: String,
    pub backdrop: Vec<CardLayerSpec>,
    pub frame: Vec<CardLayerSpec>,
    pub name_layers: Vec<CardLayerSpec>,
    pub stand: String,
    pub pose: String,
    pub trophy: String,
    pub rarity_frame: String,
    pub name_colour: String,
    pub stand_colour: String,
    pub effect_colour: String,
    pub effect: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct CharacterLookSpec {
    pub color_id: String,
    pub model_id: String,
    pub head: String,
    pub hat: String,
    pub bag: String,
    pub shirt: String,
    pub pants: String,
    pub shoes: String,
    pub gloves: String,
    pub jersey_body: String,
    pub jersey_trim: String,
    pub hat_tint: String,
    pub shirt_tint: String,
    pub extra_tint: String,
    pub extras: Vec<String>,
    pub loaded: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ProfileCardInfo {
    pub bio: String,
    pub status_text: String,
    pub badges_label: String,
    pub banner_url: String,
    pub accent: String,
    pub tagline: String,
    pub featured_name: String,
    pub featured_rarity: String,
    pub featured_icon: String,
    pub look: CardLookSpec,
    pub character: CharacterLookSpec,
}

pub fn parse_card_look_json(val: &Value) -> CardLookSpec {
    let parse_color_val = |v: Option<&Value>| -> String {
        let Some(v) = v else {
            return String::new();
        };
        if let Some(s) = v.as_str() {
            return s.to_string();
        }
        // Gradient object `{ angle, stops: [{ color, at }, ...] }` -> pick primary stop colour
        if let Some(stops) = v.get("stops").and_then(|s| s.as_array()) {
            for st in stops {
                if let Some(c) = st
                    .get("color")
                    .or_else(|| st.get("colour"))
                    .and_then(|c| c.as_str())
                    .filter(|s| !s.is_empty())
                {
                    return c.to_string();
                }
                if let Some(c) = st.as_str().filter(|s| !s.is_empty()) {
                    return c.to_string();
                }
            }
        }
        String::new()
    };
    let parse_layers = |key: &str| -> Vec<CardLayerSpec> {
        val.get(key)
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let id = item.get("id")?.as_str()?.to_string();
                        let intensity = item
                            .get("intensity")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(50.0) as f32;
                        let color = parse_color_val(item.get("color").or_else(|| item.get("colour")));
                        let blend = item
                            .get("blend")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        Some(CardLayerSpec {
                            id,
                            intensity,
                            color,
                            blend,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let get_str = |key: &str| -> String {
        val.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    CardLookSpec {
        accent: parse_color_val(val.get("accent")),
        base: parse_color_val(val.get("base")),
        backdrop: parse_layers("backdrop"),
        frame: parse_layers("frame"),
        name_layers: parse_layers("name"),
        stand: get_str("stand"),
        pose: get_str("pose"),
        trophy: get_str("trophy"),
        rarity_frame: get_str("rarity_frame"),
        name_colour: parse_color_val(val.get("name_colour")),
        stand_colour: parse_color_val(val.get("stand_colour")),
        effect_colour: parse_color_val(val.get("effect_colour")),
        effect: get_str("effect"),
    }
}

pub fn parse_character_costume(val: &Value) -> CharacterLookSpec {
    let root = val.get("costume").filter(|v| v.is_object()).unwrap_or(val);
    let get_s = |k: &str| {
        root.get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let extras = root
        .get("extras")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let tints = root.get("tints");
    let get_tint = |k: &str| {
        tints
            .and_then(|t| t.get(k))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let jersey = root.get("jersey");
    let jersey_body = jersey
        .and_then(|j| j.get("body"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let jersey_trim = jersey
        .and_then(|j| j.get("trim").or_else(|| j.get("sleeves")))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    CharacterLookSpec {
        color_id: get_s("color"),
        model_id: get_s("model_id"),
        head: get_s("head"),
        hat: get_s("hat"),
        bag: get_s("bag"),
        shirt: get_s("shirt"),
        pants: get_s("pants"),
        shoes: get_s("shoes"),
        gloves: get_s("gloves"),
        jersey_body,
        jersey_trim,
        hat_tint: get_tint("hat"),
        shirt_tint: get_tint("shirt"),
        extra_tint: get_tint("extra"),
        extras,
        loaded: true,
    }
}

pub fn clear_profile_card_cache() {
    if let Ok(mut g) = PROFILE_CARD_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        g.clear();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NoteEntry {
    pub id: String,
    pub title: String,
    pub body: String,
    pub updated: String,
}

static PROFILE_CARD_CACHE: OnceLock<Mutex<HashMap<String, ProfileCardInfo>>> = OnceLock::new();

#[allow(dead_code)]
pub fn resolve_avatar_url(raw: Option<&str>, username: &str) -> String {
    resolve_avatar_url_for_user(raw, "", username)
}

/// Exact `libs/ui/src/lib/avatar/user-avatar.svelte` avatar URL resolver:
///   - `default/...` -> `https://cdn.tawks.app/avatars/default/...`
///   - custom filename with `user_id` -> `https://cdn.tawks.app/avatars/{user_id}/{filename}`
///   - empty / missing -> deterministic real Tawks CDN default avatar (`default-1..5.png`)
pub fn resolve_avatar_url_for_user(raw: Option<&str>, user_id: &str, username: &str) -> String {
    if let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) {
        if s.starts_with("http://") || s.starts_with("https://") {
            return s.to_string();
        }
        if s.starts_with('/') {
            let base = stack::api_base_url().unwrap_or_default();
            let base = base.trim_end_matches('/');
            return format!("{base}{s}");
        }
        if s.starts_with("default/") {
            return format!("https://cdn.tawks.app/avatars/{s}");
        }
        if !user_id.trim().is_empty() {
            return format!("https://cdn.tawks.app/avatars/{}/{s}", user_id.trim());
        }
        if s.ends_with(".png") || s.ends_with(".jpg") || s.ends_with(".webp") {
            return format!("https://cdn.tawks.app/avatars/{s}");
        }
    }
    // Offline/unit-test fallback keeps procedural avatar; live sessions use real Tawks CDN defaults!
    if cfg!(test) || !stack::is_live_api() {
        return format!("avatar://{username}");
    }
    let mut h: usize = 0;
    for b in username.bytes() {
        h = h.wrapping_mul(31).wrapping_add(b as usize);
    }
    let idx = (h % 5) + 1;
    format!("https://cdn.tawks.app/avatars/default/default-{idx}.png")
}

fn team_color_hex(abbrev: &str) -> &'static str {
    match abbrev.trim().to_ascii_uppercase().as_str() {
        "VGK" => "#b4975a",
        "EDM" => "#ff4c00",
        "NYR" => "#0038a8",
        "BOS" => "#ffb81c",
        "CGY" => "#d2001c",
        "OTT" => "#da1a32",
        "TOR" => "#003e7e",
        "MTL" => "#af1e2d",
        "NJD" => "#ce1126",
        "NYI" => "#00539b",
        "PHI" => "#f74902",
        "PIT" => "#fcb514",
        "WSH" => "#c8102e",
        "CAR" => "#cc0000",
        "FLA" => "#c8102e",
        "TBL" => "#002868",
        "DET" => "#ce1126",
        "BUF" => "#003087",
        "CBJ" => "#002654",
        "CHI" => "#cf0a2c",
        "COL" => "#6f263d",
        "DAL" => "#006847",
        "MIN" => "#154734",
        "NSH" => "#ffb81c",
        "STL" => "#002f87",
        "WPG" => "#041e42",
        "UTA" => "#69b3e7",
        "ANA" => "#f47a38",
        "LAK" => "#a2aaad",
        "SJS" => "#006d75",
        "SEA" => "#99d9d9",
        "VAN" => "#00843d",
        "GB" => "#203731",
        "KC" => "#e31837",
        "SF" => "#aa0000",
        _ => "#a1a1aa",
    }
}

fn nhl_logo_url(abbrev: &str) -> String {
    let clean: String = abbrev
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .collect::<String>()
        .to_ascii_uppercase();
    if clean.len() == 3 {
        format!("https://assets.nhle.com/logos/nhl/svg/{clean}_dark.svg")
    } else {
        String::new()
    }
}

/// Load live `BotTicker` items from `rspc/ticker_list` with team logos and NO fake `0 - 0` scores on upcoming games.
pub fn load_bot_ticker_items() -> Vec<TickerEntry> {
    load_bot_ticker_items_for_niche(None)
}

pub fn load_bot_ticker_items_for_niche(niche_id: Option<&str>) -> Vec<TickerEntry> {
    let raw_val = stack::fetch_ticker_list_for_niche(niche_id).and_then(|v| {
        if v.as_array().is_some_and(|a| !a.is_empty()) {
            Some(v)
        } else {
            None
        }
    }).or_else(|| {
        if niche_id.is_some() {
            stack::fetch_ticker_list_for_niche(None)
        } else {
            None
        }
    });
    if let Some(val) = raw_val {
        if let Some(arr) = val.as_array() {
            let rows: Vec<&Value> = arr.iter().collect();

            let mut out = Vec::new();
            for r in rows.into_iter().take(24) {
                let title = r
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .replace("**", "");
                if title.trim().is_empty() {
                    continue;
                }
                let is_live = r.get("live").and_then(|v| v.as_bool()).unwrap_or(false);
                let label = r
                    .get("label")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let detail = r
                    .get("detail")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let status = match (label, detail) {
                    (Some(l), Some(d)) => format!("{l} · {d}").to_uppercase(),
                    (Some(l), None) => l.to_uppercase(),
                    (None, Some(d)) => d.to_uppercase(),
                    (None, None) => {
                        if is_live {
                            "LIVE".into()
                        } else {
                            String::new()
                        }
                    }
                };
                let href = r
                    .get("url")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("")
                    .to_string();

                let parts: Vec<&str> = if title.contains(" - ") {
                    title.split(" - ").map(|s| s.trim()).collect()
                } else if title.contains(" @ ") {
                    title.split(" @ ").map(|s| s.trim()).collect()
                } else {
                    title.split('-').map(|s| s.trim()).collect()
                };
                if parts.len() != 2 {
                    // Preserve single-line news / lobby / bot status ticker items too!
                    out.push(TickerEntry {
                        away: title.trim().to_uppercase(),
                        away_score: String::new(),
                        away_logo: String::new(),
                        away_color: String::new(),
                        status,
                        home: String::new(),
                        home_score: String::new(),
                        home_logo: String::new(),
                        home_color: String::new(),
                        is_live,
                        has_scores: false,
                        href,
                    });
                    continue;
                }
                let left: Vec<&str> = parts[0].split_whitespace().collect();
                let right: Vec<&str> = parts[1].split_whitespace().collect();

                let (away, away_score_opt) = if left.len() >= 2 && left[0].parse::<i64>().is_ok() {
                    (left[1].to_uppercase(), Some(left[0].to_string()))
                } else {
                    (left.first().copied().unwrap_or("").to_uppercase(), None)
                };
                let (home, home_score_opt) =
                    if right.len() >= 2 && right[1].parse::<i64>().is_ok() {
                        (right[0].to_uppercase(), Some(right[1].to_string()))
                    } else {
                        (right.first().copied().unwrap_or("").to_uppercase(), None)
                    };

                let has_scores = away_score_opt.is_some() && home_score_opt.is_some();
                let status = if status.is_empty() {
                    if is_live { "LIVE".into() } else { "SCHEDULED".into() }
                } else {
                    status
                };
                let href = if href.is_empty() {
                    "/niche/hockey/tonight".to_string()
                } else {
                    href
                };

                let bg_raw = r.get("background").and_then(|v| v.as_str()).unwrap_or("");
                let mut bg_parts = bg_raw.split(',').map(str::trim).filter(|s| s.starts_with('#'));
                let away_hex = bg_parts.next().unwrap_or_else(|| team_color_hex(&away));
                let home_hex = bg_parts.next().unwrap_or_else(|| team_color_hex(&home));

                let img_raw = r.get("image").and_then(|v| v.as_str()).unwrap_or("");
                let mut img_parts = img_raw.split(',').map(str::trim).filter(|s| !s.is_empty());
                let away_logo = img_parts
                    .next()
                    .map(String::from)
                    .unwrap_or_else(|| nhl_logo_url(&away));
                let home_logo = img_parts
                    .next()
                    .map(String::from)
                    .unwrap_or_else(|| nhl_logo_url(&home));

                out.push(TickerEntry {
                    away_logo,
                    home_logo,
                    away_color: format!("swatch://{away_hex}"),
                    home_color: format!("swatch://{home_hex}"),
                    away,
                    home,
                    away_score: away_score_opt.unwrap_or_default(),
                    home_score: home_score_opt.unwrap_or_default(),
                    status,
                    is_live,
                    has_scores,
                    href,
                });
            }
            if !out.is_empty() {
                return out;
            }
        }
    }

    // When connected to live production API with no active ticker items, keep the bar empty
    // (no dailies and no fake hardcoded scores).
    if stack::is_live_api() {
        return Vec::new();
    }

    vec![
        TickerEntry {
            away: "NYR".into(),
            home: "BOS".into(),
            away_logo: nhl_logo_url("NYR"),
            home_logo: nhl_logo_url("BOS"),
            away_color: format!("swatch://{}", team_color_hex("NYR")),
            home_color: format!("swatch://{}", team_color_hex("BOS")),
            away_score: "2".into(),
            home_score: "1".into(),
            status: "2ND 08:14".into(),
            is_live: true,
            has_scores: true,
            href: "/niche/hockey/tonight".into(),
        },
        TickerEntry {
            away: "VGK".into(),
            home: "EDM".into(),
            away_logo: nhl_logo_url("VGK"),
            home_logo: nhl_logo_url("EDM"),
            away_color: format!("swatch://{}", team_color_hex("VGK")),
            home_color: format!("swatch://{}", team_color_hex("EDM")),
            away_score: String::new(),
            home_score: String::new(),
            status: "8:00 PM ET · TNT".into(),
            is_live: false,
            has_scores: false,
            href: "/niche/hockey/tonight".into(),
        },
    ]
}

/// Extract clean inline text, optional fenced code block, and first URL from a chat message body.
pub fn parse_rich_chat_body(raw: &str) -> (String, String, String) {
    let main_text: String;
    let mut code_block = String::new();
    if let Some(start) = raw.find("```") {
        let before = raw[..start].trim();
        let after_open = &raw[start + 3..];
        let body_start = after_open.find('\n').map(|i| i + 1).unwrap_or(0);
        if let Some(end) = after_open[body_start..].find("```") {
            code_block = after_open[body_start..body_start + end].trim().to_string();
            let trailing = after_open[body_start + end + 3..].trim();
            main_text = match (before.is_empty(), trailing.is_empty()) {
                (false, false) => format!("{before}\n{trailing}"),
                (false, true) => before.to_string(),
                (true, false) => trailing.to_string(),
                (true, true) => String::new(),
            };
        } else {
            main_text = raw.to_string();
        }
    } else {
        main_text = raw.to_string();
    }

    // Lightly clean markdown markers for readable display while preserving emphasis & inline code
    let cleaned = main_text.replace("**", "");
    let link_url = raw
        .split_whitespace()
        .map(|w| w.trim_start_matches(['(', '[', '<', '"', '\'']))
        .find(|w| w.starts_with("https://") || w.starts_with("http://"))
        .map(|s| s.trim_end_matches([',', '.', ')', ']', '>', '"', '\'']).to_string())
        .unwrap_or_default();

    (cleaned, code_block, link_url)
}

#[allow(dead_code)]
pub fn load_schedule_items() -> Vec<ScheduleItem> {
    let mut out = Vec::new();
    if let Some(val) = stack::fetch_schedule_tonight() {
        let arr_opt = val
            .as_array()
            .or_else(|| val.get("events").and_then(|v| v.as_array()))
            .or_else(|| val.get("items").and_then(|v| v.as_array()))
            .or_else(|| val.get("games").and_then(|v| v.as_array()));
        if let Some(arr) = arr_opt {
            for (i, item) in arr.iter().enumerate() {
                let title = item
                    .get("title")
                    .or_else(|| item.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Scheduled Event")
                    .to_string();
                let subtitle = item
                    .get("description")
                    .or_else(|| item.get("detail"))
                    .or_else(|| item.get("niche_id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let time_label = item
                    .get("label")
                    .or_else(|| item.get("starts_at"))
                    .or_else(|| item.get("time"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Tonight")
                    .to_string();
                let is_live = item.get("live").and_then(|v| v.as_bool()).unwrap_or(false);
                out.push(ScheduleItem {
                    id: item
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| format!("sched-{i}")),
                    title,
                    subtitle,
                    time_label,
                    badge: if is_live { "LIVE".into() } else { "TONIGHT".into() },
                    is_live,
                });
            }
        }
    }
    if out.is_empty() {
        // Derive tonight's live games from the live ticker feed!
        for (i, t) in load_bot_ticker_items().into_iter().enumerate() {
            out.push(ScheduleItem {
                id: format!("game-{i}"),
                title: if t.home.is_empty() {
                    t.away
                } else {
                    format!("{} @ {}", t.away, t.home)
                },
                subtitle: "NHL · Hockey Hub".into(),
                time_label: t.status,
                badge: if t.is_live { "LIVE".into() } else { "NHL".into() },
                is_live: t.is_live,
            });
        }
    }
    out
}

pub fn load_request_items() -> Vec<RequestItem> {
    let mut out = Vec::new();
    if let Some(val) = stack::fetch_requests_list() {
        let arr_opt = val
            .get("rows")
            .and_then(|v| v.as_array())
            .or_else(|| val.as_array())
            .or_else(|| val.get("items").and_then(|v| v.as_array()))
            .or_else(|| val.get("requests").and_then(|v| v.as_array()));
        if let Some(arr) = arr_opt {
            for (i, item) in arr.iter().enumerate() {
                let title = item
                    .get("headline")
                    .or_else(|| item.get("title"))
                    .or_else(|| item.get("summary"))
                    .or_else(|| item.get("asked"))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("Feature request")
                    .to_string();
                let body = item
                    .get("story")
                    .or_else(|| item.get("asked"))
                    .or_else(|| item.get("doing"))
                    .or_else(|| item.get("why"))
                    .or_else(|| item.get("changed"))
                    .or_else(|| item.get("description"))
                    .or_else(|| item.get("body"))
                    .or_else(|| item.get("message"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let status = item
                    .get("status")
                    .or_else(|| item.get("group"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("open")
                    .replace('_', " ")
                    .to_uppercase();
                let votes = item
                    .get("number")
                    .or_else(|| item.get("votes"))
                    .or_else(|| item.get("upvotes"))
                    .or_else(|| item.get("score"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or((i + 1) as i64);
                let author = item
                    .pointer("/reporter/display_name")
                    .or_else(|| item.pointer("/reporter/username"))
                    .or_else(|| item.get("author_name"))
                    .and_then(|v| v.as_str())
                    .or_else(|| {
                        item.get("author")
                            .and_then(|a| a.get("display_name").or_else(|| a.get("username")).or(Some(a)))
                            .and_then(|v| v.as_str())
                    })
                    .unwrap_or("community")
                    .to_string();
                out.push(RequestItem {
                    id: item
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| format!("req-{i}")),
                    title,
                    body,
                    status,
                    votes,
                    author,
                });
            }
        }
    }
    if out.is_empty() && !stack::is_live_api() {
        out.push(RequestItem {
            id: "req-1".into(),
            title: "Native GPU Desktop Client (Forma)".into(),
            body: "Full 120fps native Linux/macOS/Windows desktop shell with WebSocket push, workflows, voice lobbies, and arcade games.".into(),
            status: "SHIPPED".into(),
            votes: 42,
            author: "dazed".into(),
        });
        out.push(RequestItem {
            id: "req-2".into(),
            title: "Live NHL Ticker with Team Logos".into(),
            body: "Show crisp team badges and clean start times for upcoming matchups instead of 0-0 placeholders.".into(),
            status: "LIVE".into(),
            votes: 19,
            author: "bobx".into(),
        });
    }
    out
}

#[allow(dead_code)]
pub fn load_my_bots() -> Vec<BotItem> {
    let mut out = Vec::new();
    if let Some(val) = stack::fetch_my_bots() {
        let arr_opt = val
            .as_array()
            .or_else(|| val.get("bots").and_then(|v| v.as_array()));
        if let Some(arr) = arr_opt {
            for (i, item) in arr.iter().enumerate() {
                let name = item
                    .get("name")
                    .or_else(|| item.get("display_name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Bot")
                    .to_string();
                let handle = item
                    .get("username")
                    .or_else(|| item.get("slug"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("bot")
                    .to_string();
                let description = item
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Workflow bot connected to Tawks")
                    .to_string();
                let status = item
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("ACTIVE")
                    .to_uppercase();
                out.push(BotItem {
                    id: item
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| format!("bot-{i}")),
                    name,
                    description,
                    status,
                    handle: format!("@{handle}"),
                });
            }
        }
    }
    if out.is_empty() && !stack::is_live_api() {
        out.push(BotItem {
            id: "bot-hockey".into(),
            name: "NHL Scoreboard & Pick'em".into(),
            description: "Drives Tonight scoreboard, Standings, Fantasy Line Change, and Pick'em workflows.".into(),
            status: "CONNECTED".into(),
            handle: "@hockey-bot".into(),
        });
        out.push(BotItem {
            id: "bot-games".into(),
            name: "Daily Arcade & Puzzles".into(),
            description: "Powers Linkup, Earworm, Dots, Wordwheel, Snakebite, and Railyard.".into(),
            status: "CONNECTED".into(),
            handle: "@games-bot".into(),
        });
    }
    out
}

pub fn load_notifications() -> Vec<NotificationItem> {
    let mut out = Vec::new();
    if let Some(val) = stack::fetch_notifications() {
        let arr_opt = val
            .as_array()
            .or_else(|| val.get("notifications").and_then(|v| v.as_array()))
            .or_else(|| val.get("items").and_then(|v| v.as_array()));
        if let Some(arr) = arr_opt {
            for (i, item) in arr.iter().take(20).enumerate() {
                let title = item
                    .get("title")
                    .or_else(|| item.get("kind"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Notification")
                    .to_string();
                let body = item
                    .get("body")
                    .or_else(|| item.get("message"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let unread = item
                    .get("read_at")
                    .map(|v| v.is_null())
                    .unwrap_or_else(|| !item.get("read").and_then(|v| v.as_bool()).unwrap_or(false));
                let url = item
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let time = item
                    .get("created_at")
                    .and_then(|v| v.as_str())
                    .unwrap_or("recent")
                    .chars()
                    .take(16)
                    .collect();
                out.push(NotificationItem {
                    id: item
                        .get("id")
                        .and_then(|v| v.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| format!("notif-{i}")),
                    title,
                    body,
                    time,
                    unread,
                    url,
                });
            }
        }
    }
    out
}

pub fn load_profile_card_info(user_id: &str) -> ProfileCardInfo {
    if user_id.is_empty() {
        return ProfileCardInfo::default();
    }
    let cache = PROFILE_CARD_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(hit) = g.get(user_id) {
            return hit.clone();
        }
    }
    let mut info = ProfileCardInfo::default();
    if let Some(val) = stack::fetch_profile_get(user_id) {
        info.bio = val
            .get("bio")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        info.status_text = val
            .get("custom_status")
            .and_then(|cs| {
                cs.get("text")
                    .and_then(|v| v.as_str())
                    .or_else(|| cs.as_str())
            })
            .or_else(|| val.get("status_text").and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_string();
        info.banner_url = val
            .get("banner_url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
    }
    if let Some(look_val) = stack::fetch_profile_card(user_id) {
        let mut parsed = parse_card_look_json(&look_val);
        if !parsed.accent.is_empty() {
            info.accent = parsed.accent.clone();
        }
        if let Some(tag) = look_val.get("tagline").and_then(|v| v.as_str()) {
            info.tagline = tag.trim().to_string();
        }
        if let Some(eff_val) = stack::fetch_effects_of(user_id) {
            if let Some(card_eff) = eff_val
                .get(user_id)
                .and_then(|u| u.get("card"))
                .and_then(|v| v.as_str())
                .or_else(|| eff_val.get("card").and_then(|v| v.as_str()))
            {
                parsed.effect = card_eff.to_string();
            }
        }
        info.look = parsed;
    }
    if let Some(costume_val) = stack::fetch_party_costume_of(user_id) {
        info.character = parse_character_costume(&costume_val);
    }
    if let Some(showcase) = stack::fetch_milestone_showcase(user_id) {
        if let Some(arr) = showcase.as_array() {
            let active_pins: Vec<&Value> = arr
                .iter()
                .filter(|item| item.get("active").and_then(|v| v.as_bool()).unwrap_or(true))
                .collect();
            if let Some(first) = active_pins
                .iter()
                .min_by_key(|item| item.get("position").and_then(|v| v.as_i64()).unwrap_or(99))
            {
                if let Some(ms) = first.get("milestone") {
                    info.featured_name = ms
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    info.featured_icon = ms
                        .get("icon")
                        .and_then(|v| v.as_str())
                        .unwrap_or("award")
                        .to_string();
                    let rotating = ms
                        .pointer("/event_filter/rotating")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let tier = ms.get("tier").and_then(|v| v.as_str()).unwrap_or("bronze");
                    info.featured_rarity = if rotating {
                        "SINGULARITY".into()
                    } else {
                        match tier {
                            "platinum" | "diamond" => "CLASSIFIED".into(),
                            "gold" => "RESTRICTED".into(),
                            "silver" => "PRIVATE".into(),
                            _ => "PUBLIC".into(),
                        }
                    };
                }
            }
            if !active_pins.is_empty() {
                info.badges_label = format!("{} trophies", active_pins.len());
            }
        }
    }
    if info.bio.is_empty() && !info.tagline.is_empty() {
        info.bio = info.tagline.clone();
    }
    if let Ok(mut g) = cache.lock() {
        g.insert(user_id.to_string(), info.clone());
    }
    info
}

/// Classify a user's profile card accent hex color into a Tawks accent preset key for `.forma` variants.
pub fn profile_accent_key(user_id: &str) -> &'static str {
    let hex = load_profile_card_info(user_id).accent;
    let s = hex.trim().trim_start_matches('#');
    if s.len() < 6 {
        return "";
    }
    let Ok(r) = u8::from_str_radix(&s[0..2], 16) else { return "" };
    let Ok(g) = u8::from_str_radix(&s[2..4], 16) else { return "" };
    let Ok(b) = u8::from_str_radix(&s[4..6], 16) else { return "" };
    if r > 150 && b > 150 && g < 130 {
        "purple"
    } else if r > 190 && g > 150 && b < 90 {
        "gold"
    } else if r > 190 && g < 110 && b < 130 {
        "rose"
    } else if r > 190 && g >= 95 && g <= 165 && b < 90 {
        "orange"
    } else if b > 170 && g > 130 && r < 120 {
        "cyan"
    } else if g > 160 && r < 130 && b < 160 {
        "emerald"
    } else if b > 160 && r > 90 && g < 150 {
        "indigo"
    } else {
        "cyan"
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserCosmeticLoadout {
    pub slots: HashMap<String, String>,
    pub name_effect_id: String,
    pub name_color_key: String,
    pub bubble_look_id: String,
    pub title_label: String,
    pub lobby_ring_id: String,
    pub lobby_ring_color_key: String,
    pub sound_kit_id: String,
}

static COSMETICS_CATALOG_CACHE: OnceLock<Mutex<Option<HashMap<String, Value>>>> = OnceLock::new();
static COSMETICS_LOADOUT_CACHE: OnceLock<Mutex<HashMap<String, UserCosmeticLoadout>>> =
    OnceLock::new();
static COSMETICS_FETCHING: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();

pub fn clear_cosmetics_loadout_cache() {
    if let Ok(mut g) = COSMETICS_LOADOUT_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        g.clear();
    }
    if let Ok(mut g) = COSMETICS_FETCHING
        .get_or_init(|| Mutex::new(std::collections::HashSet::new()))
        .lock()
    {
        g.clear();
    }
}

fn ensure_cosmetics_catalog_map() -> HashMap<String, Value> {
    let cell = COSMETICS_CATALOG_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(g) = cell.lock() {
        if let Some(map) = g.as_ref() {
            return map.clone();
        }
    }
    let mut map = HashMap::new();
    if let Some(raw) = stack::fetch_cosmetics_catalog() {
        if let Some(items) = raw
            .get("items")
            .and_then(|v| v.as_array())
            .or_else(|| raw.as_array())
        {
            for it in items {
                if let Some(id) = it.get("id").and_then(|v| v.as_str()) {
                    map.insert(id.to_string(), it.clone());
                }
            }
        }
    }
    if !map.is_empty() {
        if let Ok(mut g) = cell.lock() {
            *g = Some(map.clone());
        }
    }
    map
}

pub fn classify_cosmetic_color_key(id_or_name: &str) -> String {
    let s = id_or_name.to_ascii_lowercase();
    if s.contains("gold") || s.contains("sun") || s.contains("gilded") || s.contains("amber") || s.contains("crown") {
        "gold".into()
    } else if s.contains("ember") || s.contains("fire") || s.contains("flame") || s.contains("rose") || s.contains("crimson") || s.contains("ruby") || s.contains("red") {
        "rose".into()
    } else if s.contains("frost") || s.contains("ice") || s.contains("cyan") || s.contains("ocean") || s.contains("sky") || s.contains("wave") || s.contains("blue") {
        "cyan".into()
    } else if s.contains("purple") || s.contains("violet") || s.contains("lilac") || s.contains("prism") || s.contains("holo") || s.contains("aurora") || s.contains("nebula") {
        "purple".into()
    } else if s.contains("neon") || s.contains("emerald") || s.contains("mint") || s.contains("clover") || s.contains("matrix") || s.contains("green") || s.contains("shimmer") {
        "emerald".into()
    } else {
        "cyan".into()
    }
}

fn build_loadout_from_slots(
    slots: HashMap<String, String>,
    catalog: &HashMap<String, Value>,
) -> UserCosmeticLoadout {
    let mut out = UserCosmeticLoadout {
        slots: slots.clone(),
        ..Default::default()
    };
    for (slot, item_id) in &slots {
        let sl = slot.to_ascii_lowercase();
        let meta = catalog.get(item_id);
        let name = meta
            .and_then(|m| m.get("name").and_then(|v| v.as_str()))
            .unwrap_or(item_id.as_str());
        if sl.contains("name_effect") || sl.contains("chat.name") {
            out.name_effect_id = item_id.clone();
            out.name_color_key = classify_cosmetic_color_key(&format!("{item_id} {name}"));
        } else if sl.contains("bubble") || sl.contains("message") {
            out.bubble_look_id = item_id.clone();
        } else if sl.contains("title") || sl.contains("plate") {
            let text = meta
                .and_then(|m| m.pointer("/config/text").or_else(|| m.pointer("/config/label")).and_then(|v| v.as_str()))
                .unwrap_or(name);
            out.title_label = text.to_string();
        } else if sl.contains("ring") || sl.contains("lobby") {
            out.lobby_ring_id = item_id.clone();
            out.lobby_ring_color_key = classify_cosmetic_color_key(&format!("{item_id} {name}"));
        } else if sl.contains("sound") {
            out.sound_kit_id = item_id.clone();
        }
    }
    out
}

/// Non-blocking cache read of a user's equipped cosmetics loadout (`chat.name_effect`,
/// `titles.plate`, `chat.bubble`, `lobby.voice_ring`, etc.).
pub fn peek_user_cosmetic_loadout(user_id: &str) -> UserCosmeticLoadout {
    if user_id.is_empty() {
        return UserCosmeticLoadout::default();
    }
    COSMETICS_LOADOUT_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|g| g.get(user_id).cloned())
        .unwrap_or_default()
}

pub fn cosmetic_name_color(user_id: &str) -> String {
    peek_user_cosmetic_loadout(user_id).name_color_key
}

pub fn cosmetic_title_label(user_id: &str) -> String {
    peek_user_cosmetic_loadout(user_id).title_label
}

pub fn cosmetic_bubble_id(user_id: &str) -> String {
    peek_user_cosmetic_loadout(user_id).bubble_look_id
}

pub fn cosmetic_lobby_ring_color(user_id: &str) -> String {
    peek_user_cosmetic_loadout(user_id).lobby_ring_color_key
}

/// Background batch-fetch of `cosmetics_loadouts` for a set of user IDs (e.g. visible chat authors
/// or lobby participants). Calls `on_done` on the UI thread when any new loadouts arrive.
pub fn prefetch_cosmetics_loadouts_bg(
    user_ids: Vec<String>,
    on_done: Option<Box<dyn FnOnce() + Send + 'static>>,
) {
    if !stack::is_live_api() || cfg!(test) {
        return;
    }
    let cache = COSMETICS_LOADOUT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let fetching = COSMETICS_FETCHING.get_or_init(|| Mutex::new(std::collections::HashSet::new()));
    let mut missing = Vec::new();
    {
        let c_guard = cache.lock().ok();
        let mut f_guard = fetching.lock().ok();
        for uid in user_ids {
            if uid.is_empty() || uid.starts_with("local-") {
                continue;
            }
            let cached = c_guard.as_ref().is_some_and(|g| g.contains_key(&uid));
            if cached {
                continue;
            }
            if let Some(fg) = f_guard.as_mut() {
                if fg.insert(uid.clone()) {
                    missing.push(uid);
                }
            }
        }
    }
    if missing.is_empty() {
        return;
    }
    forma_core::spawn_bg(move || {
        let catalog = ensure_cosmetics_catalog_map();
        let mut updated_any = false;
        if let Some(resp) = stack::fetch_cosmetics_loadouts(&missing, None) {
            let people_arr = resp
                .get("people")
                .or_else(|| resp.get("users"))
                .and_then(|v| v.as_array());
            let people_obj = resp
                .get("people")
                .or_else(|| resp.get("users"))
                .and_then(|v| v.as_object())
                .or_else(|| resp.as_object());
            if let Ok(mut cg) = cache.lock() {
                for uid in &missing {
                    let mut slots = HashMap::new();
                    let entry = people_arr
                        .and_then(|arr| {
                            arr.iter().find(|p| {
                                p.get("id").and_then(|v| v.as_str()) == Some(uid.as_str())
                            })
                        })
                        .or_else(|| people_obj.and_then(|m| m.get(uid)));
                    if let Some(p_obj) = entry {
                        if let Some(sl_obj) = p_obj
                            .get("s")
                            .or_else(|| p_obj.get("slots"))
                            .or_else(|| p_obj.get("equipped"))
                            .and_then(|v| v.as_object())
                        {
                            for (k, v) in sl_obj {
                                if let Some(s) = v.as_str() {
                                    slots.insert(k.clone(), s.to_string());
                                }
                            }
                        }
                    }
                    let loadout = build_loadout_from_slots(slots, &catalog);
                    if !loadout.slots.is_empty() {
                        updated_any = true;
                    }
                    cg.insert(uid.clone(), loadout);
                }
            }
        }
        if let Ok(mut fg) = fetching.lock() {
            for uid in &missing {
                fg.remove(uid);
            }
        }
        if updated_any {
            if let Some(cb) = on_done {
                forma_core::post_ui_task(cb);
            }
        }
    });
}

fn notes_file_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home)
        .join(".config")
        .join("forma-tawks")
        .join("notes.json")
}

pub fn load_notes() -> Vec<NoteEntry> {
    let path = notes_file_path();
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
            return parsed
                .into_iter()
                .enumerate()
                .map(|(i, v)| NoteEntry {
                    id: v
                        .get("id")
                        .and_then(|x| x.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| format!("note-{i}")),
                    title: v
                        .get("title")
                        .and_then(|x| x.as_str())
                        .unwrap_or("Untitled")
                        .to_string(),
                    body: v
                        .get("body")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string(),
                    updated: v
                        .get("updated")
                        .and_then(|x| x.as_str())
                        .unwrap_or("Saved")
                        .to_string(),
                })
                .collect();
        }
    }
    if path.exists() {
        return Vec::new();
    }
    vec![NoteEntry {
        id: "note-welcome".into(),
        title: "Personal Scratchpad".into(),
        body: "Jot down game notes, Fantasy Line Change sleeper picks, or daily reminders. Saved locally to ~/.config/forma-tawks/notes.json.".into(),
        updated: "Local".into(),
    }]
}

pub fn save_notes(notes: &[NoteEntry]) {
    if cfg!(test) {
        return;
    }
    let path = notes_file_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let arr: Vec<Value> = notes
        .iter()
        .map(|n| {
            serde_json::json!({
                "id": n.id,
                "title": n.title,
                "body": n.body,
                "updated": n.updated,
            })
        })
        .collect();
    if let Ok(txt) = serde_json::to_string_pretty(&arr) {
        let _ = std::fs::write(path, txt);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DailyGameItem {
    pub game: String,
    pub name: String,
    pub played: bool,
    pub streak_label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MilestoneItem {
    pub key: String,
    pub name: String,
    pub description: String,
    pub reward_label: String,
    pub rarity: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub struct TrophyPartGroup {
    pub title: String,
    pub count_label: String,
    pub items_csv: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub struct CosmeticSlotInfo {
    pub slot: String,
    pub label: String,
    pub surface: String,
}

pub fn load_dailies_today() -> Vec<DailyGameItem> {
    if let Some(val) = stack::fetch_dailies_today() {
        if let Some(arr) = val.as_array() {
            let out: Vec<DailyGameItem> = arr
                .iter()
                .filter_map(|item| {
                    let game = item.get("game").and_then(|v| v.as_str())?.to_string();
                    let name = item
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&game)
                        .to_string();
                    let played = item.get("played").and_then(|v| v.as_bool()).unwrap_or(false);
                    let streak = item.get("streak").and_then(|v| v.as_i64()).unwrap_or(0);
                    let streak_label = if streak > 0 {
                        format!("🔥 {streak} day streak")
                    } else if played {
                        "Completed today".into()
                    } else {
                        "Ready to play today".into()
                    };
                    Some(DailyGameItem {
                        game,
                        name,
                        played,
                        streak_label,
                    })
                })
                .collect();
            if !out.is_empty() {
                return out;
            }
        }
    }
    vec![
        DailyGameItem { game: "connections".into(), name: "Linkup".into(), played: false, streak_label: "Ready to play today".into() },
        DailyGameItem { game: "dots".into(), name: "Dots".into(), played: false, streak_label: "Ready to play today".into() },
        DailyGameItem { game: "wordwheel".into(), name: "Wordwheel".into(), played: false, streak_label: "Ready to play today".into() },
        DailyGameItem { game: "snakebite".into(), name: "Snakebite".into(), played: false, streak_label: "Ready to play today".into() },
        DailyGameItem { game: "railyard".into(), name: "Railyard".into(), played: false, streak_label: "Ready to play today".into() },
        DailyGameItem { game: "earworm".into(), name: "Earworm".into(), played: false, streak_label: "Ready to play today".into() },
    ]
}

pub fn load_milestones() -> Vec<MilestoneItem> {
    if let Some(val) = stack::fetch_milestone_list() {
        let arr_opt = val
            .as_array()
            .or_else(|| val.get("milestones").and_then(|v| v.as_array()))
            .or_else(|| val.get("items").and_then(|v| v.as_array()));
        if let Some(arr) = arr_opt {
            let out: Vec<MilestoneItem> = arr
                .iter()
                .take(32)
                .map(|m| {
                    let key = m
                        .get("key")
                        .or_else(|| m.get("id"))
                        .or_else(|| m.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("milestone")
                        .to_string();
                    let name = m
                        .get("name")
                        .or_else(|| m.get("title"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Milestone")
                        .to_string();
                    let description = m
                        .get("description")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Earn by playing daily puzzles and hub games.")
                        .to_string();
                    let rarity = m
                        .get("rarity")
                        .or_else(|| m.get("tier"))
                        .or_else(|| m.get("clearance"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("PUBLIC")
                        .to_ascii_uppercase();
                    let pts = m
                        .get("score_reward")
                        .or_else(|| m.get("points"))
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0);
                    let reward_label = if pts > 0 {
                        format!("+{pts} XP")
                    } else {
                        "MEDAL".into()
                    };
                    MilestoneItem {
                        key,
                        name,
                        description,
                        reward_label,
                        rarity,
                    }
                })
                .collect();
            if !out.is_empty() {
                return out;
            }
        }
    }
    vec![MilestoneItem {
        key: "daily_streak".into(),
        name: "Daily Streak".into(),
        description: "Complete today's daily puzzles in the Tawks hub to earn medals and XP.".into(),
        reward_label: "+100 XP".into(),
        rarity: "PUBLIC".into(),
    }]
}

#[allow(dead_code)]
pub fn load_trophy_parts() -> Vec<TrophyPartGroup> {
    if let Some(val) = stack::fetch_trophy_catalog() {
        let mut out = Vec::new();
        for (key, title) in [
            ("shapes", "Trophy Shapes"),
            ("materials", "Finishes & Materials"),
            ("bases", "Pedestal Bases"),
            ("accents", "Accent Colors"),
            ("icons", "Engraving Icons"),
        ] {
            if let Some(arr) = val.get(key).and_then(|v| v.as_array()) {
                let names: Vec<String> = arr
                    .iter()
                    .filter_map(|v| {
                        v.as_str()
                            .map(String::from)
                            .or_else(|| v.get("name").and_then(|x| x.as_str()).map(String::from))
                    })
                    .collect();
                if !names.is_empty() {
                    out.push(TrophyPartGroup {
                        title: title.into(),
                        count_label: format!("{} OPTIONS", names.len()),
                        items_csv: names.join(" · "),
                    });
                }
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    vec![TrophyPartGroup {
        title: "Trophy Shapes".into(),
        count_label: "8 OPTIONS".into(),
        items_csv: "cup · shield · star · belt · plate · puck · spoon · crown".into(),
    }]
}

#[allow(dead_code)]
pub fn load_cosmetic_slots() -> Vec<CosmeticSlotInfo> {
    if let Some(val) = stack::fetch_cosmetics_catalog() {
        if let Some(arr) = val.get("slots").and_then(|v| v.as_array()) {
            let out: Vec<CosmeticSlotInfo> = arr
                .iter()
                .map(|s| CosmeticSlotInfo {
                    slot: s.get("slot").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    label: s.get("label").and_then(|v| v.as_str()).unwrap_or("Cosmetic Slot").to_string(),
                    surface: s
                        .get("surface")
                        .and_then(|v| v.as_str())
                        .unwrap_or("profile")
                        .to_uppercase(),
                })
                .collect();
            if !out.is_empty() {
                return out;
            }
        }
    }
    vec![CosmeticSlotInfo {
        slot: "chat.bubble".into(),
        label: "Bubble style".into(),
        surface: "CHAT".into(),
    }]
}

// ── Profile Page (`/u/[name]`) & Wall Loader ──

#[derive(Clone, Debug, PartialEq)]
pub struct ProfileWallPostItem {
    pub id: String,
    pub author_name: String,
    pub author_username: String,
    pub author_avatar: String,
    pub body: String,
    pub at: String,
    pub can_delete: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ProfilePageData {
    pub found: bool,
    pub is_own: bool,
    pub limited: bool,
    pub user_id: String,
    pub username: String,
    pub display_name: String,
    pub avatar_url: String,
    pub rank: i64,
    pub xp: i64,
    pub tier_label: String,
    pub bio: String,
    pub status_line: String,
    pub top_friends: Vec<(String, String)>,
    pub badges: Vec<(String, String)>,
    pub trophies: Vec<(String, String)>,
    pub keepsakes: Vec<(String, String)>,
    pub groups: Vec<String>,
    pub wall_open: bool,
    pub wall_posts: Vec<ProfileWallPostItem>,
}

pub fn load_profile_page_data(target_username: &str, fallback_me: &crate::CurrentUser) -> ProfilePageData {
    let uname = if target_username.trim().is_empty() {
        fallback_me.username.clone()
    } else {
        target_username.trim().trim_start_matches('@').to_string()
    };
    let is_own_guess = uname.eq_ignore_ascii_case(&fallback_me.username);
    if let Some(val) = stack::fetch_profile_page(&uname) {
        let user = val.get("user").unwrap_or(&val);
        let uid = user.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let u_uname = user
            .get("username")
            .and_then(|v| v.as_str())
            .unwrap_or(&uname)
            .to_string();
        let dname = user
            .get("display_name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&u_uname)
            .to_string();
        let av = resolve_avatar_url_for_user(
            user.get("avatar_url").and_then(|v| v.as_str()),
            &uid,
            &u_uname,
        );
        let xp = user.get("xp").and_then(|v| v.as_i64()).unwrap_or(0);
        let rank = crate::rank_for_xp(xp);
        let is_own = val
            .get("is_own")
            .or_else(|| val.get("own"))
            .and_then(|v| v.as_bool())
            .unwrap_or(is_own_guess || uid == fallback_me.id);
        let limited = val.get("limited").and_then(|v| v.as_bool()).unwrap_or(false);
        let bio = val
            .get("bio")
            .or_else(|| val.pointer("/profile/bio"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let status_line = val
            .get("status_line")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let top_friends: Vec<(String, String)> = val
            .get("top_friends")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|f| {
                        let fu = f.get("username").and_then(|v| v.as_str())?;
                        let fd = f
                            .get("display_name")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .unwrap_or(fu);
                        Some((fu.to_string(), fd.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let badges: Vec<(String, String)> = val
            .get("badges")
            .or_else(|| val.get("medals"))
            .or_else(|| val.get("showcase"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|b| {
                        let m = b.get("milestone").unwrap_or(b);
                        let nm = m.get("name").and_then(|v| v.as_str())?;
                        let rar = m.get("rarity").or_else(|| m.get("tier")).and_then(|v| v.as_str()).unwrap_or("MEDAL");
                        Some((nm.to_string(), rar.to_uppercase()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let trophies: Vec<(String, String)> = val
            .get("trophies")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|t| {
                        let nm = t.get("name").and_then(|v| v.as_str())?;
                        let ln = t.get("line").and_then(|v| v.as_str()).unwrap_or("");
                        Some((nm.to_string(), ln.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let keepsakes: Vec<(String, String)> = val
            .get("keepsakes")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|k| {
                        let id = k.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let title = k
                            .get("title")
                            .or_else(|| k.get("kind"))
                            .and_then(|v| v.as_str())?;
                        Some((id.to_string(), title.to_string()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let groups: Vec<String> = val
            .get("groups")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|g| g.get("name").and_then(|v| v.as_str()).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let wall_open = val
            .get("can_post_wall")
            .and_then(|v| v.as_bool())
            .unwrap_or_else(|| val.get("wall").and_then(|v| v.as_str()) != Some("closed"));
        let wall_posts: Vec<ProfileWallPostItem> = val
            .get("wall_posts")
            .or_else(|| val.get("posts"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|p| {
                        let id = p.get("id").and_then(|v| v.as_str())?.to_string();
                        let body = p.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        let au = p.get("author");
                        let a_uname = au.and_then(|a| a.get("username")).and_then(|v| v.as_str()).unwrap_or("member").to_string();
                        let a_name = au
                            .and_then(|a| a.get("display_name").or_else(|| a.get("username")))
                            .and_then(|v| v.as_str())
                            .unwrap_or(&a_uname)
                            .to_string();
                        let a_uid = au.and_then(|a| a.get("id")).and_then(|v| v.as_str()).unwrap_or("");
                        let a_av = resolve_avatar_url_for_user(
                            au.and_then(|a| a.get("avatar_url")).and_then(|v| v.as_str()),
                            a_uid,
                            &a_uname,
                        );
                        let at = p
                            .get("at")
                            .or_else(|| p.get("created_at"))
                            .and_then(|v| v.as_str())
                            .map(|s| s.chars().take(10).collect::<String>())
                            .unwrap_or_default();
                        let can_delete = p.get("can_delete").and_then(|v| v.as_bool()).unwrap_or(is_own);
                        Some(ProfileWallPostItem {
                            id,
                            author_name: a_name,
                            author_username: a_uname,
                            author_avatar: a_av,
                            body,
                            at,
                            can_delete,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        return ProfilePageData {
            found: true,
            is_own,
            limited,
            user_id: uid,
            username: u_uname,
            display_name: dname,
            avatar_url: av,
            rank,
            xp,
            tier_label: crate::rank_tier_label(rank).to_string(),
            bio,
            status_line,
            top_friends,
            badges,
            trophies,
            keepsakes,
            groups,
            wall_open,
            wall_posts,
        };
    }

    // Fallback to own cached user when offline or unavailable
    ProfilePageData {
        found: is_own_guess,
        is_own: is_own_guess,
        limited: false,
        user_id: fallback_me.id.clone(),
        username: uname,
        display_name: if is_own_guess {
            fallback_me.display_name.clone()
        } else {
            target_username.to_string()
        },
        avatar_url: fallback_me.avatar_url.clone(),
        rank: fallback_me.rank,
        xp: fallback_me.xp,
        tier_label: crate::rank_tier_label(fallback_me.rank).to_string(),
        bio: load_profile_card_info(&fallback_me.id).bio,
        status_line: load_profile_card_info(&fallback_me.id).status_text,
        top_friends: Vec::new(),
        badges: Vec::new(),
        trophies: Vec::new(),
        keepsakes: Vec::new(),
        groups: Vec::new(),
        wall_open: false,
        wall_posts: Vec::new(),
    }
}

// ── Hub Builder (`/builder`), Made Activities & Shared Sim (`/sim/[code]`) Loaders ──

#[derive(Clone, Debug, PartialEq)]
pub struct BuilderHubEntry {
    pub niche_id: String,
    pub slug: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuilderCardEntry {
    pub id: String,
    pub change_id: String,
    pub title: String,
    pub status: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BuilderReleaseEntry {
    pub id: String,
    pub summary: String,
    pub at: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MadeActivityEntry {
    pub id: String,
    pub name: String,
    pub status: String,
    pub share_code: String,
}

pub fn load_builder_hubs() -> Vec<BuilderHubEntry> {
    if let Some(val) = stack::fetch_builder_hubs() {
        let arr = val
            .as_array()
            .or_else(|| val.get("hubs").and_then(|v| v.as_array()));
        if let Some(arr) = arr {
            return arr
                .iter()
                .filter_map(|h| {
                    let id = h.get("niche_id").or_else(|| h.get("id")).and_then(|v| v.as_str())?.to_string();
                    let slug = h.get("slug").and_then(|v| v.as_str()).unwrap_or(&id).to_string();
                    let name = h.get("name").and_then(|v| v.as_str()).unwrap_or(&slug).to_string();
                    Some(BuilderHubEntry { niche_id: id, slug, name })
                })
                .collect();
        }
    }
    Vec::new()
}

pub fn load_builder_state_cards(niche_id: &str) -> (Vec<BuilderCardEntry>, Vec<BuilderReleaseEntry>) {
    let mut cards = Vec::new();
    let mut releases = Vec::new();
    if let Some(val) = stack::fetch_builder_state(niche_id) {
        if let Some(arr) = val.get("cards").and_then(|v| v.as_array()) {
            for c in arr {
                let id = c.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let change_id = c
                    .get("change_id")
                    .or_else(|| c.pointer("/change/id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let title = c
                    .get("title")
                    .or_else(|| c.get("summary"))
                    .or_else(|| c.get("body"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Builder card")
                    .to_string();
                let status = c
                    .get("status")
                    .or_else(|| c.get("state"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("open")
                    .to_uppercase();
                let body = c.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string();
                cards.push(BuilderCardEntry { id, change_id, title, status, body });
            }
        }
        if let Some(arr) = val.get("releases").and_then(|v| v.as_array()) {
            for r in arr {
                let id = r.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let summary = r
                    .get("summary")
                    .or_else(|| r.get("title"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Release")
                    .to_string();
                let at = r
                    .get("created_at")
                    .and_then(|v| v.as_str())
                    .map(|s| s.chars().take(16).collect())
                    .unwrap_or_default();
                releases.push(BuilderReleaseEntry { id, summary, at });
            }
        }
    }
    (cards, releases)
}

pub fn load_my_made_activities() -> Vec<MadeActivityEntry> {
    if let Some(val) = stack::fetch_my_made_activities() {
        if let Some(arr) = val.as_array() {
            return arr
                .iter()
                .filter_map(|a| {
                    let id = a.get("id").and_then(|v| v.as_str())?.to_string();
                    let name = a
                        .get("name")
                        .or_else(|| a.get("title"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Activity")
                        .to_string();
                    let status = a
                        .get("status")
                        .and_then(|v| v.as_str())
                        .unwrap_or("draft")
                        .to_uppercase();
                    let share_code = a
                        .get("share_code")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    Some(MadeActivityEntry { id, name, status, share_code })
                })
                .collect();
        }
    }
    Vec::new()
}

#[cfg(test)]
mod cosmetics_tests {
    use super::*;

    #[test]
    fn cosmetics_loadout_slot_resolution() {
        let mut catalog = HashMap::new();
        catalog.insert(
            "name-gold-rush".into(),
            serde_json::json!({ "id": "name-gold-rush", "name": "Gold Rush" }),
        );
        catalog.insert(
            "title-puck-boss".into(),
            serde_json::json!({ "id": "title-puck-boss", "name": "Puck Boss", "config": { "text": "PUCK BOSS" } }),
        );
        catalog.insert(
            "ring-frost-halo".into(),
            serde_json::json!({ "id": "ring-frost-halo", "name": "Frost Halo" }),
        );
        catalog.insert(
            "bubble-glass".into(),
            serde_json::json!({ "id": "bubble-glass", "name": "Glass Bubble" }),
        );
        let mut slots = HashMap::new();
        slots.insert("chat.name_effect".into(), "name-gold-rush".into());
        slots.insert("titles.plate".into(), "title-puck-boss".into());
        slots.insert("lobby.voice_ring".into(), "ring-frost-halo".into());
        slots.insert("chat.bubble".into(), "bubble-glass".into());

        let loadout = build_loadout_from_slots(slots, &catalog);
        assert_eq!(loadout.name_color_key, "gold");
        assert_eq!(loadout.title_label, "PUCK BOSS");
        assert_eq!(loadout.lobby_ring_color_key, "cyan");
        assert_eq!(loadout.bubble_look_id, "bubble-glass");
    }
}
