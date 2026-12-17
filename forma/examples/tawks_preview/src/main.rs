mod activity_webview;
mod aec;
mod arcade;
mod attachments;
mod card_render;
mod chat_rich;
mod desktop;
mod dpdfnet;
mod voiceprint;
mod emu_rtc;
mod emu_view;
mod events;
mod lobby_activities;
mod lobby_rtc;
mod mesh3d;
mod photo_viewer;
mod popouts;
mod settings;
mod shell_data;
mod shift_confirm;
mod shortcuts;
mod sidebar_layout;
mod sound_kit;
mod sounds;
mod store_view;
mod tawkathon_client;
mod tawks_runtime;
mod toasts;
mod trophies_studio;
mod userlist_edge;
mod video_player;
mod voice;
mod workflows;

pub use tawks_games::{arcade_3d, arcade_engines, game_controls, minigame_canvas, remote_play};
pub use tawks_net::{deep_link, stack};

pub use chat_rich::{ChatMessageBody, ChatMessageBodyProps, ChatRichData};
pub use photo_viewer::{PhotoViewerHost, PhotoViewerHostProps};
pub use popouts::{MessagePopoutHost, MessagePopoutHostProps};
pub use shift_confirm::{ShiftConfirmHost, ShiftConfirmHostProps};
pub use toasts::{ToastHost, ToastHostProps};
pub use userlist_edge::{UserlistEdgeHost, UserlistEdgeHostProps};

include!(concat!(env!("OUT_DIR"), "/forma_components.rs"));

pub use arcade::{ArcadePane, ArcadePaneProps};
pub use emu_view::{EmuPane, EmuPaneProps};
pub use settings::{SettingsView, SettingsViewProps};
pub use card_render::{
    LobbyBannerView, LobbyBannerViewProps, ShowcaseMedalView, ShowcaseMedalViewProps,
};
pub use store_view::{
    CustomizeView, CustomizeViewProps, ProfileBannerView, ProfileBannerViewProps, ProfileCharView,
    ProfileCharViewProps, StoreView, StoreViewProps,
};
pub use tawkathon_client::{TawkathonPane, TawkathonPaneProps};
pub use trophies_studio::{AwardsView, AwardsViewProps};
pub use tawks_runtime::{seed_typing_users, TypingUser};
pub use workflows::{is_workflow_channel, is_workflow_channel_in_hub, WorkflowHost, WorkflowHostProps};

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq)]
pub struct EmojiGroupDef {
    pub label: String,
    pub emojis: Vec<String>,
}

