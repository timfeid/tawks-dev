//! Editable Keyboard Shortcuts store matching `apps/tawks/src/lib/shortcuts.svelte.ts` 1:1.
//! Supports all 5 shortcut groups, live rebinding, conflict detection, composer typing-key validation,
//! per-shortcut & global reset, background call shortcuts toggle, and JSON persistence.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
#[cfg(not(test))]
use std::path::PathBuf;
#[cfg(not(test))]
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShortcutDef {
    pub id: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub default_combo: &'static str,
    pub hint: &'static str,
    pub composer: bool,
    pub fixed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutItem {
    pub def: ShortcutDef,
    pub combo: Option<String>,
    pub changed: bool,
}

pub const SHORTCUT_GROUPS: &[(&str, &str)] = &[
    ("Navigation", "compass"),
    ("Messages", "message-square"),
    ("Composer", "pencil"),
    ("Calls", "phone"),
    ("App", "keyboard"),
];

pub const DEFS: &[ShortcutDef] = &[
    // Navigation
    ShortcutDef { id: "palette", label: "Search or jump anywhere", group: "Navigation", default_combo: "Ctrl+K", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "unreads", label: "Show unread conversations", group: "Navigation", default_combo: "Ctrl+Shift+A", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "dms", label: "Open direct messages", group: "Navigation", default_combo: "Ctrl+Shift+K", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "browseChannels", label: "Browse channels in this hub", group: "Navigation", default_combo: "Ctrl+Shift+L", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "prevChannel", label: "Previous channel or conversation", group: "Navigation", default_combo: "Alt+Up", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "nextChannel", label: "Next channel or conversation", group: "Navigation", default_combo: "Alt+Down", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "prevUnread", label: "Previous unread channel or conversation", group: "Navigation", default_combo: "Alt+Shift+Up", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "nextUnread", label: "Next unread channel or conversation", group: "Navigation", default_combo: "Alt+Shift+Down", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "prevNiche", label: "Previous hub", group: "Navigation", default_combo: "Ctrl+Alt+Up", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "nextNiche", label: "Next hub", group: "Navigation", default_combo: "Ctrl+Alt+Down", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "back", label: "Go back", group: "Navigation", default_combo: "Alt+Left", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "forward", label: "Go forward", group: "Navigation", default_combo: "Alt+Right", hint: "", composer: false, fixed: false },
    // Messages
    ShortcutDef { id: "search", label: "Search this conversation", group: "Messages", default_combo: "Ctrl+F", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "markRead", label: "Mark this conversation read", group: "Messages", default_combo: "Esc", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "jumpUnread", label: "Jump to the oldest unread message", group: "Messages", default_combo: "Shift+PageUp", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "reactLast", label: "React to the last message", group: "Messages", default_combo: "Ctrl+Shift+\\", hint: "", composer: false, fixed: false },
    // Composer
    ShortcutDef { id: "send", label: "Send the message", group: "Composer", default_combo: "Enter", hint: "Always on", composer: true, fixed: true },
    ShortcutDef { id: "newline", label: "New line", group: "Composer", default_combo: "Shift+Enter", hint: "Always on", composer: true, fixed: true },
    ShortcutDef { id: "editLast", label: "Focus the latest message (then E to edit, R to react, T for its thread)", group: "Composer", default_combo: "Up", hint: "When the message box is empty", composer: true, fixed: false },
    ShortcutDef { id: "bold", label: "Bold", group: "Composer", default_combo: "Ctrl+B", hint: "", composer: true, fixed: false },
    ShortcutDef { id: "italic", label: "Italic", group: "Composer", default_combo: "Ctrl+I", hint: "", composer: true, fixed: false },
    ShortcutDef { id: "strike", label: "Strikethrough", group: "Composer", default_combo: "Ctrl+Shift+X", hint: "", composer: true, fixed: false },
    ShortcutDef { id: "code", label: "Code", group: "Composer", default_combo: "Ctrl+Shift+C", hint: "", composer: true, fixed: false },
    ShortcutDef { id: "upload", label: "Attach a file", group: "Composer", default_combo: "Ctrl+U", hint: "", composer: true, fixed: false },
    ShortcutDef { id: "emoji", label: "Pick an emoji", group: "Composer", default_combo: "Ctrl+E", hint: "", composer: true, fixed: false },
    ShortcutDef { id: "gif", label: "Pick a GIF", group: "Composer", default_combo: "Ctrl+G", hint: "", composer: true, fixed: false },
    // Calls
    ShortcutDef { id: "mute", label: "Mute or unmute your microphone", group: "Calls", default_combo: "Ctrl+Shift+Space", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "deafen", label: "Deafen or undeafen", group: "Calls", default_combo: "Ctrl+Shift+D", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "goToCall", label: "Go to the lobby you are in", group: "Calls", default_combo: "Ctrl+Alt+A", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "emoteWheel", label: "Open the emote wheel in a lobby", group: "Calls", default_combo: "Ctrl+Shift+E", hint: "", composer: false, fixed: false },
    // App
    ShortcutDef { id: "settings", label: "Open settings", group: "App", default_combo: "Ctrl+,", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "shortcuts", label: "Show keyboard shortcuts", group: "App", default_combo: "Ctrl+/", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "feedback", label: "Report a bug to the Tawks team", group: "App", default_combo: "Ctrl+Shift+B", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "status", label: "Set your status", group: "App", default_combo: "Ctrl+Shift+Y", hint: "", composer: false, fixed: false },
    ShortcutDef { id: "inspector", label: "Open the inspector", group: "App", default_combo: "Ctrl+Shift+I", hint: "", composer: false, fixed: false },
];

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PersistedShortcuts {
    overrides: HashMap<String, Option<String>>,
    #[serde(default = "default_true")]
    background: bool,
}

fn default_true() -> bool {
    true
}

impl Default for PersistedShortcuts {
    fn default() -> Self {
        Self {
            overrides: HashMap::new(),
            background: true,
        }
    }
}

#[cfg(not(test))]
static STORE: OnceLock<Mutex<PersistedShortcuts>> = OnceLock::new();

#[cfg(test)]
thread_local! {
    static TEST_STORE: std::cell::RefCell<PersistedShortcuts> = std::cell::RefCell::new(PersistedShortcuts::default());
}

fn with_store<R>(f: impl FnOnce(&PersistedShortcuts) -> R) -> R {
    #[cfg(test)]
    {
        TEST_STORE.with(|cell| f(&cell.borrow()))
    }
    #[cfg(not(test))]
    {
        let s = STORE.get_or_init(|| {
            let initial = std::fs::read_to_string(config_path())
                .ok()
                .and_then(|s| serde_json::from_str::<PersistedShortcuts>(&s).ok())
                .unwrap_or_default();
            Mutex::new(initial)
        });
        f(&s.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

fn with_store_mut<R>(f: impl FnOnce(&mut PersistedShortcuts) -> R) -> R {
    #[cfg(test)]
    {
        TEST_STORE.with(|cell| f(&mut cell.borrow_mut()))
    }
    #[cfg(not(test))]
    {
        let s = STORE.get_or_init(|| {
            let initial = std::fs::read_to_string(config_path())
                .ok()
                .and_then(|s| serde_json::from_str::<PersistedShortcuts>(&s).ok())
                .unwrap_or_default();
            Mutex::new(initial)
        });
        let mut guard = s.lock().unwrap_or_else(|e| e.into_inner());
        let out = f(&mut guard);
        save_locked(&guard);
        out
    }
}

#[cfg(not(test))]
fn config_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home)
        .join(".config")
        .join("forma-tawks")
        .join("shortcuts.json")
}

#[cfg(not(test))]
fn save_locked(data: &PersistedShortcuts) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(data) {
        let _ = std::fs::write(path, json);
    }
}

pub fn combo_keys(combo: &str) -> Vec<String> {
    combo
        .split('+')
        .filter(|p| !p.is_empty())
        .map(|part| {
            #[cfg(target_os = "macos")]
            match part {
                "Ctrl" | "Meta" => "Cmd".to_string(),
                "Alt" => "Option".to_string(),
                other => other.to_string(),
            }
            #[cfg(not(target_os = "macos"))]
            match part {
                "Meta" => "Win".to_string(),
                other => other.to_string(),
            }
        })
        .collect()
}

pub fn combo_label(combo: Option<&str>) -> String {
    match combo {
        Some(c) if !c.is_empty() => combo_keys(c).join(" "),
        _ => "Not set".to_string(),
    }
}

pub fn is_composer_typing_key(combo: &str) -> bool {
    let parts: Vec<&str> = combo.split('+').collect();
    let has_cmd = parts
        .iter()
        .take(parts.len().saturating_sub(1))
        .any(|m| matches!(*m, "Ctrl" | "Meta" | "Alt"));
    let last_len = parts.last().map(|s| s.chars().count()).unwrap_or(0);
    !has_cmd && last_len == 1
}

pub fn list_for_group(group: &str) -> Vec<ShortcutItem> {
    with_store(|guard| {
        DEFS.iter()
            .filter(|d| d.group == group)
            .map(|&def| {
                let combo = if !def.fixed && guard.overrides.contains_key(def.id) {
                    guard.overrides.get(def.id).cloned().flatten()
                } else {
                    Some(def.default_combo.to_string())
                };
                let changed = combo.as_deref() != Some(def.default_combo);
                ShortcutItem {
                    def,
                    combo,
                    changed,
                }
            })
            .collect()
    })
}

pub fn def_by_id(id: &str) -> Option<ShortcutDef> {
    DEFS.iter().copied().find(|d| d.id == id)
}

pub fn any_changed() -> bool {
    with_store(|guard| !guard.overrides.is_empty())
}

pub fn conflict(id: &str, combo: &str) -> Option<ShortcutItem> {
    with_store(|guard| {
        for &def in DEFS {
            if def.id == id {
                continue;
            }
            let cur = if !def.fixed && guard.overrides.contains_key(def.id) {
                guard.overrides.get(def.id).cloned().flatten()
            } else {
                Some(def.default_combo.to_string())
            };
            if cur
                .as_deref()
                .is_some_and(|c| c.eq_ignore_ascii_case(combo))
            {
                let changed = cur.as_deref() != Some(def.default_combo);
                return Some(ShortcutItem {
                    def,
                    combo: cur,
                    changed,
                });
            }
        }
        None
    })
}

pub fn set_combo(id: &str, combo: Option<String>) {
    let Some(def) = def_by_id(id) else {
        return;
    };
    if def.fixed {
        return;
    }
    with_store_mut(|guard| {
        if combo.as_deref() == Some(def.default_combo) {
            guard.overrides.remove(id);
        } else {
            guard.overrides.insert(id.to_string(), combo);
        }
    });
    crate::desktop::sync_global_bindings();
}

pub fn reset_one(id: &str) {
    with_store_mut(|guard| {
        guard.overrides.remove(id);
    });
    crate::desktop::sync_global_bindings();
}

pub fn reset_all() {
    with_store_mut(|guard| {
        guard.overrides.clear();
    });
    crate::desktop::sync_global_bindings();
}

pub fn background_enabled() -> bool {
    with_store(|guard| guard.background)
}

pub fn set_background(on: bool) {
    with_store_mut(|guard| {
        guard.background = on;
    });
    crate::desktop::sync_global_bindings();
}

/// Match an incoming key combo (case-insensitive) against active non-fixed/non-composer shortcuts.
pub fn resolve_action(combo: &str) -> Option<&'static str> {
    with_store(|guard| {
        for &def in DEFS {
            if def.fixed || def.composer {
                continue;
            }
            let cur = if guard.overrides.contains_key(def.id) {
                guard.overrides.get(def.id).cloned().flatten()
            } else {
                Some(def.default_combo.to_string())
            };
            if cur
                .as_deref()
                .is_some_and(|c| c.eq_ignore_ascii_case(combo))
            {
                return Some(def.id);
            }
        }
        None
    })
}