/// Exact `apps/tawks/src/lib/emoji-data.ts` `EMOJI_GROUPS` for the floating Emoji Picker popover.
pub fn emoji_picker_groups() -> Vec<EmojiGroupDef> {
    let mk = |label: &str, list: &[&str]| EmojiGroupDef {
        label: label.to_string(),
        emojis: list.iter().map(|s| (*s).to_string()).collect(),
    };
    vec![
        mk(
            "SMILEYS",
            &[
                "😀", "😂", "🥹", "😍", "🤩", "😎", "🤔", "😏",
                "😢", "😭", "😤", "🥺", "😱", "🤯", "🤮", "🫠",
            ],
        ),
        mk(
            "GESTURES",
            &["👍", "👎", "👏", "🙌", "🤝", "✌️", "🤞", "💪", "🫡", "🫶", "👀", "🧠"],
        ),
        mk(
            "HEARTS",
            &["❤️", "🧡", "💛", "💚", "💙", "💜", "🖤", "🤍", "💯", "💔", "❤️‍🔥", "💖"],
        ),
        mk(
            "OBJECTS",
            &["🔥", "⭐", "✨", "🎉", "🎊", "💀", "👻", "🚀", "💎", "🏆", "🎯", "⚡"],
        ),
        mk(
            "FLAGS",
            &["🏳️", "🚩", "🏴", "🇺🇸", "🇬🇧", "🇨🇦", "🇦🇺", "🇩🇪"],
        ),
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub struct SlashCommandDef {
    pub id: String,
    pub command: String,
    pub name: String,
    pub args: String,
    pub group: String,
    pub icon: String,
    pub place: String,
}

fn slash_commands_cache() -> &'static Mutex<Option<Vec<SlashCommandDef>>> {
    static CACHE: OnceLock<Mutex<Option<Vec<SlashCommandDef>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

pub fn local_slash_commands() -> Vec<SlashCommandDef> {
    let mk = |cmd: &str, name: &str, args: &str, group: &str, icon: &str| SlashCommandDef {
        id: format!("local:{cmd}"),
        command: cmd.to_string(),
        name: name.to_string(),
        args: args.to_string(),
        group: group.to_string(),
        icon: icon.to_string(),
        place: "chat".to_string(),
    };
    vec![
        mk("poll", "Ask the chat a question", "question | choice | choice", "You", "bar-chart-2"),
        mk("give", "Give tickets to someone", "@user amount reason", "You", "ticket"),
        mk("play", "Play a song in your voice lobby", "song", "You", "music"),
        mk("react", "React with your avatar", "wave | celebrate", "You", "smile"),
        mk("shrug", "Send ¯\\_(ツ)_/¯", "", "You", "smile"),
        mk("bug", "Report a bug", "what went wrong", "Feedback", "bug"),
        mk("feature", "Suggest a feature", "what you want", "Feedback", "sparkles"),
        mk("idea", "Share an idea", "your idea", "Feedback", "lightbulb"),
        mk("improve", "Suggest an improvement", "what could be better", "Feedback", "wrench"),
        mk("feedback", "Send general feedback", "your thoughts", "Feedback", "message-square"),
    ]
}

pub fn parse_server_slash_commands(raw: &serde_json::Value) -> Vec<SlashCommandDef> {
    let Some(arr) = raw.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_str()?.trim().to_string();
            let command = item.get("command")?.as_str()?.trim().trim_start_matches('/').to_string();
            if id.is_empty() || command.is_empty() {
                return None;
            }
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(&command)
                .to_string();
            let place = item
                .get("place")
                .and_then(|v| v.as_str())
                .unwrap_or("chat")
                .to_string();
            let group = item
                .get("bot")
                .and_then(|b| b.get("display_name").or_else(|| b.get("username")))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| "Commands".to_string());
            let args = item
                .get("inputs")
                .and_then(|v| v.as_array())
                .map(|ins| {
                    ins.iter()
                        .filter_map(|i| {
                            i.get("label")
                                .or_else(|| i.get("name"))
                                .and_then(|v| v.as_str())
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            let icon = item
                .get("icon")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("terminal")
                .to_string();
            Some(SlashCommandDef {
                id,
                command,
                name,
                args,
                group,
                icon,
                place,
            })
        })
        .collect()
}

/// Returns local + cached server slash commands immediately (non-blocking).
pub fn get_slash_commands() -> Vec<SlashCommandDef> {
    let mut out = local_slash_commands();
    if let Ok(guard) = slash_commands_cache().lock() {
        if let Some(server) = guard.as_ref() {
            for sc in server {
                if !out.iter().any(|x| x.command.eq_ignore_ascii_case(&sc.command)) {
                    out.push(sc.clone());
                }
            }
        }
    }
    out
}

/// Fetches server slash commands via `rspc/command_list` and updates the cache.
pub fn refresh_slash_commands_live() -> Vec<SlashCommandDef> {
    if !crate::stack::is_live_api() || crate::stack::is_guest_session() {
        return get_slash_commands();
    }
    if let Some(val) = crate::stack::fetch_commands_list() {
        let parsed = parse_server_slash_commands(&val);
        if let Ok(mut guard) = slash_commands_cache().lock() {
            *guard = Some(parsed);
        }
    }
    get_slash_commands()
}

pub fn filter_slash_commands(all: &[SlashCommandDef], draft: &str) -> Vec<SlashCommandDef> {
    let trimmed = draft.trim_start();
    let Some(rest) = trimmed.strip_prefix('/') else {
        return Vec::new();
    };
    let head = rest.split_whitespace().next().unwrap_or("").to_lowercase();
    let has_space = rest.chars().any(char::is_whitespace);
    let mut hits: Vec<(u8, SlashCommandDef)> = all
        .iter()
        .filter_map(|c| {
            let cmd = c.command.to_lowercase();
            if head.is_empty() {
                Some((0, c.clone()))
            } else if has_space {
                if cmd == head { Some((0, c.clone())) } else { None }
            } else if cmd == head {
                Some((0, c.clone()))
            } else if cmd.starts_with(&head) {
                Some((1, c.clone()))
            } else if cmd.contains(&head) || c.name.to_lowercase().contains(&head) {
                Some((2, c.clone()))
            } else {
                None
            }
        })
        .collect();
    hits.sort_by_key(|(rank, _)| *rank);
    hits.into_iter().take(10).map(|(_, c)| c).collect()
}

/// Exact `apps/tawks/src/lib/emoji-data.ts` `STANDARD_EMOJI_NAMES` for `:shortcode:` autocomplete.
pub const STANDARD_EMOJI_NAMES: &[(&str, &str)] = &[
    ("smile", "😀"), ("grinning", "😀"), ("joy", "😂"), ("laugh", "😂"),
    ("pleading", "🥹"), ("heart_eyes", "😍"), ("star_struck", "🤩"),
    ("sunglasses", "😎"), ("cool", "😎"), ("thinking", "🤔"), ("smirk", "😏"),
    ("cry", "😢"), ("sob", "😭"), ("angry", "😤"), ("rage", "😤"),
    ("puppy_eyes", "🥺"), ("scream", "😱"), ("exploding_head", "🤯"),
    ("vomit", "🤮"), ("melting", "🫠"), ("thumbsup", "👍"), ("+1", "👍"),
    ("thumbsdown", "👎"), ("-1", "👎"), ("clap", "👏"), ("raised_hands", "🙌"),
    ("handshake", "🤝"), ("peace", "✌️"), ("crossed_fingers", "🤞"),
    ("muscle", "💪"), ("flex", "💪"), ("salute", "🫡"), ("heart_hands", "🫶"),
    ("eyes", "👀"), ("brain", "🧠"), ("heart", "❤️"), ("red_heart", "❤️"),
    ("orange_heart", "🧡"), ("yellow_heart", "💛"), ("green_heart", "💚"),
    ("blue_heart", "💙"), ("purple_heart", "💜"), ("black_heart", "🖤"),
    ("white_heart", "🤍"), ("100", "💯"), ("broken_heart", "💔"),
    ("heart_on_fire", "❤️‍🔥"), ("sparkling_heart", "💖"), ("fire", "🔥"),
    ("flame", "🔥"), ("star", "⭐"), ("sparkles", "✨"), ("tada", "🎉"),
    ("party", "🎉"), ("confetti", "🎊"), ("skull", "💀"), ("ghost", "👻"),
    ("rocket", "🚀"), ("gem", "💎"), ("diamond", "💎"), ("trophy", "🏆"),
    ("dart", "🎯"), ("bullseye", "🎯"), ("zap", "⚡"), ("lightning", "⚡"),
    ("white_flag", "🏳️"), ("red_flag", "🚩"), ("flag_us", "🇺🇸"),
    ("flag_gb", "🇬🇧"), ("flag_ca", "🇨🇦"), ("flag_au", "🇦🇺"), ("flag_de", "🇩🇪"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct EmojiSuggestionDef {
    pub name: String,
    pub emoji: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MentionCandidateDef {
    pub handle: String,
    pub label: String,
    pub kind: String, // "friend" | "member" | "bot" | "role"
    pub avatar_url: String,
}

/// Detect an active `:shortcode` query at `caret_chars` (matches `emoji-autocomplete.svelte:57-76`).
/// Returns `(colon_start_char, end_char, query)` when `query.len() >= 2` with no whitespace.
pub fn detect_emoji_query(text: &str, caret_chars: usize) -> Option<(usize, usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let end = caret_chars.min(chars.len());
    let mut colon = None;
    for i in (0..end).rev() {
        let ch = chars[i];
        if ch == ':' {
            colon = Some(i);
            break;
        }
        if ch.is_whitespace() {
            return None;
        }
    }
    let start = colon?;
    if start > 0 && chars[start - 1].is_ascii_alphanumeric() {
        return None;
    }
    let query: String = chars[start + 1..end].iter().collect();
    if query.len() < 2 || query.chars().any(char::is_whitespace) {
        return None;
    }
    Some((start, end, query))
}

/// Filter `STANDARD_EMOJI_NAMES` matching `query` (deduplicated by emoji, up to 8).
pub fn filter_emoji_suggestions(query: &str) -> Vec<EmojiSuggestionDef> {
    let term = query.trim().to_ascii_lowercase();
    if term.len() < 2 {
        return Vec::new();
    }
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    // Prefix matches first, then substring matches
    for pass in 0..2 {
        for &(name, emoji) in STANDARD_EMOJI_NAMES {
            if seen.contains(emoji) {
                continue;
            }
            let matched = if pass == 0 {
                name.starts_with(&term)
            } else {
                name.contains(&term)
            };
            if matched {
                seen.insert(emoji);
                out.push(EmojiSuggestionDef {
                    name: name.to_string(),
                    emoji: emoji.to_string(),
                });
                if out.len() >= 8 {
                    return out;
                }
            }
        }
    }
    out
}

/// Detect an active `@mention` query at `caret_chars` (matches `mention-autocomplete.svelte:105-125`).
/// Returns `(at_start_char, end_char, query)` when `@` is preceded by start/non-word and has no whitespace.
pub fn detect_mention_query(text: &str, caret_chars: usize) -> Option<(usize, usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let end = caret_chars.min(chars.len());
    let mut at_idx = None;
    for i in (0..end).rev() {
        let ch = chars[i];
        if ch == '@' {
            at_idx = Some(i);
            break;
        }
        if ch.is_whitespace() {
            return None;
        }
    }
    let start = at_idx?;
    if start > 0 {
        let prev = chars[start - 1];
        if prev.is_alphanumeric() || prev == '_' || prev == '@' {
            return None;
        }
    }
    let query: String = chars[start + 1..end].iter().collect();
    if query.chars().any(char::is_whitespace) {
        return None;
    }
    Some((start, end, query))
}

/// Collect real `@mention` candidates (friends, hub members, bots, roles) matching `query` (up to 8).
/// Fast non-blocking check whether `@handle` matches any known friend, DM member, or cached hub user.
/// Mirrors `message-content.svelte:68-76` (`taggable`).
pub fn is_known_mention_handle(handle_lower: &str) -> bool {
    if let Some(m) = DM_BANNER_CACHE.get() {
        if let Ok(g) = m.lock() {
            for (k, info) in g.iter() {
                if k.eq_ignore_ascii_case(handle_lower)
                    || info.display_name.eq_ignore_ascii_case(handle_lower)
                {
                    return true;
                }
                if info
                    .members
                    .iter()
                    .any(|mb| mb.name.eq_ignore_ascii_case(handle_lower))
                {
                    return true;
                }
            }
        }
    }
    if let Some(m) = LIVE_USERLIST_CACHE.get() {
        if let Ok(g) = m.lock() {
            for groups in g.values() {
                for grp in groups {
                    if grp.users.iter().any(|u| {
                        u.username.eq_ignore_ascii_case(handle_lower)
                            || u.display_name.eq_ignore_ascii_case(handle_lower)
                    }) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub fn filter_mention_candidates(
    hub: &str,
    channel: &str,
    query: &str,
) -> Vec<MentionCandidateDef> {
    let term = query.trim().to_ascii_lowercase();
    let me = seed_current_user();
    let mut seen: HashSet<String> = HashSet::new();
    let mut all: Vec<MentionCandidateDef> = Vec::new();

    // 1. Friends / DMs from the rail
    for dm in seed_dm_rail() {
        let is_group = !dm.avatar_url_2.is_empty() || dm.extra_count > 0;
        if is_group || dm.label.eq_ignore_ascii_case("notes") || dm.label.trim().is_empty() {
            continue;
        }
        let key = dm.label.to_ascii_lowercase();
        if key == me.username.to_ascii_lowercase() || key == me.display_name.to_ascii_lowercase() {
            continue;
        }
        if seen.insert(key) {
            all.push(MentionCandidateDef {
                handle: dm.label.clone(),
                label: dm.label,
                kind: "friend".into(),
                avatar_url: dm.avatar_url,
            });
        }
    }

    // 2. Members & bots from the active hub / conversation userlist
    for grp in seed_userlist_for(hub, channel) {
        for u in grp.users {
            if u.is_me || u.id == me.id {
                continue;
            }
            let handle = if !u.username.is_empty() {
                u.username.clone()
            } else {
                u.display_name.clone()
            };
            if handle.trim().is_empty() {
                continue;
            }
            let key = handle.to_ascii_lowercase();
            if seen.insert(key) {
                all.push(MentionCandidateDef {
                    handle,
                    label: if !u.display_name.is_empty() {
                        u.display_name
                    } else {
                        u.username
                    },
                    kind: if u.is_bot { "bot".into() } else { "member".into() },
                    avatar_url: u.avatar_url,
                });
            }
        }
    }

    all.into_iter()
        .filter(|c| {
            term.is_empty()
                || c.handle.to_ascii_lowercase().starts_with(&term)
                || c.label.to_ascii_lowercase().starts_with(&term)
                || c.handle.to_ascii_lowercase().contains(&term)
                || c.label.to_ascii_lowercase().contains(&term)
        })
        .take(8)
        .collect()
}

/// Replace `[start_char..end_char]` in `text` with `replacement`.
pub fn replace_char_range(text: &str, start_char: usize, end_char: usize, replacement: &str) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    let lo = start_char.min(chars.len());
    let hi = end_char.min(chars.len()).max(lo);
    chars.splice(lo..hi, replacement.chars());
    chars.into_iter().collect()
}

pub fn parse_give_command(text: &str) -> Result<(String, u64, Option<String>), String> {
    const USAGE: &str = "Use /give @user amount reason";
    let mut parts = text.trim().splitn(4, char::is_whitespace);
    let _cmd = parts.next();
    let recipient = parts
        .next()
        .map(|s| s.trim_start_matches('@').trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| USAGE.to_string())?;
    let amt_str = parts
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| USAGE.to_string())?;
    let amount: u64 = amt_str
        .parse()
        .map_err(|_| "The amount has to be a whole number of tickets".to_string())?;
    if amount < 1 {
        return Err("Give at least 1 ticket".to_string());
    }
    let reason = parts
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    Ok((recipient.to_string(), amount, reason))
}

pub fn extract_command_outcome(run: &serde_json::Value) -> (Option<String>, Option<String>) {
    let err = run
        .get("responses")
        .and_then(|r| r.get("error"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let notice = run
        .get("complete_message")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    (err, notice)
}

#[derive(Clone, Debug, PartialEq)]
pub struct RailItem {
    pub initials: String,
    pub label: String,
    pub avatar_url: String,
    pub avatar_url_2: String,
    pub extra_count: usize,
    pub chat_id: String,
    pub unread_count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChannelDef {
    pub name: String,
    pub icon: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChannelGroup {
    pub title: String,
    pub divider_top: bool,
    pub channels: Vec<ChannelDef>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HubDef {
    pub id: String,
    pub icon: String,
    pub logo_url: String,
    pub show_actions: bool,
    pub groups: Vec<ChannelGroup>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatMsg {
    pub id: String,
    pub channel: String,
    pub author_id: String,
    pub author: String,
    pub avatar_url: String,
    pub initials: String,
    pub time: String,
    pub body: String,
    pub code_block: String,
    pub link_url: String,
    pub rich: chat_rich::ChatRichData,
    pub reactions: Vec<shell_data::ReactionPill>,
    pub pinned: bool,
    pub edited: bool,
    pub is_mine: bool,
    pub is_friend: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CurrentUser {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub avatar_url: String,
    pub rank: i64,
    pub xp: i64,
    pub tickets: u32,
    pub rank_label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UserEntry {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub avatar_url: String,
    pub rank_badge: String,
    pub xp_label: String,
    pub sub_label: String,
    pub status_label: String,
    pub role_tier_label: String,
    pub is_online: bool,
    pub is_bot: bool,
    pub is_gold: bool,
    pub is_me: bool,
    pub name_color: String,
}

pub struct UserNameView;

#[derive(Clone)]
pub struct UserNameViewProps {
    pub name: forma_core::Prop<String>,
    pub color: forma_core::Prop<String>,
}

impl UserNameView {
    fn build(props: UserNameViewProps) -> forma_core::NodeId {
        use forma_core::{with_ui, Color, Overflow, StylePatch, StyleRule, StyleSheet};
        use std::sync::{Mutex, OnceLock};
        static NAME_COLOR_CLASSES: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
        let label = props.name.get();
        let hex = props.color.get();
        let norm = hex.trim().to_ascii_lowercase();
        let (cls, col): (&'static str, Color) = if norm.starts_with('#') && norm.len() == 7 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&norm[1..3], 16),
                u8::from_str_radix(&norm[3..5], 16),
                u8::from_str_radix(&norm[5..7], 16),
            ) {
                let map = NAME_COLOR_CLASSES.get_or_init(|| Mutex::new(HashMap::new()));
                let key = {
                    let mut guard = map.lock().unwrap();
                    *guard
                        .entry(norm[1..7].to_string())
                        .or_insert_with(|| Box::leak(format!("Userlist::name_{}", &norm[1..7]).into_boxed_str()))
                };
                (key, Color::rgb(r, g, b))
            } else {
                ("Userlist::name_default", Color::rgb(0xe4, 0xe4, 0xe7))
            }
        } else {
            ("Userlist::name_default", Color::rgb(0xe4, 0xe4, 0xe7))
        };
        with_ui(|ui| {
            if !ui.has_rule(cls) {
                ui.register_sheet(StyleSheet {
                    rules: vec![StyleRule {
                        class: cls,
                        base: StylePatch {
                            font_size: Some(14.0),
                            font_weight: Some(700),
                            tracking: Some(-0.35),
                            color: Some(col),
                            overflow: Some(Overflow::Clip),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: Vec::new(),
                    }],
                });
            }
        });
        let id = forma_core::el_text(label);
        with_ui(|ui| {
            ui.add_class(id, cls);
        });
        id
    }

    pub fn mount(props: UserNameViewProps) {
        let id = Self::build(props);
        forma_core::with_ui(|ui| {
            ui.root = Some(id);
        });
    }

    pub fn mount_into(parent: forma_core::NodeId, props: UserNameViewProps) {
        let id = Self::build(props);
        forma_core::with_ui(|ui| {
            ui.append_child(parent, id);
        });
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FriendGroupOption {
    pub id: String,
    pub name: String,
    pub member_count: usize,
    pub member_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UserGroup {
    pub title: String,
    pub count_label: String,
    pub show_count: bool,
    pub users: Vec<UserEntry>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GroupedChatMsg {
    pub msg: ChatMsg,
    pub grouped: bool,
}

pub fn group_visible_messages(
    list: &[ChatMsg],
    ch: &str,
    echo: bool,
    query: &str,
) -> Vec<GroupedChatMsg> {
    let q = query.trim().to_ascii_lowercase();
    let mut out: Vec<GroupedChatMsg> = Vec::new();
    let mut prev_author: Option<&str> = None;
    let mut prev_time: Option<&str> = None;
    for m in list {
        if m.channel != ch {
            continue;
        }
        if echo && !m.is_friend && !m.is_mine {
            continue;
        }
        if !q.is_empty()
            && !m.body.to_ascii_lowercase().contains(&q)
            && !m.author.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        let grouped = prev_author.is_some_and(|pa| pa == m.author)
            && prev_time.is_some_and(|pt| pt == m.time);
        prev_author = Some(&m.author);
        prev_time = Some(&m.time);
        out.push(GroupedChatMsg {
            msg: m.clone(),
            grouped,
        });
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchEntry {
    pub hub: String,
    pub channel: String,
    pub subtitle: String,
    pub icon: String,
    pub scope: String,
}

#[derive(Clone, Debug)]
pub struct ChannelMeta {
    pub channel_id: String,
    pub slug: String,
    pub niche_id: String,
    pub ch_type: String,
    pub workflow_id: Option<String>,
    pub icon: String,
    pub chat_id: Option<String>,
    pub is_dm: bool,
    pub accent_color: Option<String>,
    pub accent_default: Option<String>,
}

/// Returns the effective channel accent hex (`accent_color` override if set, else bot `accent_default`),
/// matching `apps/tawks/src/lib/channel-accent.ts`.
pub fn channel_accent_for(hub: &str, channel: &str) -> Option<String> {
    let meta = lookup_channel_meta_in_hub(hub, channel).or_else(|| lookup_channel_meta(channel))?;
    meta.accent_color
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            meta.accent_default
                .as_deref()
                .filter(|s| !s.trim().is_empty())
        })
        .map(|s| s.trim().to_string())
}

static CHANNEL_META: OnceLock<Mutex<HashMap<String, ChannelMeta>>> = OnceLock::new();
static CHANNEL_META_BY_HUB: OnceLock<Mutex<HashMap<(String, String), ChannelMeta>>> =
    OnceLock::new();
static CURRENT_USER_CACHE: OnceLock<Mutex<Option<CurrentUser>>> = OnceLock::new();
static GROUP_COUNT_CACHE: OnceLock<Mutex<usize>> = OnceLock::new();
static FRIEND_USER_IDS_CACHE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

pub fn is_friend_user(user_id: &str) -> bool {
    if user_id.is_empty() {
        return false;
    }
    FRIEND_USER_IDS_CACHE
        .get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .map(|s| s.contains(user_id))
        .unwrap_or(false)
}

pub fn lobby_name_for_user(user_id: &str) -> String {
    if user_id.is_empty() {
        return String::new();
    }
    let snap = lobby_rtc::snapshot();
    if !snap.joined_lobby_id.is_empty() && snap.participants.iter().any(|p| p.id == user_id) {
        return snap.joined_lobby_name;
    }
    for lb in &snap.active_lobbies {
        if lb.roster.iter().any(|p| p.id == user_id) {
            return lb.name.clone();
        }
    }
    String::new()
}

static PROFILE_TARGET_USER: OnceLock<Mutex<String>> = OnceLock::new();
static PROFILE_NAV_REV: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static KEEPSAKE_TARGET_ID: OnceLock<Mutex<String>> = OnceLock::new();
static SIM_TARGET_CODE: OnceLock<Mutex<String>> = OnceLock::new();
static PENDING_SETTINGS_PANEL: OnceLock<Mutex<Option<String>>> = OnceLock::new();

thread_local! {
    static BUILTIN_WF_NAV_SIG: std::cell::RefCell<Option<forma_core::Signal<u64>>> = const { std::cell::RefCell::new(None) };
    static PROFILE_NAV_CB: std::cell::RefCell<Option<std::rc::Rc<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
}

pub fn register_builtin_wf_nav_signal(sig: forma_core::Signal<u64>) {
    BUILTIN_WF_NAV_SIG.with(|s| *s.borrow_mut() = Some(sig));
    forma_core::on_cleanup(|| {
        BUILTIN_WF_NAV_SIG.with(|s| *s.borrow_mut() = None);
    });
}

pub fn register_profile_nav_cb(cb: impl Fn() + 'static) {
    PROFILE_NAV_CB.with(|s| *s.borrow_mut() = Some(std::rc::Rc::new(cb)));
    forma_core::on_cleanup(|| {
        PROFILE_NAV_CB.with(|s| *s.borrow_mut() = None);
    });
}

pub fn set_profile_target_user(username: &str) {
    if let Ok(mut g) = PROFILE_TARGET_USER.get_or_init(|| Mutex::new(String::new())).lock() {
        *g = username.trim().trim_start_matches('@').to_string();
    }
    let _ = PROFILE_NAV_REV.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    PROFILE_NAV_CB.with(|s| {
        if let Some(cb) = s.borrow().clone() {
            cb();
        }
    });
}

pub fn profile_target_user() -> String {
    PROFILE_TARGET_USER
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn set_keepsake_target_id(id: &str) {
    if let Ok(mut g) = KEEPSAKE_TARGET_ID.get_or_init(|| Mutex::new(String::new())).lock() {
        *g = id.trim().to_string();
    }
}

pub fn keepsake_target_id() -> String {
    KEEPSAKE_TARGET_ID
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn set_sim_target_code(code: &str) {
    if let Ok(mut g) = SIM_TARGET_CODE.get_or_init(|| Mutex::new(String::new())).lock() {
        *g = code.trim().to_string();
    }
}

pub fn sim_target_code() -> String {
    SIM_TARGET_CODE
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn take_pending_settings_panel() -> Option<String> {
    PENDING_SETTINGS_PANEL
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|mut g| g.take())
}

pub fn set_pending_settings_panel(panel: &str) {
    if let Ok(mut g) = PENDING_SETTINGS_PANEL.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(panel.to_string());
    }
}

/// Only allow safe `http://` or `https://` URLs with no control chars or quotes.
pub(crate) fn sanitize_external_url(url: &str) -> Option<&str> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return None;
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || matches!(c, '"' | '\'' | '`' | '<' | '>'))
    {
        return None;
    }
    Some(trimmed)
}

#[cfg(test)]
static TEST_EXTERNAL_URLS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
#[cfg(test)]
static TEST_UNRESOLVED_HREFS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

#[cfg(test)]
pub fn record_test_external_url(url: &str) {
    if let Ok(mut g) = TEST_EXTERNAL_URLS.get_or_init(|| Mutex::new(Vec::new())).lock() {
        g.push(url.to_string());
    }
}

#[cfg(test)]
pub fn take_test_external_urls() -> Vec<String> {
    TEST_EXTERNAL_URLS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default()
}

#[cfg(test)]
pub fn take_test_unresolved_hrefs() -> Vec<String> {
    TEST_UNRESOLVED_HREFS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|mut g| std::mem::take(&mut *g))
        .unwrap_or_default()
}

pub fn open_external_url(url: &str) {
    let Some(safe) = sanitize_external_url(url) else {
        return;
    };
    #[cfg(test)]
    {
        record_test_external_url(safe);
        return;
    }
    #[cfg(not(test))]
    let _ = open::that_detached(safe);
}

pub fn open_direct_dm_for_user(user_id: &str, display_name: &str) {
    if user_id.is_empty() || stack::is_guest_session() {
        return;
    }
    if let Some(fg) = stack::open_direct_dm(user_id) {
        let fg_id = fg
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let chat_id = fg
            .get("chat_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let me = seed_current_user();
        let av = shell_data::resolve_avatar_url_for_user(None, user_id, display_name);
        if let Ok(mut g) = DM_BANNER_CACHE
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
        {
            let info = DmBannerInfo {
                is_dm: true,
                is_group: false,
                group_id: fg_id.clone(),
                user_id: user_id.to_string(),
                display_name: display_name.to_string(),
                avatar_url: av.clone(),
                avatar_url_2: String::new(),
                member_count: 2,
                members: vec![
                    DmMemberBadge {
                        id: me.id.clone(),
                        name: me.display_name.clone(),
                        avatar_url: me.avatar_url.clone(),
                        role: "You".into(),
                    },
                    DmMemberBadge {
                        id: user_id.to_string(),
                        name: display_name.to_string(),
                        avatar_url: av,
                        role: "Member".into(),
                    },
                ],
                bio: "Direct conversation on Tawks".into(),
            };
            g.insert(display_name.to_string(), info);
        }
        if !chat_id.is_empty() {
            register_channel_meta(
                display_name.to_string(),
                ChannelMeta {
                    channel_id: fg_id,
                    niche_id: "dm".into(),
                    slug: display_name.to_string(),
                    ch_type: "chat".into(),
                    workflow_id: None,
                    icon: "message-circle".into(),
                    chat_id: Some(chat_id),
                    is_dm: true,
                    accent_color: None,
                    accent_default: None,
                },
            );
        }
    }
}

/// Ensure the user's server-synced self-DM ("Notes") is registered under `("notes", "Notes")`
/// so clicking Notes opens a real synced chat (web parity: `social.svelte.ts:openNotes`).
pub fn ensure_notes_self_dm() -> bool {
    if stack::is_guest_session() || !stack::is_live_api() {
        return false;
    }
    if lookup_channel_meta_in_hub("notes", "Notes")
        .and_then(|m| m.chat_id)
        .is_some()
    {
        return true;
    }
    let me = seed_current_user();
    if me.id.is_empty() {
        return false;
    }
    if let Some(fg) = stack::open_direct_dm(&me.id) {
        let fg_id = fg
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let chat_id = fg
            .get("chat_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if !chat_id.is_empty() {
            register_channel_meta(
                "Notes".to_string(),
                ChannelMeta {
                    channel_id: fg_id.clone(),
                    niche_id: "notes".into(),
                    slug: "notes".into(),
                    ch_type: "chat".into(),
                    workflow_id: None,
                    icon: "notebook-pen".into(),
                    chat_id: Some(chat_id),
                    is_dm: true,
                    accent_color: None,
                    accent_default: None,
                },
            );
            if let Ok(mut g) = DM_BANNER_CACHE
                .get_or_init(|| Mutex::new(HashMap::new()))
                .lock()
            {
                g.insert(
                    "Notes".to_string(),
                    DmBannerInfo {
                        is_dm: true,
                        is_group: false,
                        group_id: fg_id,
                        user_id: me.id.clone(),
                        display_name: "Notes".into(),
                        avatar_url: me.avatar_url.clone(),
                        avatar_url_2: String::new(),
                        member_count: 1,
                        members: vec![DmMemberBadge {
                            id: me.id,
                            name: me.display_name,
                            avatar_url: me.avatar_url,
                            role: "You".into(),
                        }],
                        bio: "Private space for links, notes, and files synced across devices.".into(),
                    },
                );
            }
            return true;
        }
    }
    false
}

/// Start a real direct voice call with a user (`friend_group_direct` -> join `call:{group_id}`).
pub fn start_direct_call_with_user(user_id: &str, display_name: &str) {
    if stack::is_guest_session() {
        tawks_runtime::toast_info("Sign in to start a call.");
        return;
    }
    if !user_id.is_empty() {
        if let Some(fg) = stack::open_direct_dm(user_id) {
            if let Some(fg_id) = fg.get("id").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                let call_id = format!("call:{fg_id}");
                lobby_rtc::join_lobby(&call_id, display_name);
                return;
            }
        }
    }
    lobby_rtc::start_call(display_name);
}

/// Start or join a friend group / DM call (`call:{group_id}`).
pub fn start_group_call(group_id: &str, group_name: &str) {
    if stack::is_guest_session() {
        tawks_runtime::toast_info("Sign in to join calls.");
        return;
    }
    if !group_id.is_empty() {
        let call_id = if group_id.starts_with("call:") {
            group_id.to_string()
        } else {
            format!("call:{group_id}")
        };
        lobby_rtc::join_lobby(&call_id, group_name);
    } else {
        lobby_rtc::start_call(group_name);
    }
}

pub fn invalidate_session_caches() {
    if let Ok(mut g) = CURRENT_USER_CACHE.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
    if let Ok(mut g) = CHANNEL_META.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        g.clear();
    }
    if let Ok(mut g) = CHANNEL_META_BY_HUB.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        g.clear();
    }
    if let Ok(mut g) = DM_BANNER_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        g.clear();
    }
    if let Ok(mut g) = FRIEND_GROUPS_CACHE.get_or_init(|| Mutex::new(Vec::new())).lock() {
        g.clear();
    }
    if let Ok(mut g) = FRIEND_USER_IDS_CACHE.get_or_init(|| Mutex::new(HashSet::new())).lock() {
        g.clear();
    }
    if let Ok(mut g) = GROUP_COUNT_CACHE.get_or_init(|| Mutex::new(0)).lock() {
        *g = 0;
    }
    shell_data::clear_profile_card_cache();
    shell_data::clear_cosmetics_loadout_cache();
}

fn register_channel_meta(name: String, meta: ChannelMeta) {
    let by_hub = CHANNEL_META_BY_HUB.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = by_hub.lock() {
        guard.insert((meta.niche_id.clone(), name.clone()), meta.clone());
    }
    let lock = CHANNEL_META.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = lock.lock() {
        guard.insert(name, meta);
    }
}

pub fn lookup_channel_meta(name: &str) -> Option<ChannelMeta> {
    let lock = CHANNEL_META.get_or_init(|| Mutex::new(HashMap::new()));
    lock.lock().ok()?.get(name).cloned()
}

pub fn lookup_channel_meta_in_hub(hub: &str, name: &str) -> Option<ChannelMeta> {
    if !hub.is_empty() {
        let by_hub = CHANNEL_META_BY_HUB.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(guard) = by_hub.lock() {
            if let Some(m) = guard.get(&(hub.to_string(), name.to_string())) {
                return Some(m.clone());
            }
        }
    }
    lookup_channel_meta(name)
}

pub fn is_arcade_channel(hub: &str, channel: &str) -> bool {
    if let Some(meta) = lookup_channel_meta_in_hub(hub, channel) {
        if meta.ch_type == "game" {
            return true;
        }
    }
    matches!(
        channel,
        "Skyline" | "Drift" | "Gale" | "Lantern" | "Observatory" | "Foundry"
    )
}

/// Resolve an in-app Tawks href like `/niche/hockey/pickem`, `/store`, `/medals`, `/trophies`,
/// `/keepsakes`, `/keepsake/<id>`, `/u/<name>`, `/lobby/<id>`, `/groups/<id>`, `/settings/<panel>`,
/// `/contracts`, `/reports`, `/team`, `/encore/reports`, `/sim/<code>` to `(hub, channel_name)`.
/// (3D Rooms `/u/<name>/room` and `/groups/<id>/clubhouse` are intentionally dropped -> redirect to profile/group.)
pub fn resolve_href_to_channel(href: &str) -> Option<(String, String)> {
    let trimmed = href.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        // Handle absolute tawks.app URLs by stripping origin, otherwise open in system browser
        if let Some(rest) = trimmed
            .strip_prefix("https://tawks.app")
            .or_else(|| trimmed.strip_prefix("http://tawks.app"))
        {
            return resolve_href_to_channel(rest);
        }
        open_external_url(trimmed);
        return None;
    }
    let resolved = resolve_href_to_channel_inner(trimmed);
    #[cfg(test)]
    if resolved.is_none() && !trimmed.is_empty() {
        if let Ok(mut g) = TEST_UNRESOLVED_HREFS.get_or_init(|| Mutex::new(Vec::new())).lock() {
            g.push(href.to_string());
        }
    }
    resolved
}

fn resolve_href_to_channel_inner(trimmed: &str) -> Option<(String, String)> {
    let path = trimmed.split(&['?', '#'][..]).next().unwrap_or(trimmed).trim();
    match path {
        "/store" => return Some(("app".into(), "Store".into())),
        "/customize" => return Some(("app".into(), "Customize".into())),
        "/profile" => return Some(("app".into(), "Profile".into())),
        "/medals" | "/milestones" => return Some(("app".into(), "Medals".into())),
        "/trophies" => return Some(("app".into(), "Trophies".into())),
        "/keepsakes" => return Some(("app".into(), "Keepsakes".into())),
        "/schedule" => return Some(("app".into(), "Schedule".into())),
        "/requests" => return Some(("app".into(), "Requests".into())),
        "/builder" => return Some(("app".into(), "Builder".into())),
        "/notes" | "/dms" => return Some(("notes".into(), "Notes".into())),
        "/voice" => return Some(("voice".into(), "Voice".into())),
        "/contracts" => {
            set_pending_settings_panel("contracts");
            return Some(("__settings__".into(), "contracts".into()));
        }
        "/reports" => {
            set_pending_settings_panel("reports");
            return Some(("__settings__".into(), "reports".into()));
        }
        "/team" => {
            set_pending_settings_panel("team");
            return Some(("__settings__".into(), "team".into()));
        }
        "/encore/reports" => {
            set_pending_settings_panel("encore-reports");
            return Some(("__settings__".into(), "encore-reports".into()));
        }
        "/privacy" => {
            set_pending_builtin_workflow_id("wf-policy-privacy-");
            return Some(("app".into(), "BuiltinWf".into()));
        }
        "/encore-uploads" => {
            set_pending_builtin_workflow_id("wf-policy-encore-uploads-");
            return Some(("app".into(), "BuiltinWf".into()));
        }
        "/tickets/return" => {
            set_pending_builtin_workflow_id("wf-tickets-return-");
            return Some(("app".into(), "BuiltinWf".into()));
        }
        _ => {}
    }
    if let Some(kid) = path.strip_prefix("/keepsake/") {
        let id = kid.trim_matches('/');
        if !id.is_empty() {
            set_pending_builtin_workflow_id("wf-keepsake-detail-");
            set_pending_builtin_workflow_input(serde_json::json!({ "id": id }));
            return Some(("app".into(), "BuiltinWf".into()));
        }
    }
    if let Some(code) = path.strip_prefix("/nhl/link/") {
        let c = code.trim_matches('/');
        if !c.is_empty() {
            set_pending_builtin_workflow_id("wf-nhl-link-");
            set_pending_builtin_workflow_input(serde_json::json!({ "code": c }));
            return Some(("app".into(), "BuiltinWf".into()));
        }
    }
    if let Some(code) = path.strip_prefix("/accept-invite/") {
        let c = code.trim_matches('/');
        if !c.is_empty() {
            set_pending_builtin_workflow_id("wf-accept-invite-");
            set_pending_builtin_workflow_input(serde_json::json!({ "code": c }));
            return Some(("app".into(), "BuiltinWf".into()));
        }
    }
    if let Some(panel) = path.strip_prefix("/settings") {
        let p = panel.trim_start_matches('/');
        let resolved = match p {
            "" | "security" | "data" => "account",
            "friend-groups" => "privacy",
            "milestones" => return Some(("app".into(), "Medals".into())),
            other => other,
        };
        set_pending_settings_panel(resolved);
        return Some(("__settings__".into(), resolved.to_string()));
    }
    if path.starts_with("/store/") {
        return Some(("app".into(), "Store".into()));
    }
    if let Some(ks_id) = path.strip_prefix("/keepsake/") {
        let id = ks_id.split('/').next().unwrap_or("").trim();
        if !id.is_empty() {
            set_keepsake_target_id(id);
            return Some(("app".into(), "Keepsake".into()));
        }
    }
    if let Some(uname_rest) = path.strip_prefix("/u/") {
        let mut uparts = uname_rest.split('/').filter(|s| !s.is_empty());
        let uname = uparts.next().unwrap_or("").trim();
        let sub = uparts.next();
        let other = uparts.next();
        if !uname.is_empty() {
            if sub == Some("vs") {
                if let Some(other_name) = other.filter(|s| !s.is_empty()) {
                    set_pending_builtin_workflow_input(serde_json::json!({
                        "user_id": uname,
                        "other_id": other_name,
                    }));
                    return Some(("app".into(), "HeadToHead".into()));
                }
            }
            // Drop `/u/<name>/room` cleanly -> open `/u/<name>` profile page
            if stack::is_live_api() {
                set_pending_builtin_workflow_id("wf-profile-");
                set_pending_builtin_workflow_input(serde_json::json!({ "key": uname }));
                return Some(("app".into(), "BuiltinWf".into()));
            }
            set_profile_target_user(uname);
            return Some(("app".into(), "Profile".into()));
        }
    }
    if let Some(lobby_rest) = path.strip_prefix("/lobby/") {
        let lid = lobby_rest.split('/').next().unwrap_or("").trim();
        if !lid.is_empty() {
            lobby_rtc::set_viewing_lobby(lid, "Lobby");
            return Some(("voice".into(), "Voice".into()));
        }
    }
    if let Some(sim_rest) = path.strip_prefix("/sim/") {
        let code = sim_rest.split('/').next().unwrap_or("").trim();
        if !code.is_empty() {
            if stack::is_live_api() {
                set_pending_builtin_workflow_id("wf-sim-watch-");
                set_pending_builtin_workflow_input(serde_json::json!({ "code": code }));
                return Some(("app".into(), "BuiltinWf".into()));
            }
            set_sim_target_code(code);
            return Some(("app".into(), "Sim".into()));
        }
    }
    if let Some(grp_rest) = path.strip_prefix("/groups/") {
        // Drop `/groups/<slug>/clubhouse` cleanly -> open group chat
        let mut gparts = grp_rest.split('/').filter(|s| !s.is_empty());
        let gid = gparts.next().unwrap_or("").trim();
        let sub = gparts.next();
        let wants_chat = trimmed.contains("tab=chat") || sub == Some("clubhouse");
        if !gid.is_empty() && !wants_chat && stack::is_live_api() {
            set_pending_builtin_workflow_id("wf-group-home-");
            set_pending_builtin_workflow_input(serde_json::json!({ "key": gid, "tab": "home" }));
            return Some(("app".into(), "BuiltinWf".into()));
        }
        if !gid.is_empty() {
            if let Ok(cache) = DM_BANNER_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock() {
                for (k, info) in cache.iter() {
                    if info.group_id == gid || k.eq_ignore_ascii_case(gid) {
                        return Some(("dm".into(), k.clone()));
                    }
                }
            }
        }
    }
    if let Some(chat_rest) = path.strip_prefix("/chat/") {
        let cid = chat_rest.split('/').next().unwrap_or("").trim();
        if !cid.is_empty() {
            let by_hub = CHANNEL_META_BY_HUB.get_or_init(|| Mutex::new(HashMap::new()));
            if let Ok(guard) = by_hub.lock() {
                for ((hub_k, name), meta) in guard.iter() {
                    if meta.chat_id.as_deref() == Some(cid) || meta.channel_id == cid {
                        return Some((hub_k.clone(), name.clone()));
                    }
                }
            }
        }
    }
    let rest = path.strip_prefix("/niche/")?;
    let mut parts = rest.split('/').filter(|s| !s.is_empty());
    let niche_slug = parts.next()?;
    let ch_slug = parts.next()?;
    let third = parts.next();
    if third == Some("pages") && parts.next().is_none() {
        set_pending_builtin_workflow_id("wf-channel-pages-");
        set_pending_builtin_workflow_input(serde_json::json!({
            "niche_slug": niche_slug,
            "channel_slug": ch_slug,
        }));
        return Some(("app".into(), "BuiltinWf".into()));
    }
    if third == Some("files") {
        if let Some(file_id) = parts.next() {
            set_pending_builtin_workflow_id("wf-channel-file-detail-");
            set_pending_builtin_workflow_input(serde_json::json!({
                "file_id": file_id,
                "niche_slug": niche_slug,
                "channel_slug": ch_slug,
            }));
            return Some(("app".into(), "BuiltinWf".into()));
        }
        set_pending_builtin_workflow_id("wf-channel-files-");
        set_pending_builtin_workflow_input(serde_json::json!({
            "niche_slug": niche_slug,
            "channel_slug": ch_slug,
        }));
        return Some(("app".into(), "BuiltinWf".into()));
    }

    let by_hub = CHANNEL_META_BY_HUB.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = by_hub.lock() {
        for ((hub_k, name), meta) in guard.iter() {
            if hub_k.eq_ignore_ascii_case(niche_slug)
                && (meta.slug.eq_ignore_ascii_case(ch_slug)
                    || name.eq_ignore_ascii_case(ch_slug)
                    || meta.channel_id.ends_with(&format!("-{ch_slug}")))
            {
                return Some((meta.niche_id.clone(), name.clone()));
            }
        }
    }
    None
}

static PENDING_BUILTIN_WORKFLOW_ID: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static PENDING_BUILTIN_WORKFLOW_INPUT: OnceLock<Mutex<Option<serde_json::Value>>> = OnceLock::new();

pub fn set_pending_builtin_workflow_id(wf_id: &str) {
    if let Ok(mut g) = PENDING_BUILTIN_WORKFLOW_ID.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(wf_id.to_string());
    }
    BUILTIN_WF_NAV_SIG.with(|s| {
        if let Some(sig) = *s.borrow() {
            sig.update(|v| *v = v.wrapping_add(1));
        }
    });
}

pub fn peek_pending_builtin_workflow_id() -> String {
    PENDING_BUILTIN_WORKFLOW_ID
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .unwrap_or_else(|| "wf-schedule-".to_string())
}

pub fn set_pending_builtin_workflow_input(input: serde_json::Value) {
    if let Ok(mut g) = PENDING_BUILTIN_WORKFLOW_INPUT.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(input);
    }
}

pub fn take_pending_builtin_workflow_input() -> Option<serde_json::Value> {
    PENDING_BUILTIN_WORKFLOW_INPUT
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|mut g| g.take())
}

pub fn format_commas(n: i64) -> String {
    let neg = n < 0;
    let digits: Vec<char> = n.abs().to_string().chars().collect();
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    for (i, ch) in digits.iter().enumerate() {
        let rem = digits.len() - i;
        if i > 0 && rem % 3 == 0 {
            out.push(',');
        }
        out.push(*ch);
    }
    out
}

pub fn rank_tier_label(rank: i64) -> &'static str {
    if rank < 10 {
        "Rookie"
    } else if rank < 20 {
        "Regular"
    } else if rank < 30 {
        "Veteran"
    } else if rank < 40 {
        "Elite"
    } else {
        "Legend"
    }
}

fn rank_step(rank: i64) -> i64 {
    let n = (rank - 1).max(0);
    100 + 40 * n + 5 * n * n
}

fn rank_threshold(rank: i64) -> i64 {
    let mut total = 0i64;
    for r in 1..rank.max(1) {
        total += rank_step(r);
    }
    total
}

pub fn rank_for_xp(xp: i64) -> i64 {
    let mut rank = 1i64;
    while rank < 200 && xp >= rank_threshold(rank + 1) {
        rank += 1;
    }
    rank
}

pub fn rank_progress_label(xp: i64) -> String {
    let rank = rank_for_xp(xp);
    if rank >= 200 {
        return "Top rank".into();
    }
    let floor = rank_threshold(rank);
    let span = (rank_threshold(rank + 1) - floor).max(1);
    let into = (xp - floor).max(0);
    format!(
        "{} / {} XP to rank {}",
        format_commas(into),
        format_commas(span),
        rank + 1
    )
}

pub fn seed_current_user() -> CurrentUser {
    let lock = CURRENT_USER_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = lock.lock() {
        if let Some(cached) = guard.as_ref() {
            return cached.clone();
        }
    }
    let resolved = (|| {
            if let Some(whoami) = stack::fetch_whoami() {
                if let Some(u) = whoami.get("user") {
                    let id = u
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("USR-dazed")
                        .to_string();
                    let username = u
                        .get("username")
                        .and_then(|v| v.as_str())
                        .unwrap_or("dazed")
                        .to_string();
                    let display_name = u
                        .get("display_name")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&username)
                        .to_string();
                    let avatar_url = shell_data::resolve_avatar_url_for_user(
                        u.get("avatar_url")
                            .or_else(|| u.get("avatar"))
                            .and_then(|v| v.as_str()),
                        &id,
                        &username,
                    );
                    let (rank, xp, tickets, rank_label) = if let Some(wval) = stack::fetch_store_wallet() {
                        let w: tawks_runtime::Wallet = serde_json::from_value(wval).unwrap_or_default();
                        let r = w.rank.max(1);
                        let x = w.score.max(0);
                        let t = w.tickets.max(0) as u32;
                        (r, x, t, format!("Rank {} · {} XP", r, format_commas(x)))
                    } else {
                        let ux = u
                            .get("xp")
                            .or_else(|| u.get("db_score"))
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0);
                        (1, ux, 0, format!("Guest · {} XP", format_commas(ux)))
                    };
                    return CurrentUser {
                        id,
                        username,
                        display_name,
                        avatar_url,
                        rank,
                        xp,
                        tickets,
                        rank_label,
                    };
                }
            }
            CurrentUser {
                id: "USR-dazed".into(),
                username: "dazed".into(),
                display_name: "dazed".into(),
                avatar_url: "avatar://dazed".into(),
                rank: 10,
                xp: 3539,
                tickets: 1250,
                rank_label: "Rank 10 · 3,539 XP".into(),
            }
    })();
    if let Ok(mut guard) = lock.lock() {
        *guard = Some(resolved.clone());
    }
    resolved
}

pub fn current_username() -> String {
    seed_current_user().display_name
}

fn hub_icon_for(slug: &str) -> &'static str {
    match slug {
        "hockey" => "swords",
        "news" => "newspaper",
        "tawks" => "sparkles",
        "football" => "trophy",
        "kta" => "book-open",
        "cooking" => "utensils",
        "dev" => "code",
        "pirate" => "skull",
        _ => "compass",
    }
}

fn channel_icon_for(name: &str, ch_type: &str, wf_id: &str, db_icon: Option<&str>) -> String {
    if let Some(ico) = db_icon.filter(|s| !s.trim().is_empty()) {
        return ico.to_string();
    }
    match name {
        "Tonight" | "Scoreboard" | "This Week" => "zap",
        "Standings" => "list-ordered",
        "News" | "All news" | "Top stories" => "newspaper",
        "Fantasy Line Change" | "Leaderboard" | "Sports" => "trophy",
        "Pick'em" | "Picks" => "badge-check",
        "Lineup" => "users",
        "Survivor" => "flame",
        "Me" => "user",
        "Changelog" => "megaphone",
        "Play Snowdrift" => "snowflake",
        "Linkup" => "puzzle",
        "Earworm" => "music",
        "Dots" => "grid-3x3",
        "Wordwheel" => "circle-dot",
        "Snakebite" => "bug",
        "Railyard" => "train-front",
        "Trivia" => "lightbulb",
        "Skyline" => "building",
        "Drift" => "wind",
        "Gale" => "wind",
        "Lantern" => "flame",
        "Observatory" => "telescope",
        "Foundry" => "factory",
        "Plan the week" => "utensils",
        "Watch Party" | "Sports & Live TV" => "tv",
        "About" | "Start here" => "info",
        "Retirement" => "chart-line",
        "I Like Cereal" => "download",
        _ if ch_type == "chat" && wf_id.contains("team_hub") => "users",
        _ if ch_type == "chat" => "hash",
        _ if ch_type == "multi_media" => "volume-2",
        _ if ch_type == "feed" => "newspaper",
        _ if ch_type == "post" => "file-text",
        _ if ch_type == "game" => "gamepad-2",
        _ => "sparkles",
    }
    .into()
}

fn niche_sort_rank(slug: &str) -> usize {
    match slug {
        "tawks" => 1,
        "hockey" => 2,
        "football" => 3,
        "cooking" => 4,
        "news" => 5,
        "kta" => 6,
        "dev" => 7,
        _ => 8,
    }
}

fn resolve_hub_logo(slug: &str, raw: Option<&str>) -> String {
    if let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) {
        if s.starts_with("http://") || s.starts_with("https://") {
            return s.to_string();
        }
        if s.starts_with('/') {
            return format!("https://tawks.app{s}");
        }
        return format!("https://cdn.tawks.app/{s}");
    }
    if slug == "tawks" {
        return "https://tawks.app/favicon2.png".into();
    }
    String::new()
}

/// Extracts all followed channel IDs from a `follow_list_for_niche` response.
/// Supports both the canonical `Vec<CategoryResource>` JSON array and `{ edges: [{ node }] }`.
pub fn extract_followed_channel_ids(val: &serde_json::Value) -> HashSet<String> {
    let mut ids = HashSet::new();
    let cats: Vec<&serde_json::Value> = if let Some(arr) = val.as_array() {
        arr.iter().collect()
    } else if let Some(edges) = val.get("edges").and_then(|v| v.as_array()) {
        edges.iter().filter_map(|e| e.get("node")).collect()
    } else {
        Vec::new()
    };
    for cat in cats {
        if let Some(chs) = cat.get("channels").and_then(|v| v.as_array()) {
            for ch in chs {
                if let Some(id) = ch.get("id").and_then(|v| v.as_str()) {
                    if !id.is_empty() {
                        ids.insert(id.to_string());
                    }
                }
            }
        }
    }
    ids
}

/// Extracts welcome-flair-tagged channel IDs from `flair_welcome_info` (hidden for guests).
pub fn extract_welcome_tagged_channel_ids(val: &serde_json::Value) -> HashSet<String> {
    let mut ids = HashSet::new();
    if let Some(chs) = val.get("channels").and_then(|v| v.as_array()) {
        for ch in chs {
            let has_flair = ch
                .get("flair_id")
                .map(|v| !v.is_null() && v.as_str().map_or(true, |s| !s.is_empty()))
                .unwrap_or(false);
            if has_flair {
                if let Some(id) = ch.get("id").and_then(|v| v.as_str()) {
                    if !id.is_empty() {
                        ids.insert(id.to_string());
                    }
                }
            }
        }
    }
    ids
}

#[derive(Clone, Debug, PartialEq)]
pub struct BrowseChannelItem {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub followed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BrowseChannelGroup {
    pub title: String,
    pub divider_top: bool,
    pub channels: Vec<BrowseChannelItem>,
}

fn is_removed_hub(slug: &str) -> bool {
    slug.eq_ignore_ascii_case("kta") || slug.eq_ignore_ascii_case("dev")
}

fn is_removed_channel(hub_slug: &str, ch_id: &str, ch_name: &str, ch_type: &str) -> bool {
    if is_removed_hub(hub_slug) {
        return true;
    }
    if matches!(
        ch_id,
        "tawks-skyline"
            | "tawks-drift"
            | "tawks-gale"
            | "tawks-lantern"
            | "tawks-observatory"
            | "tawks-foundry"
    ) {
        return true;
    }
    hub_slug.eq_ignore_ascii_case("tawks")
        && (ch_type == "game"
            || matches!(
                ch_name,
                "Skyline" | "Drift" | "Gale" | "Lantern" | "Observatory" | "Foundry"
            ))
        && ch_name != "Play Snowdrift"
}

/// Lists every listed channel in `hub_slug` grouped by category with Lucide icons and follow state,
/// matching `apps/tawks/src/lib/components/app-layout/sidebar/niche-section.svelte` inline browse mode.
pub fn browse_hub_groups_live(hub_slug: &str) -> Vec<BrowseChannelGroup> {
    let nid = niche_uuid_for_hub(hub_slug).unwrap_or_else(|| hub_slug.to_string());
    let Some(cat_resp) = stack::fetch_categories(&nid)
        .or_else(|| if hub_slug != nid { stack::fetch_categories(hub_slug) } else { None })
    else {
        return Vec::new();
    };
    let followed = if stack::is_guest_session() {
        HashSet::new()
    } else {
        stack::fetch_follow_list_for_niche(&nid)
            .or_else(|| {
                if hub_slug != nid {
                    stack::fetch_follow_list_for_niche(hub_slug)
                } else {
                    None
                }
            })
            .map(|v| extract_followed_channel_ids(&v))
            .unwrap_or_default()
    };
    let mut groups = Vec::new();
    if let Some(edges) = cat_resp.get("edges").and_then(|v| v.as_array()) {
        for edge in edges {
            let Some(node) = edge.get("node") else {
                continue;
            };
            let cat_name = node
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("CHANNELS")
                .to_uppercase();
            let mut items = Vec::new();
            if let Some(chs) = node.get("channels").and_then(|v| v.as_array()) {
                for ch in chs {
                    let listed = ch.get("listed").and_then(|v| v.as_bool()).unwrap_or(true);
                    let ch_type = ch.get("type").and_then(|v| v.as_str()).unwrap_or("chat");
                    if !listed || ch_type == "builder" {
                        continue;
                    }
                    let id = ch.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let name = ch.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    if id.is_empty() || name.is_empty() || is_removed_channel(hub_slug, &id, &name, ch_type) {
                        continue;
                    }
                    let ch_slug = ch.get("slug").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let wf_id = ch.get("workflow_id").and_then(|v| v.as_str()).map(|s| s.to_string());
                    let db_icon = ch.get("icon").and_then(|v| v.as_str());
                    let icon = channel_icon_for(&name, ch_type, wf_id.as_deref().unwrap_or(""), db_icon);
                    let chat_id = if ch_type == "chat" { Some(id.clone()) } else { None };
                    let accent_color = ch.get("accent_color").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                    let accent_default = ch.get("accent_default").and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
                    register_channel_meta(
                        name.clone(),
                        ChannelMeta {
                            channel_id: id.clone(),
                            slug: ch_slug,
                            niche_id: hub_slug.to_string(),
                            ch_type: ch_type.to_string(),
                            workflow_id: wf_id,
                            icon: icon.clone(),
                            chat_id,
                            is_dm: false,
                            accent_color,
                            accent_default,
                        },
                    );
                    items.push(BrowseChannelItem {
                        followed: followed.contains(&id),
                        id,
                        name,
                        icon,
                    });
                }
            }
            if !items.is_empty() {
                let divider_top = !groups.is_empty();
                groups.push(BrowseChannelGroup {
                    title: cat_name,
                    divider_top,
                    channels: items,
                });
            }
        }
    }
    groups
}

/// Fallback browse groups built from the hub's currently loaded sidebar groups (used when offline/in unit tests).
pub fn fallback_browse_groups_from_hub(hubs: &[HubDef], hub_slug: &str) -> Vec<BrowseChannelGroup> {
    let Some(h) = hubs.iter().find(|h| h.id == hub_slug) else {
        return Vec::new();
    };
    h.groups
        .iter()
        .enumerate()
        .map(|(i, g)| BrowseChannelGroup {
            title: g.title.clone(),
            divider_top: i > 0,
            channels: g
                .channels
                .iter()
                .map(|c| {
                    let cid = lookup_channel_meta_in_hub(hub_slug, &c.name)
                        .map(|m| m.channel_id)
                        .unwrap_or_else(|| c.name.clone());
                    BrowseChannelItem {
                        id: cid,
                        name: c.name.clone(),
                        icon: c.icon.clone(),
                        followed: true,
                    }
                })
                .collect(),
        })
        .collect()
}

/// Immediately updates a hub's visible sidebar `groups` from the inline browse channel list
/// so starring/unstarring reflects instantaneously (mirroring `niche-section.svelte:170-183`).
pub fn sync_hub_groups_from_browse(
    hubs: &mut [HubDef],
    hub_slug: &str,
    browse_groups: &[BrowseChannelGroup],
) {
    let Some(h) = hubs.iter_mut().find(|h| h.id == hub_slug) else {
        return;
    };
    let mut next_groups = Vec::new();
    for bg in browse_groups {
        let chs: Vec<ChannelDef> = bg
            .channels
            .iter()
            .filter(|c| c.followed)
            .map(|c| ChannelDef {
                name: c.name.clone(),
                icon: c.icon.clone(),
            })
            .collect();
        if !chs.is_empty() {
            let divider_top = !next_groups.is_empty();
            next_groups.push(ChannelGroup {
                title: bg.title.clone(),
                divider_top,
                channels: chs,
            });
        }
    }
    h.groups = next_groups;
    if hub_slug.eq_ignore_ascii_case("tawks") && std::env::var_os("FORMA_PARITY_PORT").is_none() {
        let has_sd = h
            .groups
            .iter()
            .any(|g| g.channels.iter().any(|c| c.name == "Play Snowdrift"));
        if !has_sd {
            let sd = ChannelDef {
                name: "Play Snowdrift".into(),
                icon: "snowflake".into(),
            };
            if let Some(games) = h.groups.iter_mut().find(|g| g.title.eq_ignore_ascii_case("GAMES")) {
                games.channels.insert(0, sd);
            } else {
                let divider_top = !h.groups.is_empty();
                h.groups.push(ChannelGroup {
                    title: "GAMES".into(),
                    divider_top,
                    channels: vec![sd],
                });
            }
        }
    }
}

/// Lists every listed channel in `hub_slug` alongside whether the signed-in user follows it,
/// matching `apps/tawks/src/lib/components/app-layout/channel-browser.svelte`.
pub fn list_all_hub_channels_live(hub_slug: &str) -> Vec<(String, String, String, bool)> {
    let nid = niche_uuid_for_hub(hub_slug).unwrap_or_else(|| hub_slug.to_string());
    let Some(cat_resp) = stack::fetch_categories(&nid)
        .or_else(|| if hub_slug != nid { stack::fetch_categories(hub_slug) } else { None })
    else {
        return Vec::new();
    };
    let followed = if stack::is_guest_session() {
        HashSet::new()
    } else {
        stack::fetch_follow_list_for_niche(&nid)
            .or_else(|| {
                if hub_slug != nid {
                    stack::fetch_follow_list_for_niche(hub_slug)
                } else {
                    None
                }
            })
            .map(|v| extract_followed_channel_ids(&v))
            .unwrap_or_default()
    };
    let mut out = Vec::new();
    if let Some(edges) = cat_resp.get("edges").and_then(|v| v.as_array()) {
        for edge in edges {
            let Some(node) = edge.get("node") else {
                continue;
            };
            let cat_name = node
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("CHANNELS")
                .to_uppercase();
            if let Some(chs) = node.get("channels").and_then(|v| v.as_array()) {
                for ch in chs {
                    let listed = ch.get("listed").and_then(|v| v.as_bool()).unwrap_or(true);
                    let ch_type = ch.get("type").and_then(|v| v.as_str()).unwrap_or("chat");
                    if !listed || ch_type == "builder" {
                        continue;
                    }
                    let id = ch.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    let name = ch.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    if !id.is_empty() && !name.is_empty() {
                        out.push((id.to_string(), name.to_string(), cat_name.clone(), followed.contains(id)));
                    }
                }
            }
        }
    }
    out
}

fn load_hubs_from_api() -> Option<Vec<HubDef>> {
    let mut niches: Vec<(String, String, String)> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    // Web parity (`sidebar.svelte:60-68`): signed-in users see ONLY their joined hubs (`whoami.niches`);
    // guests see public hubs from `niche_list` (signed-in users browse public hubs via Explore Hubs).
    let is_guest = stack::is_guest_session();
    if !is_guest {
        if let Some(whoami) = stack::fetch_whoami() {
            if let Some(arr) = whoami.get("niches").and_then(|v| v.as_array()) {
                for n in arr {
                    if let (Some(id), Some(slug)) = (
                        n.get("id").and_then(|v| v.as_str()),
                        n.get("slug").and_then(|v| v.as_str()),
                    ) {
                        if seen_ids.insert(id.to_string()) {
                            let logo = resolve_hub_logo(slug, n.get("logo_url").and_then(|v| v.as_str()));
                            niches.push((id.to_string(), slug.to_string(), logo));
                        }
                    }
                }
            }
        }
    }
    if is_guest || niches.is_empty() {
        if let Some(nl) = stack::fetch_niches() {
            if let Some(edges) = nl.get("edges").and_then(|v| v.as_array()) {
                for edge in edges {
                    if let Some(n) = edge.pointer("/node/niche") {
                        if let (Some(id), Some(slug)) = (
                            n.get("id").and_then(|v| v.as_str()),
                            n.get("slug").and_then(|v| v.as_str()),
                        ) {
                            if seen_ids.insert(id.to_string()) {
                                let logo = resolve_hub_logo(slug, n.get("logo_url").and_then(|v| v.as_str()));
                                niches.push((id.to_string(), slug.to_string(), logo));
                            }
                        }
                    }
                }
            }
        }
    }
    if niches.is_empty() {
        return None;
    }
    niches.sort_by(|a, b| niche_sort_rank(&a.1).cmp(&niche_sort_rank(&b.1)).then(a.1.cmp(&b.1)));

    let mut hubs = Vec::new();
    for (niche_id, slug, logo_url) in niches {
        if is_removed_hub(&slug) {
            continue;
        }
        sidebar_layout::register_hub_uuid(&slug, &niche_id);
        let Some(cat_resp) = stack::fetch_categories(&niche_id) else {
            continue;
        };
        let Some(edges) = cat_resp.get("edges").and_then(|v| v.as_array()) else {
            continue;
        };
        // Web parity (`niche-section.svelte:103-143`):
        // - Signed-in users see ONLY followed channels (`follow_list_for_niche`).
        // - Guests hide welcome-flair-tagged channels (`flair_welcome_info`).
        let followed_ids: Option<HashSet<String>> = if !is_guest {
            stack::fetch_follow_list_for_niche(&niche_id)
                .or_else(|| {
                    if slug != niche_id {
                        stack::fetch_follow_list_for_niche(&slug)
                    } else {
                        None
                    }
                })
                .map(|v| extract_followed_channel_ids(&v))
        } else {
            None
        };
        let guest_tagged_ids: HashSet<String> = if is_guest {
            stack::fetch_flair_welcome_info(&niche_id)
                .map(|v| extract_welcome_tagged_channel_ids(&v))
                .unwrap_or_default()
        } else {
            HashSet::new()
        };

        let mut groups = Vec::new();
        for edge in edges {
            let Some(node) = edge.get("node") else {
                continue;
            };
            let cat_name = node
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("CHANNELS")
                .to_uppercase();
            let Some(ch_arr) = node.get("channels").and_then(|v| v.as_array()) else {
                continue;
            };
            let mut ch_defs = Vec::new();
            for ch in ch_arr {
                let listed = ch.get("listed").and_then(|v| v.as_bool()).unwrap_or(true);
                let ch_type = ch.get("type").and_then(|v| v.as_str()).unwrap_or("chat");
                if ch_type == "builder" {
                    continue;
                }
                let ch_id = ch
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let ch_name = ch
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if ch_name.is_empty() || is_removed_channel(&slug, &ch_id, &ch_name, ch_type) {
                    continue;
                }
                let ch_slug = ch
                    .get("slug")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let wf_id = ch
                    .get("workflow_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let db_icon = ch.get("icon").and_then(|v| v.as_str());
                let icon = channel_icon_for(&ch_name, ch_type, wf_id.as_deref().unwrap_or(""), db_icon);
                let chat_id = if ch_type == "chat" {
                    Some(ch_id.clone())
                } else {
                    None
                };
                let accent_color = ch
                    .get("accent_color")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let accent_default = ch
                    .get("accent_default")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());

                // Always register channel metadata so deep links, Browse Channels, and Command
                // Palette can navigate to any channel even before it is followed.
                register_channel_meta(
                    ch_name.clone(),
                    ChannelMeta {
                        channel_id: ch_id.clone(),
                        slug: ch_slug,
                        niche_id: slug.clone(),
                        ch_type: ch_type.to_string(),
                        workflow_id: wf_id,
                        icon: icon.clone(),
                        chat_id,
                        is_dm: false,
                        accent_color,
                        accent_default,
                    },
                );

                let visible_in_sidebar = listed
                    && if is_guest {
                        !guest_tagged_ids.contains(&ch_id)
                    } else {
                        followed_ids
                            .as_ref()
                            .map_or(true, |set| set.contains(&ch_id))
                    };
                if visible_in_sidebar {
                    ch_defs.push(ChannelDef {
                        name: ch_name,
                        icon,
                    });
                }
            }
            if !ch_defs.is_empty() {
                let divider_top = !groups.is_empty();
                groups.push(ChannelGroup {
                    title: cat_name,
                    divider_top,
                    channels: ch_defs,
                });
            }
        }
        // Keep joined hubs visible even if 0 channels are currently followed (so user can browse & follow).
        if !groups.is_empty() || !is_guest {
            hubs.push(HubDef {
                id: slug.clone(),
                icon: hub_icon_for(&slug).into(),
                logo_url,
                show_actions: !stack::is_guest_session() || cfg!(test),
                groups,
            });
        }
    }

    if hubs.is_empty() {
        None
    } else {
        Some(hubs)
    }
}

fn ensure_play_snowdrift_channel(hubs: &mut Vec<HubDef>) {
    if std::env::var_os("FORMA_PARITY_PORT").is_some() {
        return;
    }
    register_channel_meta(
        "Play Snowdrift".into(),
        ChannelMeta {
            channel_id: "tawks-play-snowdrift".into(),
            niche_id: "tawks".into(),
            slug: "play-snowdrift".into(),
            ch_type: "game".into(),
            workflow_id: None,
            icon: "snowflake".into(),
            chat_id: None,
            is_dm: false,
            accent_color: None,
            accent_default: None,
        },
    );
    let ch = ChannelDef {
        name: "Play Snowdrift".into(),
        icon: "snowflake".into(),
    };
    if let Some(tawks) = hubs.iter_mut().find(|h| h.id.eq_ignore_ascii_case("tawks")) {
        let already = tawks.groups.iter().any(|g| {
            g.channels
                .iter()
                .any(|c| c.name.eq_ignore_ascii_case("Play Snowdrift"))
        });
        if already {
            return;
        }
        if let Some(games) = tawks
            .groups
            .iter_mut()
            .find(|g| g.title.eq_ignore_ascii_case("GAMES"))
        {
            games.channels.insert(0, ch);
        } else {
            tawks.groups.push(ChannelGroup {
                title: "GAMES".into(),
                divider_top: !tawks.groups.is_empty(),
                channels: vec![ch],
            });
        }
    } else {
        hubs.insert(
            0,
            HubDef {
                id: "tawks".into(),
                icon: "sparkles".into(),
                logo_url: String::new(),
                show_actions: false,
                groups: vec![ChannelGroup {
                    title: "GAMES".into(),
                    divider_top: false,
                    channels: vec![ch],
                }],
            },
        );
    }
}

pub fn seed_hubs() -> Vec<HubDef> {
    if let Some(mut live_hubs) = load_hubs_from_api() {
        ensure_play_snowdrift_channel(&mut live_hubs);
        sidebar_layout::apply_saved_hub_order(&mut live_hubs);
        return live_hubs;
    }
    if stack::is_live_api() && !cfg!(test) {
        let mut empty = Vec::new();
        ensure_play_snowdrift_channel(&mut empty);
        return empty;
    }
    if let Some(mut real_hubs) = load_hubs_from_postgres() {
        ensure_play_snowdrift_channel(&mut real_hubs);
        sidebar_layout::apply_saved_hub_order(&mut real_hubs);
        return real_hubs;
    }
    let ch = |name: &str, icon: &str| ChannelDef {
        name: name.into(),
        icon: icon.into(),
    };
    let mut fallback = vec![
        HubDef {
            id: "hockey".into(),
            icon: "swords".into(),
            logo_url: String::new(),
            show_actions: true,
            groups: vec![
                ChannelGroup {
                    title: "NHL".into(),
                    divider_top: false,
                    channels: vec![
                        ch("Scoreboard", "zap"),
                        ch("Standings", "list-ordered"),
                        ch("News", "newspaper"),
                    ],
                },
                ChannelGroup {
                    title: "GAMES".into(),
                    divider_top: true,
                    channels: vec![
                        ch("Fantasy Line Change", "trophy"),
                        ch("Pick'em", "badge-check"),
                    ],
                },
                ChannelGroup {
                    title: "TEAMS".into(),
                    divider_top: true,
                    channels: vec![
                        ch("New Jersey Devils", "users"),
                        ch("Anaheim Ducks", "users"),
                    ],
                },
            ],
        },
        HubDef {
            id: "football".into(),
            icon: "trophy".into(),
            logo_url: String::new(),
            show_actions: false,
            groups: vec![ChannelGroup {
                title: "NFL".into(),
                divider_top: false,
                channels: vec![
                    ch("Picks", "badge-check"),
                    ch("Lineup", "users"),
                    ch("Survivor", "flame"),
                    ch("Leaderboard", "trophy"),
                    ch("Me", "user"),
                    ch("Chat", "hash"),
                ],
            }],
        },
    ];
    ensure_play_snowdrift_channel(&mut fallback);
    fallback
}

fn load_hubs_from_postgres() -> Option<Vec<HubDef>> {
    #[derive(serde::Deserialize)]
    struct Row {
        id: String,
        niche: String,
        category: String,
        channel: String,
        ch_type: String,
        workflow_id: Option<String>,
        icon: Option<String>,
    }

    let db = stack::tawks_db_url();
    let sql_prod = r#"
        SELECT COALESCE(json_agg(row_to_json(t)), '[]'::json)::text FROM (
          SELECT c.id,
                 n.slug AS niche,
                 cat.name AS category,
                 c.name AS channel,
                 c.type::text AS ch_type,
                 c.workflow_id,
                 c.icon
          FROM channels c
          JOIN categories cat ON c.category_id = cat.id
          JOIN niches n ON cat.niche_id = n.id
          WHERE COALESCE(c.listed, true) = true
            AND c.type::text <> 'builder'
          ORDER BY
            CASE n.slug
              WHEN 'hockey' THEN 1
              WHEN 'news' THEN 2
              WHEN 'tawks' THEN 3
              WHEN 'football' THEN 4
              WHEN 'kta' THEN 5
              WHEN 'cooking' THEN 6
              ELSE 7
            END,
            cat.created_at,
            c.position,
            c.name
        ) t;
    "#;
    let raw = stack::psql_query(db, sql_prod)?;
    let rows: Vec<Row> = serde_json::from_str(raw.trim()).ok()?;
    if rows.is_empty() {
        return None;
    }

    let mut hubs: Vec<HubDef> = Vec::new();
    for r in rows {
        let hub = if let Some(existing) = hubs.iter_mut().find(|h| h.id == r.niche) {
            existing
        } else {
            hubs.push(HubDef {
                id: r.niche.clone(),
                icon: hub_icon_for(&r.niche).into(),
                logo_url: resolve_hub_logo(&r.niche, None),
                show_actions: r.niche == "hockey",
                groups: Vec::new(),
            });
            hubs.last_mut().unwrap()
        };

        let group_title = r.category.to_uppercase();
        let grp = if let Some(g) = hub.groups.iter_mut().find(|g| g.title == group_title) {
            g
        } else {
            let divider_top = !hub.groups.is_empty();
            hub.groups.push(ChannelGroup {
                title: group_title,
                divider_top,
                channels: Vec::new(),
            });
            hub.groups.last_mut().unwrap()
        };

        let wf = r.workflow_id.as_deref().unwrap_or("");
        let icon = channel_icon_for(&r.channel, &r.ch_type, wf, r.icon.as_deref());
        let chat_id = if r.ch_type == "chat" {
            Some(r.id.clone())
        } else {
            None
        };
        register_channel_meta(
            r.channel.clone(),
            ChannelMeta {
                channel_id: r.id,
                slug: r.channel.to_ascii_lowercase().replace(' ', "-"),
                niche_id: r.niche.clone(),
                ch_type: r.ch_type,
                workflow_id: r.workflow_id,
                icon: icon.clone(),
                chat_id,
                is_dm: false,
                accent_color: None,
                accent_default: None,
            },
        );
        grp.channels.push(ChannelDef {
            icon,
            name: r.channel,
        });
    }

    Some(hubs)
}

#[derive(Clone, Debug, PartialEq)]
pub struct DmMemberBadge {
    pub id: String,
    pub name: String,
    pub avatar_url: String,
    pub role: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DmBannerInfo {
    pub is_dm: bool,
    pub is_group: bool,
    pub group_id: String,
    pub user_id: String,
    pub display_name: String,
    pub avatar_url: String,
    pub avatar_url_2: String,
    pub member_count: usize,
    pub members: Vec<DmMemberBadge>,
    pub bio: String,
}

impl Default for DmBannerInfo {
    fn default() -> Self {
        Self {
            is_dm: false,
            is_group: false,
            group_id: String::new(),
            user_id: String::new(),
            display_name: String::new(),
            avatar_url: String::new(),
            avatar_url_2: String::new(),
            member_count: 0,
            members: Vec::new(),
            bio: String::new(),
        }
    }
}

static DM_BANNER_CACHE: OnceLock<Mutex<HashMap<String, DmBannerInfo>>> = OnceLock::new();
static FRIEND_GROUPS_CACHE: OnceLock<Mutex<Vec<FriendGroupOption>>> = OnceLock::new();

pub fn seed_friend_group_options() -> Vec<FriendGroupOption> {
    let cached = FRIEND_GROUPS_CACHE
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    if !cached.is_empty() {
        return cached;
    }
    if stack::is_live_api() {
        return Vec::new();
    }
    vec![
        FriendGroupOption {
            id: "fg-gnetix".into(),
            name: "gnetix".into(),
            member_count: 2,
            member_ids: vec!["USR-dazed".into(), "USR-gnetix".into()],
        },
        FriendGroupOption {
            id: "fg-oloalo".into(),
            name: "oloalo".into(),
            member_count: 4,
            member_ids: vec!["USR-dazed".into(), "USR-agagaiinz".into()],
        },
    ]
}

pub fn friend_group_filter_label(
    opts: &[FriendGroupOption],
    selected_ids: &[String],
    _fallback: &str,
) -> String {
    if selected_ids.is_empty() {
        return "All members".into();
    }
    if selected_ids.len() == 1 {
        if let Some(fg) = opts.iter().find(|g| g.id == selected_ids[0]) {
            return fg.name.clone();
        }
        return "All members".into();
    }
    format!("{} groups", selected_ids.len())
}

pub fn filter_userlist_groups(
    groups: &[UserGroup],
    opts: &[FriendGroupOption],
    selected_ids: &[String],
) -> Vec<UserGroup> {
    if selected_ids.is_empty() {
        return groups.to_vec();
    }
    let mut allowed: HashSet<&str> = HashSet::new();
    for fg in opts {
        if selected_ids.iter().any(|sid| sid == &fg.id) {
            for uid in &fg.member_ids {
                allowed.insert(uid.as_str());
            }
        }
    }
    let mut out = Vec::new();
    for g in groups {
        if g.title == "BOTS" {
            out.push(g.clone());
            continue;
        }
        let kept: Vec<UserEntry> = g
            .users
            .iter()
            .filter(|u| allowed.contains(u.id.as_str()))
            .cloned()
            .collect();
        if !kept.is_empty() {
            out.push(UserGroup {
                title: g.title.clone(),
                count_label: kept.len().to_string(),
                show_count: g.show_count,
                users: kept,
            });
        }
    }
    out
}

pub fn save_userlist_filter_live(active_hub: &str, selected_ids: &[String]) {
    if !stack::is_live_api() {
        return;
    }
    let hub = match active_hub {
        "" | "dm" | "app" | "notes" | "voice" => "tawks",
        "tawkathon" if lookup_niche_id_for_hub("tawkathon").is_none() => "tawks",
        other => other,
    };
    let niche_id = lookup_niche_id_for_hub(hub).unwrap_or_else(|| hub.to_string());
    let ids = selected_ids.to_vec();
    forma_core::spawn_bg(move || {
        stack::save_userlist_filter(&niche_id, &ids);
    });
}

fn lookup_niche_id_for_hub(hub: &str) -> Option<String> {
    if let Some(uuid) = sidebar_layout::hub_uuid_for_slug(hub) {
        return Some(uuid);
    }
    if let Some(meta) = lookup_channel_meta_in_hub(hub, "Chat")
        .or_else(|| lookup_channel_meta_in_hub(hub, "General"))
    {
        if !meta.niche_id.is_empty() && meta.niche_id != "dm" {
            return Some(meta.niche_id);
        }
    }
    None
}

pub fn niche_uuid_for_hub(hub: &str) -> Option<String> {
    lookup_niche_id_for_hub(hub)
}

pub fn create_friend_group_live(raw_name: &str) -> Result<String, String> {
    let name = raw_name.trim();
    if name.is_empty() {
        return Err("Enter a group name".into());
    }
    let short: String = name
        .split_whitespace()
        .next()
        .unwrap_or(name)
        .chars()
        .take(11)
        .collect();
    if stack::is_live_api() {
        let res = stack::create_friend_group(name)
            .ok_or_else(|| "Failed to create friend group".to_string())?;
        let created_name = res
            .get("name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(name);
        let s: String = created_name
            .split_whitespace()
            .next()
            .unwrap_or(created_name)
            .chars()
            .take(11)
            .collect();
        return Ok(s);
    }
    let me = seed_current_user();
    let fg_id = format!("fg-local-{}", short.to_ascii_lowercase());
    let av = shell_data::resolve_avatar_url_for_user(None, &fg_id, name);
    if let Ok(mut g) = DM_BANNER_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        let info = DmBannerInfo {
            is_dm: true,
            is_group: true,
            group_id: fg_id.clone(),
            user_id: me.id.clone(),
            display_name: name.to_string(),
            avatar_url: av,
            avatar_url_2: String::new(),
            member_count: 1,
            members: vec![DmMemberBadge {
                id: me.id.clone(),
                name: me.display_name.clone(),
                avatar_url: me.avatar_url.clone(),
                role: "Owner".into(),
            }],
            bio: "Friend group · 1 member".into(),
        };
        g.insert(short.clone(), info.clone());
        g.insert(name.to_string(), info);
    }
    if let Ok(mut fg) = FRIEND_GROUPS_CACHE
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
    {
        fg.push(FriendGroupOption {
            id: fg_id,
            name: name.to_string(),
            member_count: 1,
            member_ids: vec![me.id],
        });
        fg.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    }
    Ok(short)
}

pub fn lookup_dm_banner(active_hub: &str, channel: &str) -> DmBannerInfo {
    if active_hub != "dm" {
        return DmBannerInfo::default();
    }
    if let Ok(g) = DM_BANNER_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        if let Some(hit) = g.get(channel) {
            return hit.clone();
        }
    }
    let fallback_av = shell_data::resolve_avatar_url_for_user(None, "", channel);
    DmBannerInfo {
        is_dm: true,
        is_group: false,
        group_id: String::new(),
        user_id: channel.to_string(),
        display_name: channel.to_string(),
        avatar_url: fallback_av,
        avatar_url_2: String::new(),
        member_count: 2,
        members: Vec::new(),
        bio: "Tawks community member".into(),
    }
}

pub fn seed_dm_rail() -> Vec<RailItem> {
    if let Some(val) = stack::fetch_friend_groups() {
        if let Some(arr) = val.as_array() {
            let me = seed_current_user();
            let mut non_direct_count = 0usize;
            let mut items: Vec<(bool, String, String, String, String, usize, String)> = Vec::new();
            let mut fg_options: Vec<FriendGroupOption> = Vec::new();
            for fg in arr {
                let is_direct = fg
                    .get("is_direct")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if !is_direct {
                    non_direct_count += 1;
                }
                let chat_id = fg
                    .get("chat_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let fg_id = fg
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                // Collect all OTHER members (exact `dm-avatar.svelte` logic: 1 face for DM, 2 stacked + `+N` for groups!)
                let other_members: Vec<(String, String, Option<String>)> = fg
                    .get("members")
                    .and_then(|v| v.as_array())
                    .map(|ms| {
                        ms.iter()
                            .filter_map(|m| {
                                let u = m.get("user")?;
                                if u.get("id").and_then(|v| v.as_str()) == Some(me.id.as_str()) {
                                    return None;
                                }
                                let uid = u.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let uname = u
                                    .get("display_name")
                                    .or_else(|| u.get("username"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("DM")
                                    .to_string();
                                let av = u
                                    .get("avatar_url")
                                    .or_else(|| u.get("avatar"))
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string());
                                Some((uid, uname, av))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let label = if is_direct {
                    other_members
                        .first()
                        .map(|(_, uname, _)| uname.clone())
                        .unwrap_or_else(|| {
                            fg.get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("DM")
                                .to_string()
                        })
                } else {
                    fg.get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Group")
                        .to_string()
                };
                // Match Tauri `dm-rail.svelte` (`social.groupLabel`): keep the full label and
                // let the rail label truncate cleanly at 56px rather than chopping at 11 chars.
                let short: String = label.clone();
                let real_avatar = if let Some((ref uid, ref uname, ref av)) = other_members.first() {
                    shell_data::resolve_avatar_url_for_user(av.as_deref(), uid, uname)
                } else {
                    shell_data::resolve_avatar_url_for_user(None, "", &label)
                };
                let real_avatar_2 = if !is_direct && other_members.len() > 1 {
                    let (ref uid, ref uname, ref av) = other_members[1];
                    shell_data::resolve_avatar_url_for_user(av.as_deref(), uid, uname)
                } else {
                    String::new()
                };
                let extra_count = if !is_direct {
                    other_members.len().saturating_sub(2)
                } else {
                    0
                };
                let owner_uid = fg
                    .get("owner_user_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let is_self_notes = is_direct && other_members.is_empty();
                if let Ok(mut g) = DM_BANNER_CACHE
                    .get_or_init(|| Mutex::new(HashMap::new()))
                    .lock()
                {
                    let mut mlist: Vec<DmMemberBadge> = other_members
                        .iter()
                        .map(|(uid, uname, av)| DmMemberBadge {
                            id: uid.clone(),
                            name: uname.clone(),
                            avatar_url: shell_data::resolve_avatar_url_for_user(
                                av.as_deref(),
                                uid,
                                uname,
                            ),
                            role: if !is_direct && !owner_uid.is_empty() && uid == &owner_uid {
                                "Owner".into()
                            } else {
                                "Member".into()
                            },
                        })
                        .collect();
                    mlist.insert(
                        0,
                        DmMemberBadge {
                            id: me.id.clone(),
                            name: me.display_name.clone(),
                            avatar_url: me.avatar_url.clone(),
                            role: if !is_direct {
                                if owner_uid.is_empty() || owner_uid == me.id {
                                    "Owner".into()
                                } else {
                                    "Member".into()
                                }
                            } else {
                                "You".into()
                            },
                        },
                    );
                    let other_uid = other_members
                        .first()
                        .map(|(uid, _, _)| uid.clone())
                        .unwrap_or_else(|| fg_id.clone());
                    let info = DmBannerInfo {
                        is_dm: true,
                        is_group: !is_direct,
                        group_id: fg_id.clone(),
                        user_id: other_uid,
                        display_name: if is_self_notes { "Notes".into() } else { label.clone() },
                        avatar_url: if is_self_notes { me.avatar_url.clone() } else { real_avatar.clone() },
                        avatar_url_2: real_avatar_2.clone(),
                        member_count: mlist.len(),
                        members: mlist,
                        bio: if is_self_notes {
                            "Private space for links, notes, and files synced across devices.".into()
                        } else if is_direct {
                            "Direct conversation on Tawks".into()
                        } else {
                            format!("Friend group · {} members", other_members.len() + 1)
                        },
                    };
                    if is_self_notes {
                        g.insert("Notes".to_string(), info);
                    } else {
                        g.insert(short.clone(), info.clone());
                        g.insert(label.clone(), info);
                    }
                }
                if !is_self_notes {
                    sidebar_layout::register_dm_uuid(&short, &fg_id);
                }
                if !chat_id.is_empty() {
                    if is_self_notes {
                        register_channel_meta(
                            "Notes".to_string(),
                            ChannelMeta {
                                channel_id: fg_id.clone(),
                                slug: "notes".into(),
                                niche_id: "notes".into(),
                                ch_type: "chat".into(),
                                workflow_id: None,
                                icon: "notebook-pen".into(),
                                chat_id: Some(chat_id.clone()),
                                is_dm: true,
                                accent_color: None,
                                accent_default: None,
                            },
                        );
                    } else {
                        register_channel_meta(
                            short.clone(),
                            ChannelMeta {
                                channel_id: fg_id.clone(),
                                slug: short.clone(),
                                niche_id: "dm".into(),
                                ch_type: "chat".into(),
                                workflow_id: None,
                                icon: "message-circle".into(),
                                chat_id: Some(chat_id.clone()),
                                is_dm: true,
                                accent_color: None,
                                accent_default: None,
                            },
                        );
                        if short != label {
                            register_channel_meta(
                                label.clone(),
                                ChannelMeta {
                                    channel_id: fg_id.clone(),
                                    slug: label.clone(),
                                    niche_id: "dm".into(),
                                    ch_type: "chat".into(),
                                    workflow_id: None,
                                    icon: "message-circle".into(),
                                    chat_id: Some(chat_id.clone()),
                                    is_dm: true,
                                    accent_color: None,
                                    accent_default: None,
                                },
                            );
                        }
                        register_dm_chat_index(&chat_id, &short, &real_avatar, is_direct);
                    }
                }
                let mut all_member_ids: Vec<String> = other_members
                    .iter()
                    .map(|(uid, _, _)| uid.clone())
                    .collect();
                if let Ok(mut fids) = FRIEND_USER_IDS_CACHE
                    .get_or_init(|| Mutex::new(HashSet::new()))
                    .lock()
                {
                    for uid in &all_member_ids {
                        fids.insert(uid.clone());
                    }
                }
                if !all_member_ids.contains(&me.id) {
                    all_member_ids.push(me.id.clone());
                }
                // Web parity (`social.svelte.ts:15`): only non-direct groups belong in Friend Groups filter!
                if !is_direct {
                    fg_options.push(FriendGroupOption {
                        id: fg_id.clone(),
                        name: label.clone(),
                        member_count: all_member_ids.len(),
                        member_ids: all_member_ids,
                    });
                }
                // Skip self-DM (Notes has its own rail button)
                if !is_direct || !other_members.is_empty() {
                    items.push((is_direct, label, short, real_avatar, real_avatar_2, extra_count, chat_id));
                }
            }
            fg_options.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
            if let Ok(mut fg_cache) = FRIEND_GROUPS_CACHE
                .get_or_init(|| Mutex::new(Vec::new()))
                .lock()
            {
                *fg_cache = fg_options;
            }
            let lock = GROUP_COUNT_CACHE.get_or_init(|| Mutex::new(4));
            if let Ok(mut g) = lock.lock() {
                *g = non_direct_count;
            }
            let unread_map = fetch_initial_unread_counts();
            // Preserve Tauri server order (recent DMs and groups interleaved) before applying saved pin/DM order.
            if !items.is_empty() {
                let mut out: Vec<RailItem> = items
                    .into_iter()
                    .take(40)
                    .map(|(_, full, short, real_avatar, real_avatar_2, extra_count, cid)| {
                        let initials: String = full
                            .chars()
                            .filter(|c| c.is_alphanumeric())
                            .take(2)
                            .collect::<String>()
                            .to_uppercase();
                        let unread_count = unread_map.get(&cid).copied().unwrap_or(0);
                        RailItem {
                            initials: if initials.is_empty() { "DM".into() } else { initials },
                            avatar_url: real_avatar,
                            avatar_url_2: real_avatar_2,
                            extra_count,
                            label: short,
                            chat_id: cid,
                            unread_count,
                        }
                    })
                    .collect();
                sidebar_layout::apply_saved_dm_order(&mut out);
                return out;
            }
        }
    }

    if stack::is_live_api() {
        if let Ok(mut g) = GROUP_COUNT_CACHE.get_or_init(|| Mutex::new(0)).lock() {
            *g = 0;
        }
        return Vec::new();
    }

    let seed = vec![
        RailItem { initials: "TK".into(), label: "Tawks".into(), avatar_url: "avatar://Tawks".into(), avatar_url_2: String::new(), extra_count: 0, chat_id: "dm-chat-tawks".into(), unread_count: 0 },
        RailItem { initials: "BZ".into(), label: "BEAZT".into(), avatar_url: "avatar://BEAZT".into(), avatar_url_2: String::new(), extra_count: 0, chat_id: "dm-chat-beazt".into(), unread_count: 0 },
        RailItem { initials: "ZD".into(), label: "zeddy".into(), avatar_url: "avatar://zeddy".into(), avatar_url_2: String::new(), extra_count: 0, chat_id: "dm-chat-zeddy".into(), unread_count: 0 },
        RailItem { initials: "OL".into(), label: "oloalo".into(), avatar_url: "avatar://oloalo".into(), avatar_url_2: "avatar://Sallyb".into(), extra_count: 3, chat_id: "dm-chat-oloalo".into(), unread_count: 0 },
        RailItem { initials: "SB".into(), label: "Sallyb".into(), avatar_url: "avatar://Sallyb".into(), avatar_url_2: String::new(), extra_count: 0, chat_id: "dm-chat-sallyb".into(), unread_count: 0 },
        RailItem { initials: "AG".into(), label: "AgaGal".into(), avatar_url: "avatar://AgaGal".into(), avatar_url_2: String::new(), extra_count: 0, chat_id: "dm-chat-agagal".into(), unread_count: 0 },
        RailItem { initials: "GN".into(), label: "gnetix".into(), avatar_url: "avatar://gnetix".into(), avatar_url_2: String::new(), extra_count: 0, chat_id: "dm-chat-gnetix".into(), unread_count: 0 },
    ];
    for item in &seed {
        register_dm_chat_index(&item.chat_id, &item.label, &item.avatar_url, item.avatar_url_2.is_empty());
        register_channel_meta(
            item.label.clone(),
            ChannelMeta {
                channel_id: item.chat_id.clone(),
                slug: item.label.clone(),
                niche_id: "dm".into(),
                ch_type: "chat".into(),
                workflow_id: None,
                icon: "message-circle".into(),
                chat_id: Some(item.chat_id.clone()),
                is_dm: true,
                accent_color: None,
                accent_default: None,
            },
        );
    }
    seed
}

pub fn seed_pinned_rail() -> Vec<RailItem> {
    let mut items = vec![
        RailItem { initials: "shopping-bag".into(), label: "Store".into(), avatar_url: String::new(), avatar_url_2: String::new(), extra_count: 0, chat_id: String::new(), unread_count: 0 },
        RailItem { initials: "calendar-clock".into(), label: "Schedule".into(), avatar_url: String::new(), avatar_url_2: String::new(), extra_count: 0, chat_id: String::new(), unread_count: 0 },
        RailItem { initials: "lightbulb".into(), label: "Requests".into(), avatar_url: String::new(), avatar_url_2: String::new(), extra_count: 0, chat_id: String::new(), unread_count: 0 },
    ];
    if cfg!(test) || stack::has_builder_hubs() {
        items.push(RailItem { initials: "sparkles".into(), label: "Builder".into(), avatar_url: String::new(), avatar_url_2: String::new(), extra_count: 0, chat_id: String::new(), unread_count: 0 });
    }
    items
}

pub fn seed_group_count_label() -> String {
    let n = GROUP_COUNT_CACHE
        .get_or_init(|| Mutex::new(4))
        .lock()
        .map(|g| *g)
        .unwrap_or(4);
    format!("{n} groups")
}

// =========================================================================
// Live DM Unread Badges, Read Markers & Notification Routing
// (1:1 port of `dm-unread.svelte.ts` + `message-popouts.svelte` `onSeen`)
// =========================================================================

static DM_CHAT_INDEX: OnceLock<Mutex<HashMap<String, (String, String, bool)>>> = OnceLock::new();
static CURRENT_OPEN_CHAT_ID: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static LAST_MARKED_READ: OnceLock<Mutex<Option<(String, String)>>> = OnceLock::new();

thread_local! {
    static DM_UNREAD_UPDATER: std::cell::RefCell<Option<std::rc::Rc<dyn Fn(&str, i32)>>> =
        const { std::cell::RefCell::new(None) };
}

pub fn register_dm_chat_index(chat_id: &str, label: &str, avatar_url: &str, is_direct: bool) {
    if chat_id.is_empty() {
        return;
    }
    if let Ok(mut map) = DM_CHAT_INDEX
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        map.insert(
            chat_id.to_string(),
            (label.to_string(), avatar_url.to_string(), is_direct),
        );
    }
}

pub fn lookup_dm_by_chat_id(chat_id: &str) -> Option<(String, String, bool)> {
    DM_CHAT_INDEX
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|map| map.get(chat_id).cloned())
}

pub fn bind_dm_unread_updater(cb: impl Fn(&str, i32) + 'static) {
    DM_UNREAD_UPDATER.with(|s| *s.borrow_mut() = Some(std::rc::Rc::new(cb)));
}

pub fn apply_dm_unread_delta(list: &mut Vec<RailItem>, chat_id: &str, delta: i32) {
    let mut found = false;
    for item in list.iter_mut() {
        if item.chat_id == chat_id {
            found = true;
            if delta == 0 {
                item.unread_count = 0;
            } else if delta > 0 {
                item.unread_count = item.unread_count.saturating_add(delta as usize);
            }
        }
    }
    if !found && delta > 0 {
        if let Some((label, avatar_url, _is_direct)) = lookup_dm_by_chat_id(chat_id) {
            let initials: String = label
                .chars()
                .filter(|c| c.is_alphanumeric())
                .take(2)
                .collect::<String>()
                .to_uppercase();
            list.insert(
                0,
                RailItem {
                    initials: if initials.is_empty() { "DM".into() } else { initials },
                    label,
                    avatar_url,
                    avatar_url_2: String::new(),
                    extra_count: 0,
                    chat_id: chat_id.to_string(),
                    unread_count: delta as usize,
                },
            );
        }
    }
}

pub fn fetch_initial_unread_counts() -> HashMap<String, usize> {
    let mut out = HashMap::new();
    if cfg!(test) || !stack::is_live_api() || stack::is_guest_session() {
        return out;
    }
    if let Some(val) = stack::fetch_all_unread_counts() {
        let obj = val.as_object().or_else(|| val.get("counts").and_then(|v| v.as_object()));
        if let Some(map) = obj {
            for (k, v) in map {
                let n = v.as_u64().unwrap_or(0) as usize;
                if n > 0 {
                    out.insert(k.clone(), n);
                }
            }
        }
    }
    out
}

pub fn set_open_chat_context(hub: &str, channel: &str) {
    let cid = lookup_channel_meta_in_hub(hub, channel)
        .or_else(|| lookup_channel_meta(channel))
        .and_then(|m| m.chat_id);
    if let Ok(mut g) = CURRENT_OPEN_CHAT_ID.get_or_init(|| Mutex::new(None)).lock() {
        *g = cid.clone();
    }
    if let Some(chat_id) = cid {
        popouts::dismiss_popouts_for_chat(&chat_id);
        clear_dm_unread_local(&chat_id);
    }
}

pub fn is_chat_open(chat_id: &str) -> bool {
    if chat_id.is_empty() {
        return false;
    }
    CURRENT_OPEN_CHAT_ID
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .is_some_and(|open| open == chat_id)
}

fn clear_dm_unread_local(chat_id: &str) {
    if chat_id.is_empty() {
        return;
    }
    let cb_opt = DM_UNREAD_UPDATER.with(|s| s.borrow().clone());
    if let Some(cb) = cb_opt {
        cb(chat_id, 0);
    }
}

pub fn increment_dm_unread(chat_id: &str) {
    if chat_id.is_empty() {
        return;
    }
    let cb_opt = DM_UNREAD_UPDATER.with(|s| s.borrow().clone());
    if let Some(cb) = cb_opt {
        cb(chat_id, 1);
    }
}

/// Marks a DM/conversation as read (clears rail unread badge & syncs server `read_marker_update`).
pub fn mark_dm_read(chat_id: &str, message_id: Option<&str>) {
    if chat_id.is_empty() {
        return;
    }
    clear_dm_unread_local(chat_id);
    if let Some(mid) = message_id.filter(|m| !m.is_empty()) {
        if let Ok(mut g) = LAST_MARKED_READ.get_or_init(|| Mutex::new(None)).lock() {
            *g = Some((chat_id.to_string(), mid.to_string()));
        }
        if !cfg!(test) && stack::is_live_api() && !stack::is_guest_session() {
            let cid = chat_id.to_string();
            let mid_owned = mid.to_string();
            forma_core::spawn_bg(move || {
                stack::update_read_marker(&cid, &mid_owned);
            });
        }
    }
}

#[cfg(test)]
pub fn take_last_marked_read() -> Option<(String, String)> {
    LAST_MARKED_READ
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|mut g| g.take())
}

/// Routes an incoming live chat message into DM unread badges + source-anchored popouts,
/// matching `dm-unread.svelte.ts:70-100`:
/// - Open conversations never pop out or increment a badge
/// - Unseen DMs increment their `DmRail` unread badge + pop out right beside the sender's avatar
/// - When the popout disappears (10s seen), is clicked, or is replied to, it marks the DM as read!
pub fn handle_incoming_chat_notification(
    chat_id: &str,
    msg_id: &str,
    author_name: &str,
    avatar_url: Option<String>,
    body_txt: &str,
) {
    if chat_id.is_empty() || is_chat_open(chat_id) {
        return;
    }
    let trimmed = body_txt.trim();
    let preview = if trimmed.is_empty() {
        "Sent an attachment".to_string()
    } else if trimmed.chars().count() > 120 {
        format!("{}...", trimmed.chars().take(120).collect::<String>())
    } else {
        trimmed.to_string()
    };

    if let Some((dm_label, dm_avatar, is_direct)) = lookup_dm_by_chat_id(chat_id) {
        increment_dm_unread(chat_id);
        crate::sounds::play_message_sound();
        let resolved_av = avatar_url
            .filter(|s| !s.is_empty())
            .or_else(|| if dm_avatar.is_empty() { None } else { Some(dm_avatar) })
            .or_else(|| Some(format!("avatar://{author_name}")));
        let context = if is_direct {
            "Direct message".to_string()
        } else {
            dm_label.clone()
        };
        desktop::notify_os_if_hidden(&author_name, &context, &preview, true);
        popouts::show_dm_popout(
            chat_id.to_string(),
            if msg_id.is_empty() { None } else { Some(msg_id.to_string()) },
            dm_label,
            context,
            author_name.to_string(),
            preview,
            resolved_av,
        );
    } else if !trimmed.is_empty() {
        crate::sounds::play_message_sound();
        desktop::notify_os_if_hidden(author_name, "Tawks", &preview, false);
        popouts::show_popout(
            if msg_id.is_empty() { chat_id.to_string() } else { msg_id.to_string() },
            popouts::PopoutSource::Notice,
            "MESSAGE",
            author_name,
            preview,
            "now",
            avatar_url,
            Some(chat_id.to_string()),
            None,
        );
    }
}

pub fn tier_for_rank(rank: i64) -> &'static str {
    rank_tier_label(rank)
}

pub fn seed_userlist_for(active_hub: &str, active_channel: &str) -> Vec<UserGroup> {
    if active_hub == "dm" || active_hub == "notes" {
        let info = lookup_dm_banner(active_hub, active_channel);
        if info.is_dm && !info.members.is_empty() {
            let me = seed_current_user();

            // 1. Gather known user metadata (rank, xp, name color, bot flag, fallback status)
            //    from cached hub presence or a fresh `tawks` presence fetch.
            let mut by_id: HashMap<String, UserEntry> = HashMap::new();
            let mut by_name: HashMap<String, UserEntry> = HashMap::new();
            let cached_hubs: Vec<Vec<UserGroup>> = LIVE_USERLIST_CACHE
                .get_or_init(|| Mutex::new(HashMap::new()))
                .lock()
                .ok()
                .map(|c| c.values().cloned().collect())
                .unwrap_or_default();
            if cached_hubs.is_empty() {
                for g in seed_userlist("tawks") {
                    for u in g.users {
                        by_name.insert(u.username.to_lowercase(), u.clone());
                        by_id.insert(u.id.clone(), u);
                    }
                }
            } else {
                for groups in cached_hubs {
                    for g in groups {
                        for u in g.users {
                            by_name.entry(u.username.to_lowercase()).or_insert_with(|| u.clone());
                            by_id.entry(u.id.clone()).or_insert(u);
                        }
                    }
                }
            }

            // 2. Query authoritative `friend_group_presence` when viewing a friend group on live API
            //    (matches `group-presence.svelte.ts` + `group-member-list.svelte` 1:1).
            let mut group_status_by_id: HashMap<String, String> = HashMap::new();
            if info.is_group && !info.group_id.is_empty() && !cfg!(test) {
                if let Some(arr) = stack::fetch_friend_group_presence(&info.group_id)
                    .and_then(|v| v.as_array().cloned())
                {
                    for row in arr {
                        let uid = row.get("user_id").and_then(|v| v.as_str()).unwrap_or("");
                        let blocked = row.get("blocked").and_then(|v| v.as_bool()).unwrap_or(false);
                        if !uid.is_empty() && !blocked {
                            let st = row
                                .get("status")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Offline");
                            group_status_by_id.insert(uid.to_string(), st.to_string());
                        }
                    }
                }
            }

            let mut online_users: Vec<UserEntry> = Vec::new();
            let mut offline_users: Vec<UserEntry> = Vec::new();

            for m in &info.members {
                let is_me = !me.id.is_empty() && m.id == me.id;
                let known = by_id
                    .get(&m.id)
                    .or_else(|| by_name.get(&m.name.to_lowercase()));

                let (is_online, status_lbl) = if is_me {
                    (true, "Online")
                } else if let Some(st) = group_status_by_id.get(&m.id) {
                    let lbl = match st.as_str() {
                        "Idle" | "idle" => "Idle",
                        "Dnd" | "dnd" => "Do not disturb",
                        "Offline" | "offline" => "Offline",
                        _ => "Online",
                    };
                    (lbl != "Offline", lbl)
                } else if let Some(u) = known {
                    let lbl = match u.status_label.as_str() {
                        "Idle" => "Idle",
                        "Do not disturb" => "Do not disturb",
                        "Online" => "Online",
                        _ => "Offline",
                    };
                    (u.is_online && lbl != "Offline", lbl)
                } else {
                    // Never assume someone is online when presence is absent (matches `group-presence.svelte.ts:57`)
                    (false, "Offline")
                };

                let avatar_url = if !m.avatar_url.is_empty() {
                    m.avatar_url.clone()
                } else {
                    known.map(|u| u.avatar_url.clone()).unwrap_or_default()
                };
                let rank_badge = if is_me {
                    me.rank.to_string()
                } else if let Some(u) = known {
                    u.rank_badge.clone()
                } else {
                    "1".into()
                };
                let xp_label = if is_me {
                    format_commas(me.xp)
                } else if let Some(u) = known {
                    u.xp_label.clone()
                } else {
                    "0".into()
                };
                let is_bot = known.map(|u| u.is_bot).unwrap_or(false);
                let is_gold = known.map(|u| u.is_gold).unwrap_or(false);
                let name_color = known.map(|u| u.name_color.clone()).unwrap_or_default();
                let role_tier_label = if let Some(u) = known {
                    u.role_tier_label.clone()
                } else {
                    m.role.clone()
                };

                let entry = UserEntry {
                    id: m.id.clone(),
                    username: known.map(|u| u.username.clone()).unwrap_or_else(|| m.name.clone()),
                    display_name: m.name.clone(),
                    avatar_url,
                    rank_badge,
                    xp_label,
                    sub_label: format!("{status_lbl} · {}", m.role),
                    status_label: status_lbl.into(),
                    role_tier_label,
                    is_online,
                    is_bot,
                    is_gold,
                    is_me,
                    name_color,
                };
                if is_online {
                    online_users.push(entry);
                } else {
                    offline_users.push(entry);
                }
            }

            let mut groups = Vec::new();
            if !online_users.is_empty() {
                groups.push(UserGroup {
                    title: "ONLINE".into(),
                    count_label: online_users.len().to_string(),
                    show_count: true,
                    users: online_users,
                });
            }
            if !offline_users.is_empty() {
                groups.push(UserGroup {
                    title: "OFFLINE".into(),
                    count_label: offline_users.len().to_string(),
                    show_count: true,
                    users: offline_users,
                });
            }
            if !groups.is_empty() {
                return groups;
            }
        }
    }
    seed_userlist(active_hub)
}

static LIVE_USERLIST_CACHE: OnceLock<Mutex<HashMap<String, Vec<UserGroup>>>> = OnceLock::new();

pub fn seed_userlist(active_hub: &str) -> Vec<UserGroup> {
    let hub = match active_hub {
        "" | "dm" | "app" | "notes" | "voice" => "tawks",
        other => other,
    };

    let pres = stack::fetch_presence(hub).or_else(|| {
        if hub != "tawks" {
            stack::fetch_presence("tawks")
        } else {
            None
        }
    });
    if let Some(pres) = pres {
        let mut role_names: HashMap<String, String> = HashMap::new();
        if let Some(roles) = pres.get("roles").and_then(|v| v.as_array()) {
            for r in roles {
                if let (Some(id), Some(name)) = (
                    r.get("id").and_then(|v| v.as_str()),
                    r.get("name").and_then(|v| v.as_str()),
                ) {
                    role_names.insert(id.to_string(), name.to_string());
                }
            }
        }

        let me = seed_current_user();
        let mut hoisted_roles: Vec<(String, Vec<UserEntry>)> = Vec::new();
        let mut online_users: Vec<UserEntry> = Vec::new();
        let mut bots: Vec<UserEntry> = Vec::new();
        let mut offline_users: Vec<UserEntry> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        if let Some(users) = pres.get("users").and_then(|v| v.as_array()) {
            for entry in users {
                let Some(u) = entry.get("user") else {
                    continue;
                };
                let id = u.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if id.is_empty() || !seen.insert(id.clone()) {
                    continue;
                }
                let username = u
                    .get("username")
                    .and_then(|v| v.as_str())
                    .unwrap_or("user")
                    .to_string();
                let display_name = u
                    .get("display_name")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&username)
                    .to_string();
                let is_bot = u.get("is_bot").and_then(|v| v.as_bool()).unwrap_or(false);
                let xp = u.get("xp").and_then(|v| v.as_i64()).unwrap_or(0);
                let _db_score = u.get("db_score").and_then(|v| v.as_i64()).unwrap_or(0);
                let status_str = entry
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Offline");
                // The logged-in user viewing the app is active/online!
                let is_me = id == me.id;
                let is_online = is_me || status_str != "Offline";
                let role_name = entry
                    .get("role_id")
                    .and_then(|v| v.as_str())
                    .and_then(|rid| role_names.get(rid))
                    .cloned()
                    .unwrap_or_else(|| if is_bot { "bot".into() } else { "member".into() });
                let name_color = entry
                    .get("color")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                let is_gold = !name_color.is_empty();

                let rank_num = if is_me {
                    me.rank
                } else {
                    rank_for_xp(xp)
                };
                let score_val = if is_me {
                    me.xp
                } else {
                    xp
                };

                let avatar_url = shell_data::resolve_avatar_url_for_user(
                    u.get("avatar_url")
                        .or_else(|| u.get("avatar"))
                        .and_then(|v| v.as_str()),
                    &id,
                    &username,
                );
                let tier_name = tier_for_rank(rank_num);
                let status_lbl = if is_me {
                    "Online"
                } else {
                    match status_str {
                        "Idle" | "idle" => "Idle",
                        "Dnd" | "dnd" => "Do not disturb",
                        "Offline" | "offline" => "Offline",
                        _ => "Online",
                    }
                };
                let role_tier_lbl = if is_bot {
                    role_name.clone()
                } else {
                    format!("{role_name} · {tier_name}")
                };
                let item = UserEntry {
                    id,
                    username,
                    display_name,
                    avatar_url,
                    rank_badge: if is_bot {
                        "BOT".into()
                    } else {
                        rank_num.to_string()
                    },
                    xp_label: format_commas(score_val),
                    sub_label: format!("{status_lbl} · {role_name}"),
                    status_label: status_lbl.into(),
                    role_tier_label: role_tier_lbl,
                    is_online,
                    is_bot,
                    is_gold,
                    is_me,
                    name_color,
                };

                if is_bot {
                    bots.push(item);
                } else if is_online {
                    let has_custom_role = entry
                        .get("role_id")
                        .and_then(|v| v.as_str())
                        .is_some_and(|r| !r.is_empty())
                        && !role_name.eq_ignore_ascii_case("member")
                        && !role_name.is_empty();
                    if has_custom_role {
                        let role_hdr = role_name.to_uppercase();
                        if let Some((_, list)) =
                            hoisted_roles.iter_mut().find(|(k, _)| *k == role_hdr)
                        {
                            list.push(item);
                        } else {
                            hoisted_roles.push((role_hdr, vec![item]));
                        }
                    } else {
                        online_users.push(item);
                    }
                } else {
                    offline_users.push(item);
                }
            }
        }

        let mut groups = Vec::new();
        for (role_title, users) in hoisted_roles {
            groups.push(UserGroup {
                title: role_title,
                count_label: users.len().to_string(),
                show_count: true,
                users,
            });
        }
        if !online_users.is_empty() {
            groups.push(UserGroup {
                title: "ONLINE".into(),
                count_label: online_users.len().to_string(),
                show_count: true,
                users: online_users,
            });
        }
        if !bots.is_empty() {
            groups.push(UserGroup {
                title: "BOTS".into(),
                count_label: bots.len().to_string(),
                show_count: false,
                users: bots,
            });
        }
        if !offline_users.is_empty() {
            groups.push(UserGroup {
                title: "OFFLINE".into(),
                count_label: offline_users.len().to_string(),
                show_count: false,
                users: offline_users,
            });
        }
        if !groups.is_empty() {
            if let Ok(mut cache) = LIVE_USERLIST_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock() {
                cache.insert(hub.to_string(), groups.clone());
                if hub == "tawks" || !cache.contains_key("tawks") {
                    cache.insert("tawks".to_string(), groups.clone());
                }
            }
            return groups;
        }
    }

    // Never show stale hardcoded offline fixtures when connected to the live API.
    if stack::is_live_api() {
        if let Ok(cache) = LIVE_USERLIST_CACHE.get_or_init(|| Mutex::new(HashMap::new())).lock() {
            if let Some(cached) = cache.get(hub).or_else(|| cache.get("tawks")) {
                if !cached.is_empty() {
                    return cached.clone();
                }
            }
        }
        let me = seed_current_user();
        if !me.id.is_empty() && !me.username.is_empty() {
            let tier_name = tier_for_rank(me.rank);
            return vec![UserGroup {
                title: "ONLINE".into(),
                count_label: "1".into(),
                show_count: true,
                users: vec![UserEntry {
                    id: me.id,
                    username: me.username.clone(),
                    display_name: me.display_name,
                    avatar_url: me.avatar_url,
                    rank_badge: me.rank.to_string(),
                    xp_label: format_commas(me.xp),
                    sub_label: "Online · member".into(),
                    status_label: "Online".into(),
                    role_tier_label: format!("member · {tier_name}"),
                    is_online: true,
                    is_bot: false,
                    is_gold: false,
                    is_me: true,
                    name_color: String::new(),
                }],
            }];
        }
        return Vec::new();
    }

    // Offline fallback only when no live API is reachable
    vec![
        UserGroup {
            title: "GNETIX".into(),
            count_label: "1".into(),
            show_count: true,
            users: vec![UserEntry {
                id: "USR-dazed".into(),
                username: "dazed".into(),
                display_name: "dazed".into(),
                avatar_url: "avatar://dazed".into(),
                rank_badge: "10".into(),
                xp_label: "3,539".into(),
                sub_label: "Online · admin · Regular".into(),
                status_label: "Online".into(),
                role_tier_label: "admin · Regular".into(),
                is_online: true,
                is_bot: false,
                is_gold: true,
                is_me: true,
                name_color: "#f26522".into(),
            }],
        },
        UserGroup {
            title: "BOTS".into(),
            count_label: "1".into(),
            show_count: false,
            users: vec![UserEntry {
                id: "bot".into(),
                username: "Tawks".into(),
                display_name: "Tawks".into(),
                avatar_url: "avatar://Tawks".into(),
                rank_badge: "BOT".into(),
                xp_label: "0".into(),
                sub_label: "Online · bot".into(),
                status_label: "Online".into(),
                role_tier_label: "bot".into(),
                is_online: true,
                is_bot: true,
                is_gold: false,
                is_me: false,
                name_color: String::new(),
            }],
        },
        UserGroup {
            title: "OFFLINE".into(),
            count_label: "1".into(),
            show_count: false,
            users: vec![UserEntry {
                id: "USR-agagaiinz".into(),
                username: "AgaGaiinz".into(),
                display_name: "AgaGaiinz".into(),
                avatar_url: "avatar://AgaGaiinz".into(),
                rank_badge: "3".into(),
                xp_label: "310".into(),
                sub_label: "Offline · member".into(),
                status_label: "Offline".into(),
                role_tier_label: "member · Rookie".into(),
                is_online: false,
                is_bot: false,
                is_gold: false,
                is_me: false,
                name_color: String::new(),
            }],
        },
    ]
}

pub fn seed_search_entries(hubs: &[HubDef]) -> Vec<SearchEntry> {
    let mut out = Vec::new();
    // 1. Hub channels first (matches real Tawks command-palette CHANNELS section!)
    for h in hubs {
        for g in &h.groups {
            for ch in &g.channels {
                out.push(SearchEntry {
                    hub: h.id.clone(),
                    channel: ch.name.clone(),
                    subtitle: if h.id == "tawks" {
                        g.title.clone()
                    } else {
                        format!("{} · {}", h.id, g.title)
                    },
                    icon: ch.icon.clone(),
                    scope: "channels".into(),
                });
            }
        }
    }
    // 2. Direct messages / people
    for dm in seed_dm_rail() {
        out.push(SearchEntry {
            hub: "dm".into(),
            channel: dm.label.clone(),
            subtitle: "Direct message".into(),
            icon: "user".into(),
            scope: "people".into(),
        });
    }
    // 3. App destinations (Actions)
    for (name, sub, ico) in [
        ("Store", "Cosmetics & perks", "shopping-bag"),
        ("Customize", "Character & look", "palette"),
        ("Medals", "Milestones & XP", "award"),
        ("Trophies", "Trophy case", "trophy"),
        ("Profile", "Your profile page", "user"),
        ("Schedule", "Friends activity", "calendar"),
        ("Requests", "Feature & bug requests", "lightbulb"),
        ("Builder", "Hub & bot builder", "sparkles"),
        ("Notes", "Private scratchpad", "notebook-pen"),
        ("Voice", "Lobbies & watch parties", "headphones"),
    ] {
        out.push(SearchEntry {
            hub: match name {
                "Notes" => "notes".into(),
                "Voice" => "voice".into(),
                _ => "app".into(),
            },
            channel: name.into(),
            subtitle: sub.into(),
            icon: ico.into(),
            scope: "actions".into(),
        });
    }
    // 4. Settings panels (Actions)
    for (id, label, ico) in [
        ("account", "Account", "user"),
        ("privacy", "Privacy", "eye-off"),
        ("voice", "Voice", "volume-2"),
        ("notifications", "Notifications", "bell"),
        ("ticker", "Ticker", "panel-top"),
        ("performance", "Performance", "gauge"),
        ("shortcuts", "Keyboard shortcuts", "keyboard"),
        ("desktop", "Desktop", "monitor"),
        ("overlay", "In-game overlay", "layers"),
        ("bots", "Bots", "bot"),
        ("team", "Team permissions", "shield"),
        ("reports", "Reports", "flag"),
        ("encore-reports", "Encore reports", "music"),
        ("contracts", "NHL contracts", "file-text"),
        ("hub:overview", "Hub overview", "info"),
        ("hub:channels", "Hub channels", "hash"),
    ] {
        out.push(SearchEntry {
            hub: "settings".into(),
            channel: id.into(),
            subtitle: format!("Settings · {label}"),
            icon: ico.into(),
            scope: "actions".into(),
        });
    }
    // 5. Slash commands
    for (cmd, desc, ico) in [
        ("/poll", "Start a quick poll in chat", "bar-chart-2"),
        ("/give", "Send tickets to a friend", "ticket"),
        ("/react", "Play an avatar reaction", "smile"),
        ("/play", "Queue a track in lobby music", "music"),
        ("/shrug", "Send ¯\\_(ツ)_/¯ to chat", "sparkles"),
    ] {
        out.push(SearchEntry {
            hub: "command".into(),
            channel: cmd.into(),
            subtitle: desc.into(),
            icon: ico.into(),
            scope: "commands".into(),
        });
    }
    out
}

pub(crate) fn local_hour_min(secs: i64) -> (u32, u32) {
    #[cfg(unix)]
    {
        #[repr(C)]
        struct PosixTm {
            tm_sec: i32,
            tm_min: i32,
            tm_hour: i32,
            tm_mday: i32,
            tm_mon: i32,
            tm_year: i32,
            tm_wday: i32,
            tm_yday: i32,
            tm_isdst: i32,
            _pad: [isize; 4],
        }
        extern "C" {
            fn localtime_r(timep: *const i64, result: *mut PosixTm) -> *mut PosixTm;
        }
        let mut out = PosixTm {
            tm_sec: 0,
            tm_min: 0,
            tm_hour: 0,
            tm_mday: 0,
            tm_mon: 0,
            tm_year: 0,
            tm_wday: 0,
            tm_yday: 0,
            tm_isdst: 0,
            _pad: [0; 4],
        };
        let t = secs;
        let ptr = unsafe { localtime_r(&t as *const i64, &mut out as *mut PosixTm) };
        if !ptr.is_null() {
            return (out.tm_hour.clamp(0, 23) as u32, out.tm_min.clamp(0, 59) as u32);
        }
    }
    let sod = secs.rem_euclid(86_400);
    ((sod / 3600) as u32, ((sod % 3600) / 60) as u32)
}

fn format_iso_time(ts: &str) -> String {
    // Handle Unix epoch milliseconds strings like `"1795472333000"` in local time (matching browser `toLocaleTimeString`)
    if let Ok(ms) = ts.trim().parse::<i64>() {
        let secs = if ms > 10_000_000_000 { ms / 1000 } else { ms };
        let (h24, min) = local_hour_min(secs);
        let (h12, ampm) = match h24 {
            0 => (12, "AM"),
            1..=11 => (h24, "AM"),
            12 => (12, "PM"),
            _ => (h24 - 12, "PM"),
        };
        return format!("{h12:02}:{min:02} {ampm}");
    }
    // Convert RFC3339 `"2026-11-23T17:12:04.123Z"` -> `"17:12"`
    if let Some((_, time_part)) = ts.split_once('T') {
        if time_part.len() >= 5 {
            return time_part[..5].to_string();
        }
    }
    ts.to_string()
}

pub fn step_channel(hubs: &[HubDef], cur_hub: &str, cur_ch: &str, dir: isize) -> Option<(String, String)> {
    let mut flat: Vec<(String, String)> = Vec::new();
    for h in hubs {
        for g in &h.groups {
            for c in &g.channels {
                flat.push((h.id.clone(), c.name.clone()));
            }
        }
    }
    if flat.is_empty() {
        return None;
    }
    let idx = flat
        .iter()
        .position(|(h, c)| h == cur_hub && c == cur_ch)
        .unwrap_or(0);
    let next = ((idx as isize + dir).rem_euclid(flat.len() as isize)) as usize;
    flat.get(next).cloned()
}

pub fn register_global_shortcuts(
    toggle_search: impl Fn() + 'static,
    open_settings_tab: impl Fn(&str) + 'static,
    toggle_userlist: impl Fn() + 'static,
    step_ch: impl Fn(isize) + 'static,
    on_swipe_right: impl Fn() + 'static,
    on_swipe_left: impl Fn() + 'static,
) {
    forma_core::set_global_key_handler(move |k| {
        if let Some(action) = shortcuts::resolve_action(k) {
            match action {
                "palette" => {
                    toggle_search();
                    return true;
                }
                "settings" => {
                    open_settings_tab("account");
                    return true;
                }
                "shortcuts" => {
                    open_settings_tab("shortcuts");
                    return true;
                }
                "prevChannel" | "prevUnread" => {
                    step_ch(-1);
                    return true;
                }
                "nextChannel" | "nextUnread" => {
                    step_ch(1);
                    return true;
                }
                _ => {}
            }
        }
        if k.eq_ignore_ascii_case("ctrl+u") {
            toggle_userlist();
            return true;
        }
        if k.eq_ignore_ascii_case("up") {
            return forma_core::with_ui(|ui| ui.scroll_main_view_by(84.0));
        }
        if k.eq_ignore_ascii_case("down") {
            return forma_core::with_ui(|ui| ui.scroll_main_view_by(-84.0));
        }
        if k.eq_ignore_ascii_case("pageup") {
            return forma_core::with_ui(|ui| ui.scroll_main_view_by(420.0));
        }
        if k.eq_ignore_ascii_case("pagedown") {
            return forma_core::with_ui(|ui| ui.scroll_main_view_by(-420.0));
        }
        if k == "swipe-right" {
            on_swipe_right();
            return true;
        }
        if k == "swipe-left" {
            on_swipe_left();
            return true;
        }
        false
    });
}

pub fn merge_incoming_msg(list: &mut Vec<ChatMsg>, incoming: ChatMsg) {
    if incoming.body == "\u{0000}__deleted__" {
        if !incoming.id.is_empty() {
            list.retain(|m| m.id != incoming.id);
        }
        return;
    }
    if !incoming.id.is_empty() {
        if let Some(existing) = list.iter_mut().find(|m| m.id == incoming.id) {
            existing.body = incoming.body;
            existing.code_block = incoming.code_block;
            existing.link_url = incoming.link_url;
            existing.rich = incoming.rich;
            existing.edited = true;
            return;
        }
    }
    list.push(incoming);
}

pub fn set_typing_user(map: &mut HashMap<String, TypingUser>, uid: String) {
    map.insert(
        uid.clone(),
        TypingUser {
            username: uid.trim_start_matches("USR-").to_string(),
        },
    );
}

pub fn apply_ws_reaction(
    list: &mut [ChatMsg],
    message_id: &str,
    emoji: &str,
    added: bool,
    is_me: bool,
) {
    for m in list.iter_mut() {
        if m.id == message_id {
            if let Some(rx) = m.reactions.iter_mut().find(|r| r.emoji == emoji) {
                if added {
                    if is_me && rx.reacted {
                        continue;
                    }
                    rx.count += 1;
                    if is_me {
                        rx.reacted = true;
                    }
                } else {
                    if is_me && !rx.reacted {
                        continue;
                    }
                    rx.count = rx.count.saturating_sub(1);
                    if is_me {
                        rx.reacted = false;
                    }
                }
            } else if added {
                m.reactions.push(shell_data::ReactionPill {
                    emoji: emoji.to_string(),
                    count: 1,
                    reacted: is_me,
                });
            }
            m.reactions.retain(|r| r.count > 0);
        }
    }
}

pub fn apply_ws_pin(list: &mut [ChatMsg], message_id: &str, pinned: bool) {
    for m in list.iter_mut() {
        if m.id == message_id {
            m.pinned = pinned;
        }
    }
}

pub fn apply_local_reaction(list: &mut [ChatMsg], msg_id: &str, emoji: &str) {
    for m in list.iter_mut() {
        if m.id == msg_id || (msg_id.is_empty() && m.id.is_empty()) {
            if let Some(rx) = m.reactions.iter_mut().find(|r| r.emoji == emoji) {
                if rx.reacted {
                    rx.reacted = false;
                    rx.count = rx.count.saturating_sub(1);
                } else {
                    rx.reacted = true;
                    rx.count += 1;
                }
            } else {
                m.reactions.push(shell_data::ReactionPill {
                    emoji: emoji.to_string(),
                    count: 1,
                    reacted: true,
                });
            }
            m.reactions.retain(|r| r.count > 0);
            break;
        }
    }
}

pub fn toggle_chat_reaction(message_id: &str, emoji: &str) {
    if message_id.is_empty() || cfg!(test) {
        return;
    }
    let mid = message_id.to_string();
    let em = emoji.to_string();
    forma_core::spawn_bg(move || {
        let _ = stack::toggle_reaction(&mid, &em);
    });
}

pub fn edit_live_message(message_id: &str, content: &str) {
    if message_id.is_empty() || cfg!(test) {
        return;
    }
    let mid = message_id.to_string();
    let body = content.to_string();
    forma_core::spawn_bg(move || {
        let _ = stack::edit_chat_message(&mid, &body);
    });
}

pub fn delete_live_message(message_id: &str) {
    if message_id.is_empty() || cfg!(test) {
        return;
    }
    let mid = message_id.to_string();
    forma_core::spawn_bg(move || {
        let _ = stack::delete_chat_message(&mid);
    });
}

pub fn copy_to_clipboard(text: &str) {
    if cfg!(test) {
        return;
    }
    forma_core::write_clipboard(text);
}

fn summarize_non_text_message(node: &serde_json::Value) -> String {
    if let Some(poll) = node.get("poll").filter(|v| !v.is_null()) {
        let q = poll.get("question").and_then(|v| v.as_str()).unwrap_or("Poll");
        return format!("[Poll] {q}");
    }
    if let Some(bet) = node.get("bet_card").filter(|v| !v.is_null()) {
        let q = bet
            .get("question")
            .or_else(|| bet.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("Prediction");
        return format!("[Bet] {q}");
    }
    if let Some(call) = node.get("call_event").filter(|v| !v.is_null()) {
        let outcome = call.get("outcome").and_then(|v| v.as_str()).unwrap_or("call");
        return format!("[Call · {outcome}]");
    }
    if node.get("tonight_plan_id").is_some_and(|v| !v.is_null()) {
        return "[Tonight's plan]".into();
    }
    if let Some(atts) = node.get("attachments").and_then(|v| v.as_array()) {
        if !atts.is_empty() {
            let names: Vec<String> = atts
                .iter()
                .filter_map(|a| {
                    a.get("filename")
                        .or_else(|| a.get("name"))
                        .or_else(|| a.get("url"))
                        .and_then(|v| v.as_str())
                        .map(str::to_string)
                })
                .collect();
            if !names.is_empty() {
                return format!("[Attachment: {}]", names.join(", "));
            }
            return format!("[{} attachment(s)]", atts.len());
        }
    }
    String::new()
}

pub fn notify_chat_typing_in_hub(hub: &str, channel_name: &str) {
    if cfg!(test) {
        return;
    }
    if let Some(meta) = lookup_channel_meta_in_hub(hub, channel_name) {
        if let Some(chat_id) = meta.chat_id {
            forma_core::spawn_bg(move || {
                stack::send_chat_typing(&chat_id);
            });
        }
    }
}

pub fn notify_chat_typing(channel_name: &str) {
    notify_chat_typing_in_hub("", channel_name);
}

pub fn bind_live_chat_handlers(
    channel_name: String,
    on_msg: impl Fn(ChatMsg) + 'static,
    on_typing_start: impl Fn(String) + 'static,
    on_typing_end: impl Fn(String) + 'static,
    on_reaction: impl Fn(String, String, bool, bool) + 'static,
    on_pin: impl Fn(String, bool) + 'static,
) {
    bind_live_chat_handlers_in_hub(
        String::new(),
        channel_name,
        on_msg,
        on_typing_start,
        on_typing_end,
        on_reaction,
        on_pin,
    );
}

pub fn bind_live_chat_handlers_in_hub(
    hub: String,
    channel_name: String,
    on_msg: impl Fn(ChatMsg) + 'static,
    on_typing_start: impl Fn(String) + 'static,
    on_typing_end: impl Fn(String) + 'static,
    on_reaction: impl Fn(String, String, bool, bool) + 'static,
    on_pin: impl Fn(String, bool) + 'static,
) {
    let meta_opt = lookup_channel_meta_in_hub(&hub, &channel_name);
    let active_chat_id = meta_opt.as_ref().and_then(|m| m.chat_id.clone());
    if let Some(meta) = meta_opt {
        let niche_uuid = sidebar_layout::hub_uuid_for_slug(&meta.niche_id)
            .unwrap_or(meta.niche_id);
        events::set_active_location(Some(niche_uuid), Some(meta.channel_id));
    }
    let me = seed_current_user();

    struct UiChatHooks {
        on_msg: Box<dyn Fn(ChatMsg)>,
        on_typing_start: Box<dyn Fn(String)>,
        on_typing_end: Box<dyn Fn(String)>,
        on_reaction: Box<dyn Fn(String, String, bool, bool)>,
        on_pin: Box<dyn Fn(String, bool)>,
    }
    thread_local! {
        static ACTIVE_CHAT_HOOKS: std::cell::RefCell<Option<UiChatHooks>> =
            std::cell::RefCell::new(None);
    }
    ACTIVE_CHAT_HOOKS.with(|slot| {
        *slot.borrow_mut() = Some(UiChatHooks {
            on_msg: Box::new(on_msg),
            on_typing_start: Box::new(on_typing_start),
            on_typing_end: Box::new(on_typing_end),
            on_reaction: Box::new(on_reaction),
            on_pin: Box::new(on_pin),
        });
    });
    forma_core::on_cleanup(|| {
        ACTIVE_CHAT_HOOKS.with(|slot| {
            *slot.borrow_mut() = None;
        });
    });

    events::set_chat_listener(move |ev| {
        let ch_name = channel_name.clone();
        let target_chat = active_chat_id.clone();
        let my_id = me.id.clone();
        forma_core::post_ui_task(move || match ev {
            events::LiveChatEvent::Message { chat_id, message } => {
                if target_chat.as_deref() != Some(chat_id.as_str()) {
                    return;
                }
                let id = message
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let deleted = message
                    .get("deleted")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if deleted {
                    if !id.is_empty() {
                        let del_msg = ChatMsg {
                            id,
                            channel: ch_name,
                            author_id: String::new(),
                            author: String::new(),
                            avatar_url: String::new(),
                            initials: String::new(),
                            time: String::new(),
                            body: "\u{0000}__deleted__".into(),
                            code_block: String::new(),
                            link_url: String::new(),
                            rich: chat_rich::ChatRichData::default(),
                            reactions: Vec::new(),
                            pinned: false,
                            edited: false,
                            is_mine: false,
                            is_friend: false,
                        };
                        ACTIVE_CHAT_HOOKS.with(|slot| {
                            if let Some(h) = slot.borrow().as_ref() {
                                (h.on_msg)(del_msg);
                            }
                        });
                    }
                    return;
                }
                let raw_text = message
                    .get("content")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let rich = chat_rich::parse_message_rich(raw_text, Some(&message));
                let raw_owned = if !raw_text.is_empty() {
                    raw_text.to_string()
                } else {
                    summarize_non_text_message(&message)
                };
                if raw_owned.is_empty() && rich.is_empty() {
                    return;
                }
                let raw = raw_owned.as_str();
                let user = message.get("user");
                let username = user
                    .and_then(|u| u.get("username"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("member");
                let author = user
                    .and_then(|u| u.get("display_name").or_else(|| u.get("username")))
                    .and_then(|v| v.as_str())
                    .unwrap_or(username)
                    .to_string();
                let author_id = user
                    .and_then(|u| u.get("id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let avatar_url = shell_data::resolve_avatar_url_for_user(
                    user.and_then(|u| u.get("avatar_url").or_else(|| u.get("avatar")))
                        .and_then(|v| v.as_str()),
                    author_id,
                    username,
                );
                let ts = message
                    .get("timestamp")
                    .and_then(|v| v.as_str())
                    .map(format_iso_time)
                    .unwrap_or_else(|| "just now".into());
                let (body, code_block, link_url) = shell_data::parse_rich_chat_body(raw);
                let initials: String = author
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .take(2)
                    .collect::<String>()
                    .to_uppercase();
                let edited = message
                    .get("edited_timestamp")
                    .is_some_and(|v| !v.is_null())
                    || message.get("revision").and_then(|v| v.as_i64()).unwrap_or(1) > 1;
                let incoming = ChatMsg {
                    id,
                    channel: ch_name,
                    author_id: author_id.to_string(),
                    author,
                    avatar_url,
                    initials: if initials.is_empty() { "??".into() } else { initials },
                    time: ts,
                    body,
                    code_block,
                    link_url,
                    rich,
                    reactions: Vec::new(),
                    pinned: false,
                    edited,
                    is_mine: author_id == my_id,
                    is_friend: author_id == my_id || is_friend_user(author_id),
                };
                ACTIVE_CHAT_HOOKS.with(|slot| {
                    if let Some(h) = slot.borrow().as_ref() {
                        (h.on_msg)(incoming);
                    }
                });
            }
            events::LiveChatEvent::Typing { chat_id, user_id } => {
                if target_chat.as_deref() != Some(chat_id.as_str()) || user_id == my_id {
                    return;
                }
                let uid_for_clear = user_id.clone();
                ACTIVE_CHAT_HOOKS.with(|slot| {
                    if let Some(h) = slot.borrow().as_ref() {
                        (h.on_typing_start)(user_id);
                    }
                });
                forma_core::spawn_bg(move || {
                    std::thread::sleep(std::time::Duration::from_secs(4));
                    forma_core::post_ui_task(move || {
                        ACTIVE_CHAT_HOOKS.with(|slot| {
                            if let Some(h) = slot.borrow().as_ref() {
                                (h.on_typing_end)(uid_for_clear);
                            }
                        });
                    });
                });
            }
            events::LiveChatEvent::Reaction {
                chat_id,
                message_id,
                user_id,
                emoji,
                added,
            } => {
                if target_chat.as_deref() != Some(chat_id.as_str()) {
                    return;
                }
                ACTIVE_CHAT_HOOKS.with(|slot| {
                    if let Some(h) = slot.borrow().as_ref() {
                        (h.on_reaction)(message_id, emoji, added, user_id == my_id);
                    }
                });
            }
            events::LiveChatEvent::Pin {
                chat_id,
                message_id,
                pinned,
            } => {
                if target_chat.as_deref() != Some(chat_id.as_str()) {
                    return;
                }
                ACTIVE_CHAT_HOOKS.with(|slot| {
                    if let Some(h) = slot.borrow().as_ref() {
                        (h.on_pin)(message_id, pinned);
                    }
                });
            }
        });
    });
}

pub fn load_channel_messages(channel_name: &str) -> Vec<ChatMsg> {
    load_channel_messages_in_hub("", channel_name)
}

pub fn load_channel_messages_in_hub(hub: &str, channel_name: &str) -> Vec<ChatMsg> {
    let me = seed_current_user();
    if let Some(meta) = lookup_channel_meta_in_hub(hub, channel_name) {
        if let Some(chat_id) = meta.chat_id {
            if let Some(resp) = stack::fetch_chat_messages(&chat_id, 50) {
                if let Some(edges) = resp.get("edges").and_then(|v| v.as_array()) {
                    let mut msgs = Vec::new();
                    let mut msg_ids = Vec::new();
                    for edge in edges {
                        let Some(node) = edge.get("node") else {
                            continue;
                        };
                        if node.get("deleted").and_then(|v| v.as_bool()).unwrap_or(false) {
                            continue;
                        }
                        let raw_content = node
                            .get("content")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let rich = chat_rich::parse_message_rich(raw_content, Some(node));
                        let content = if !raw_content.is_empty() {
                            raw_content.to_string()
                        } else {
                            summarize_non_text_message(node)
                        };
                        if content.is_empty() && rich.is_empty() {
                            continue;
                        }
                        let id = node
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        if !id.is_empty() {
                            msg_ids.push(id.clone());
                        }
                        let user = node.get("user");
                        let username = user
                            .and_then(|u| u.get("username"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("member");
                        let author = user
                            .and_then(|u| u.get("display_name").or_else(|| u.get("username")))
                            .and_then(|v| v.as_str())
                            .unwrap_or(username)
                            .to_string();
                        let author_id = user
                            .and_then(|u| u.get("id"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let avatar_url = shell_data::resolve_avatar_url_for_user(
                            user.and_then(|u| u.get("avatar_url").or_else(|| u.get("avatar")))
                                .and_then(|v| v.as_str()),
                            author_id,
                            username,
                        );
                        let ts = node
                            .get("timestamp")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let pinned = node.get("pinned").and_then(|v| v.as_bool()).unwrap_or(false);
                        let edited = node
                            .get("edited_timestamp")
                            .is_some_and(|v| !v.is_null())
                            || node.get("revision").and_then(|v| v.as_i64()).unwrap_or(1) > 1
                            || node.get("edited").and_then(|v| v.as_bool()).unwrap_or(false);
                        let (body, code_block, link_url) = shell_data::parse_rich_chat_body(&content);
                        let initials: String = author
                            .chars()
                            .filter(|c| c.is_alphanumeric())
                            .take(2)
                            .collect::<String>()
                            .to_uppercase();
                        msgs.push(ChatMsg {
                            id,
                            channel: channel_name.to_string(),
                            author_id: author_id.to_string(),
                            author,
                            avatar_url,
                            initials: if initials.is_empty() { "??".into() } else { initials },
                            time: format_iso_time(ts),
                            body,
                            code_block,
                            link_url,
                            rich,
                            reactions: Vec::new(),
                            pinned,
                            edited,
                            is_mine: author_id == me.id,
                            is_friend: author_id == me.id || meta.is_dm || is_friend_user(author_id),
                        });
                    }
                    // Hydrate pinned message IDs from `rspc/pin_list`
                    if let Some(pins_val) = stack::fetch_pin_list(&chat_id) {
                        if let Some(pin_arr) = pins_val.as_array() {
                            let pinned_ids: HashSet<String> = pin_arr
                                .iter()
                                .filter_map(|p| {
                                    p.get("message_id")
                                        .or_else(|| p.get("id"))
                                        .and_then(|v| v.as_str())
                                        .map(String::from)
                                })
                                .collect();
                            for m in &mut msgs {
                                if pinned_ids.contains(&m.id) {
                                    m.pinned = true;
                                }
                            }
                        }
                    }
                    // Hydrate real reactions in one batch query (`reaction_list_for_messages` returns a JSON array!)
                    if let Some(rx_val) = stack::fetch_reactions_for_messages(&msg_ids) {
                        if let Some(arr) = rx_val.as_array() {
                            for r in arr {
                                let mid = r
                                    .get("message_id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let emoji = r
                                    .get("emoji")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let count =
                                    r.get("count").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
                                let reacted = r
                                    .get("me")
                                    .or_else(|| r.get("reacted"))
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or(false);
                                if !mid.is_empty() && !emoji.is_empty() {
                                    if let Some(m) = msgs.iter_mut().find(|m| m.id == mid) {
                                        m.reactions.push(shell_data::ReactionPill {
                                            emoji,
                                            count,
                                            reacted,
                                        });
                                    }
                                }
                            }
                        } else if let Some(obj) = rx_val.as_object() {
                            for m in &mut msgs {
                                if let Some(arr) = obj.get(&m.id).and_then(|v| v.as_array()) {
                                    for r in arr {
                                        let emoji = r
                                            .get("emoji")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("")
                                            .to_string();
                                        let count = r
                                            .get("count")
                                            .and_then(|v| v.as_u64())
                                            .unwrap_or(1) as usize;
                                        let reacted = r
                                            .get("me")
                                            .or_else(|| r.get("reacted"))
                                            .and_then(|v| v.as_bool())
                                            .unwrap_or(false);
                                        if !emoji.is_empty() {
                                            m.reactions.push(shell_data::ReactionPill {
                                                emoji,
                                                count,
                                                reacted,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                    return msgs;
                }
            }
        }
    }

    if !stack::is_live_api() {
        return vec![ChatMsg {
            id: "offline-1".into(),
            channel: channel_name.to_string(),
            author_id: "usr-dazed".into(),
            author: "dazed".into(),
            avatar_url: "avatar://dazed".into(),
            initials: "DZ".into(),
            time: "1m ago".into(),
            body: "Offline preview mode — start stack-forma to load live chat messages.".into(),
            code_block: String::new(),
            link_url: String::new(),
            rich: chat_rich::parse_message_rich(
                "Offline preview mode — start stack-forma to load live chat messages.",
                None,
            ),
            reactions: vec![shell_data::ReactionPill {
                emoji: "🔥".into(),
                count: 2,
                reacted: true,
            }],
            pinned: true,
            edited: false,
            is_mine: true,
            is_friend: true,
        }];
    }
    Vec::new()
}

pub fn send_live_message(channel_name: &str, text: &str) -> ChatMsg {
    send_live_message_with_attachments("", channel_name, text, &[])
}

pub fn send_live_message_with_attachments(
    hub_name: &str,
    channel_name: &str,
    text: &str,
    attachments: &[stack::UploadedAttachment],
) -> ChatMsg {
    let me = seed_current_user();
    let (body, code_block, link_url) = shell_data::parse_rich_chat_body(text);
    let initials: String = me
        .display_name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(2)
        .collect::<String>()
        .to_uppercase();
    let att_ids: Vec<String> = attachments.iter().map(|a| a.id.clone()).collect();

    let meta = if !hub_name.is_empty() {
        lookup_channel_meta_in_hub(hub_name, channel_name).or_else(|| lookup_channel_meta(channel_name))
    } else {
        lookup_channel_meta(channel_name)
    };
    if let Some(meta) = meta {
        if let Some(chat_id) = meta.chat_id {
            if let Some(resp) = stack::send_chat_message_with_attachments(&chat_id, text, &att_ids) {
                let id = resp
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let ts = resp
                    .get("timestamp")
                    .and_then(|v| v.as_str())
                    .map(format_iso_time)
                    .unwrap_or_else(|| "just now".into());
                let mut rich = chat_rich::parse_message_rich(text, Some(&resp));
                if rich.attachments.is_empty() && !attachments.is_empty() {
                    let fake_node = serde_json::json!({ "attachments": attachments });
                    rich.attachments = chat_rich::parse_message_rich("", Some(&fake_node)).attachments;
                }
                return ChatMsg {
                    id,
                    channel: channel_name.to_string(),
                    author_id: me.id,
                    author: me.display_name,
                    avatar_url: me.avatar_url,
                    initials,
                    time: ts,
                    body,
                    code_block,
                    link_url,
                    rich,
                    reactions: Vec::new(),
                    pinned: false,
                    edited: false,
                    is_mine: true,
                    is_friend: true,
                };
            }
        }
    }

    let mut rich = chat_rich::parse_message_rich(text, None);
    if !attachments.is_empty() {
        let fake_node = serde_json::json!({ "attachments": attachments });
        rich.attachments = chat_rich::parse_message_rich("", Some(&fake_node)).attachments;
    }

    ChatMsg {
        id: format!("local-{}-{}", body.len(), attachments.len()),
        channel: channel_name.to_string(),
        author_id: me.id,
        author: me.display_name,
        avatar_url: me.avatar_url,
        initials,
        time: "just now".into(),
        body,
        code_block,
        link_url,
        rich,
        reactions: Vec::new(),
        pinned: false,
        edited: false,
        is_mine: true,
        is_friend: true,
    }
}

pub fn thread_replies_for(
    map: &HashMap<String, Vec<ChatMsg>>,
    parent_id: &str,
) -> Vec<ChatMsg> {
    map.get(parent_id).cloned().unwrap_or_default()
}

pub fn thread_reply_count(map: &HashMap<String, Vec<ChatMsg>>, parent_id: &str) -> usize {
    map.get(parent_id).map(|v| v.len()).unwrap_or(0)
}

pub fn thread_reply_label(map: &HashMap<String, Vec<ChatMsg>>, parent_id: &str) -> String {
    let n = thread_reply_count(map, parent_id);
    if n == 1 {
        "1 reply".to_string()
    } else {
        format!("{n} replies")
    }
}

pub fn load_thread_replies(channel_name: &str, parent_id: &str) -> Vec<ChatMsg> {
    if parent_id.is_empty() || cfg!(test) {
        return Vec::new();
    }
    let me_id = seed_current_user().id;
    let Some(val) = stack::fetch_thread_replies(parent_id) else {
        return Vec::new();
    };
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for node in arr {
        let id = node.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let raw_body = node.get("content").and_then(|v| v.as_str()).unwrap_or("");
        let (body, code_block, link_url) = shell_data::parse_rich_chat_body(raw_body);
        let user = node.get("user");
        let uid = user.and_then(|u| u.get("id")).and_then(|v| v.as_str()).unwrap_or("");
        let username = user
            .and_then(|u| u.get("username"))
            .and_then(|v| v.as_str())
            .unwrap_or("member");
        let uname = user
            .and_then(|u| u.get("display_name").or_else(|| u.get("username")))
            .and_then(|v| v.as_str())
            .unwrap_or(username)
            .to_string();
        let avatar_url = shell_data::resolve_avatar_url_for_user(
            user.and_then(|u| u.get("avatar_url").or_else(|| u.get("avatar")))
                .and_then(|v| v.as_str()),
            uid,
            username,
        );
        let initials: String = uname.chars().take(2).collect::<String>().to_uppercase();
        let ts = node
            .get("timestamp")
            .and_then(|v| v.as_str())
            .map(format_iso_time)
            .unwrap_or_else(|| "now".into());
        out.push(ChatMsg {
            id,
            channel: channel_name.to_string(),
            author_id: uid.to_string(),
            author: uname,
            avatar_url,
            initials,
            time: ts,
            body,
            code_block,
            link_url,
            rich: chat_rich::parse_message_rich(raw_body, Some(node)),
            reactions: Vec::new(),
            pinned: false,
            edited: false,
            is_mine: !me_id.is_empty() && uid == me_id,
            is_friend: true,
        });
    }
    out
}

pub fn send_live_thread_reply(
    channel_name: &str,
    parent_id: &str,
    raw_text: &str,
    also_in_channel: bool,
) -> ChatMsg {
    send_live_thread_reply_with_attachments(channel_name, parent_id, raw_text, also_in_channel, &[])
}

pub fn send_live_thread_reply_with_attachments(
    channel_name: &str,
    parent_id: &str,
    raw_text: &str,
    also_in_channel: bool,
    attachment_ids: &[String],
) -> ChatMsg {
    let me = seed_current_user();
    let initials: String = me.display_name.chars().take(2).collect::<String>().to_uppercase();
    let (body, code_block, link_url) = shell_data::parse_rich_chat_body(raw_text);
    if !cfg!(test) {
        if let Some(meta) = lookup_channel_meta(channel_name) {
            if let Some(resp) = stack::send_thread_reply_with_attachments(
                &meta.channel_id,
                parent_id,
                raw_text,
                also_in_channel,
                attachment_ids,
            ) {
                let id = resp
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let ts = resp
                    .get("timestamp")
                    .and_then(|v| v.as_str())
                    .map(format_iso_time)
                    .unwrap_or_else(|| "just now".into());
                return ChatMsg {
                    id,
                    channel: channel_name.to_string(),
                    author_id: me.id,
                    author: me.display_name,
                    avatar_url: me.avatar_url,
                    initials,
                    time: ts,
                    body,
                    code_block,
                    link_url,
                    rich: chat_rich::parse_message_rich(raw_text, Some(&resp)),
                    reactions: Vec::new(),
                    pinned: false,
                    edited: false,
                    is_mine: true,
                    is_friend: true,
                };
            }
        }
    }
    ChatMsg {
        id: format!("reply-{}-{}", parent_id, body.len()),
        channel: channel_name.to_string(),
        author_id: me.id,
        author: me.display_name,
        avatar_url: me.avatar_url,
        initials,
        time: "just now".into(),
        body,
        code_block,
        link_url,
        rich: chat_rich::parse_message_rich(raw_text, None),
        reactions: Vec::new(),
        pinned: false,
        edited: false,
        is_mine: true,
        is_friend: true,
    }
}

#[cfg(target_os = "macos")]
extern "C" {
    fn forma_macos_install_url_handler();
    fn forma_macos_set_app_icon(png_bytes: *const u8, len: usize);
}

#[cfg(target_os = "macos")]
#[no_mangle]
pub extern "C" fn forma_macos_on_deep_link(url: *const std::os::raw::c_char) {
    if url.is_null() {
        return;
    }
    if let Ok(s) = unsafe { std::ffi::CStr::from_ptr(url) }.to_str() {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            forma_core::show_and_focus_window();
            deep_link::dispatch_incoming_url(trimmed.to_string());
        }
    }
}

const TAWKS_APP_ICON_PNG: &[u8] = include_bytes!("../assets/icons/icon.png");

fn register_window_icon() {
    if let Ok(img) = image::load_from_memory(TAWKS_APP_ICON_PNG) {
        let small = img
            .resize_exact(64, 64, image::imageops::FilterType::Lanczos3)
            .to_rgba8();
        let (w, h) = small.dimensions();
        forma_core::set_window_icon_rgba(small.into_raw(), w, h);
    }
}

fn main() {
    let parity_mode = std::env::var_os("FORMA_PARITY_PORT").is_some();
    if !parity_mode {
        register_window_icon();
    }
    if parity_mode && std::env::var_os("FORMA_SCREENSHOT").is_none() {
        // Activate all headless guards (no 60fps bg anim threads, no WS/Soundhouse/LiveKit/audio daemons)
        // while `forma_render::run_app` still dispatches to `FORMA_PARITY_PORT` first.
        std::env::set_var("FORMA_SCREENSHOT", "parity");
    }
    if !parity_mode {
        #[cfg(target_os = "macos")]
        unsafe {
            forma_macos_install_url_handler();
        }
        if deep_link::handle_cli_deep_link_if_present() {
            return;
        }
        deep_link::register_scheme_handler();
        deep_link::start_listener();
        events::start_events_client();
        desktop::configure_window_startup();
    }
    let w: f64 = std::env::var("FORMA_WIDTH")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1920.0);
    let h: f64 = std::env::var("FORMA_HEIGHT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1080.0);
    let title = std::env::var("FORMA_WINDOW_TITLE")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Tawks".to_string());
    forma_render::run_app(
        &title,
        w,
        h,
        move || {
            #[cfg(target_os = "macos")]
            if !parity_mode {
                unsafe {
                    forma_macos_set_app_icon(TAWKS_APP_ICON_PNG.as_ptr(), TAWKS_APP_ICON_PNG.len());
                    forma_macos_install_url_handler();
                }
            }
            if !parity_mode {
                desktop::init_tray_on_main_thread();
                desktop::start();
            }
            lobby_activities::register_activity_displays();
            attachments::register_clipboard_file_reader();
            App::mount(AppProps {});
        },
    );
}

#[cfg(test)]

#[cfg(test)]
mod tests_e2e;
