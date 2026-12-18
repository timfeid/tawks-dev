//! Real Tawks workflow host powered by `forma-workflow` (`WorkflowResource`).
//! Live-API + WebSocket `/events` push updates + non-blocking background worker threads!
//! Falls back gracefully to local Postgres snapshots only when no live API is reachable.

use crate::events::LiveWorkflowEvent;
use forma_core::{
    create_effect, create_signal, el_col, el_icon, el_input, el_row, el_scroll, el_text, with_ui,
    Align, Color, Corners, Edges, Justify, NodeId, Overflow, Size, StylePatch, StyleRule,
    StyleSheet, VariantBlock,
};
use forma_workflow::{
    mount_workflow_reactive, VisualDisplay, WorkflowActionHandler, WorkflowDefinition,
    WorkflowDisplay, WorkflowResource, WorkflowVisual,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct LoadedWorkflow {
    pub workflow_id: String,
    pub instance_id: String,
    pub current_node_id: String,
    pub definition: WorkflowDefinition,
    pub responses: HashMap<String, Value>,
}

#[derive(Deserialize)]
struct PgWorkflowRow {
    workflow_id: String,
    instance_id: String,
    current_node_id: String,
    definition_json: WorkflowDefinition,
    responses_json: HashMap<String, Value>,
}

struct FallbackCatalog {
    by_workflow_id: HashMap<String, LoadedWorkflow>,
}

static FALLBACK_CATALOG: OnceLock<FallbackCatalog> = OnceLock::new();
static ACTIVE_INSTANCE_TRACKER: OnceLock<Mutex<Option<(String, Option<(String, String)>)>>> =
    OnceLock::new();
static EMBEDDED_UPDATE_SINKS: OnceLock<
    Mutex<HashMap<String, Box<dyn Fn(LiveWorkflowEvent) + Send + 'static>>>,
> = OnceLock::new();
static REQ_SEQ: AtomicU64 = AtomicU64::new(1);

fn register_embedded_sink(
    instance_id: String,
    sink: impl Fn(LiveWorkflowEvent) + Send + 'static,
) {
    if let Ok(mut map) = EMBEDDED_UPDATE_SINKS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        if map.len() > 64 {
            map.clear();
        }
        map.insert(instance_id, Box::new(sink));
    }
}

fn unregister_embedded_sink(instance_id: &str) {
    if instance_id.is_empty() {
        return;
    }
    if let Ok(mut map) = EMBEDDED_UPDATE_SINKS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        map.remove(instance_id);
    }
}

pub fn dispatch_embedded_ws_event(ev: &LiveWorkflowEvent) -> bool {
    let target_id = match ev {
        LiveWorkflowEvent::Updated(wf) => wf.instance_id.as_str(),
        LiveWorkflowEvent::TileUpdate { workflow_id, .. } => workflow_id.as_str(),
    };
    if let Ok(map) = EMBEDDED_UPDATE_SINKS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
    {
        if let Some(sink) = map.get(target_id) {
            sink(ev.clone());
            return true;
        }
    }
    false
}

fn is_sync_mode() -> bool {
    cfg!(test) || std::env::var("FORMA_SCREENSHOT").is_ok()
}

fn load_fallback_catalog() -> &'static FallbackCatalog {
    FALLBACK_CATALOG.get_or_init(|| {
        let mut map = HashMap::new();
        let sql = r#"
            SELECT COALESCE(json_agg(row_to_json(t)), '[]'::json)::text FROM (
              SELECT DISTINCT ON (wi.workflow_id)
                     wi.workflow_id,
                     wi.instance_id,
                     wi.current_node_id,
                     v.definition_json,
                     wi.responses_json
              FROM workflow_instances wi
              JOIN workflow_definition_versions v
                ON v.workflow_uid::text = wi.definition_ref_json->>'definition_uid'
               AND v.version = (wi.definition_ref_json->>'version')::int
              WHERE wi.status IN ('active', 'waiting')
                AND wi.workflow_id <> 'wf-error-'
              ORDER BY wi.workflow_id, length(wi.responses_json::text) DESC, wi.updated_at DESC
            ) t;
        "#;
        if let Some(raw) = crate::stack::psql_query(crate::stack::workflows_db_url(), sql) {
            if let Ok(rows) = serde_json::from_str::<Vec<Value>>(&raw) {
                for row_val in rows {
                    if let Ok(row) = serde_json::from_value::<PgWorkflowRow>(row_val) {
                        map.insert(
                            row.workflow_id.clone(),
                            LoadedWorkflow {
                                workflow_id: row.workflow_id,
                                instance_id: row.instance_id,
                                current_node_id: row.current_node_id,
                                definition: row.definition_json,
                                responses: row.responses_json,
                            },
                        );
                    }
                }
            }
        }
        FallbackCatalog {
            by_workflow_id: map,
        }
    })
}

pub fn is_workflow_channel(channel: &str) -> bool {
    is_workflow_channel_in_hub("", channel)
}

pub fn is_workflow_channel_in_hub(hub: &str, channel: &str) -> bool {
    if matches!(
        channel,
        "Store"
            | "Medals"
            | "Trophies"
            | "Profile"
            | "Schedule"
            | "Requests"
            | "Builder"
            | "Notes"
            | "Lobby"
            | "Voice"
    ) {
        return false;
    }
    if crate::is_arcade_channel(hub, channel) {
        return false;
    }
    if let Some(meta) = crate::lookup_channel_meta_in_hub(hub, channel) {
        if meta.is_dm || meta.ch_type == "game" || meta.ch_type == "multi_media" {
            return false;
        }
        // Web parity (`channel.svelte:21`): channels with a custom page workflow (such as NHL/NFL
        // team hubs `wf-nhl_team_hub-hockey`, which have `type == "chat"` AND a team hub workflow
        // with Overview/Roster/Schedule/Cap/Chat tabs) mount inside `WorkflowHost`, while plain
        // chat channels (`wf-channel.chat-` or no workflow) mount `ChatPane` directly.
        if meta
            .workflow_id
            .as_deref()
            .is_some_and(|w| !w.is_empty() && !w.starts_with("wf-channel.chat"))
        {
            return true;
        }
        if meta.ch_type == "chat" {
            return false;
        }
        if matches!(meta.ch_type.as_str(), "tiles" | "feed" | "post") {
            return true;
        }
    }
    matches!(
        channel,
        "Scoreboard"
            | "Tonight"
            | "Standings"
            | "News"
            | "Fantasy"
            | "Fantasy Line Change"
            | "Pick'em"
            | "Leaderboard"
            | "Get the game"
            | "PuckLab Online"
            | "Videos"
            | "Leaders"
            | "All news"
            | "World"
            | "Politics"
            | "Tech"
            | "Entertainment"
            | "Business"
            | "Sports"
            | "Newsletters"
            | "Good news"
            | "Linkup"
            | "Earworm"
            | "Dots"
            | "Wordwheel"
            | "Snakebite"
            | "Railyard"
            | "Trivia"
            | "Changelog"
            | "About"
            | "Retirement"
            | "This Week"
            | "Picks"
            | "Lineup"
            | "Survivor"
            | "Me"
            | "Plan the week"
            | "Recipe scaler"
            | "Pan converter"
            | "Baker's percentages"
            | "Sourdough planner"
            | "Substitutions"
            | "Home"
            | "Status"
            | "Start here"
            | "Presidents"
            | "Power"
            | "Money"
            | "Life"
            | "Justice"
    )
}

#[allow(dead_code)]
pub fn live_or_postgres_workflow_available() -> bool {
    crate::stack::is_live_api() || !load_fallback_catalog().by_workflow_id.is_empty()
}

fn titlebar_icon_for_channel(ch: &str) -> String {
    if let Some(meta) = crate::lookup_channel_meta(ch) {
        if !meta.icon.is_empty() {
            return meta.icon;
        }
    }
    match ch {
        "Standings" => "list-ordered",
        "Tonight" | "Scoreboard" | "This Week" => "zap",
        "News" | "All news" | "Top stories" => "newspaper",
        "Pick'em" | "Picks" => "badge-check",
        "Fantasy Line Change" | "Leaderboard" | "Sports" => "trophy",
        "Lineup" => "users",
        "Survivor" => "flame",
        "Me" => "user",
        "Changelog" => "sparkles",
        "Linkup" => "puzzle",
        "Earworm" => "music",
        "Dots" | "Wordwheel" | "Snakebite" | "Railyard" | "Trivia" => "gamepad-2",
        "Plan the week" => "utensils",
        "About" | "Start here" => "book-open",
        "Retirement" => "chart-line",
        _ => "sparkles",
    }
    .into()
}

fn fallback_workflow(channel: &str, wf_id: &str) -> WorkflowResource {
    let icon = titlebar_icon_for_channel(channel);
    let mut inputs = HashMap::new();
    inputs.insert("channel".into(), json!(channel));
    inputs.insert("workflow_id".into(), json!(wf_id));
    let is_embedded_builtin = wf_id.starts_with("wf-") && channel == wf_id;
    let visuals = if is_embedded_builtin {
        // Exact `embedded-workflow.svelte:143-146` compact horizontal error bar (`Workflow not found` | `[Retry]`)
        vec![WorkflowVisual {
            id: "offline".into(),
            display: VisualDisplay::Page {
                width: forma_workflow::PageWidth::Full,
                content: vec![WorkflowDisplay {
                    class: "flex items-center justify-between gap-3 rounded-xl border border-white/10 bg-white/[0.02] p-4".into(),
                    mark: None,
                    r#type: forma_workflow::DisplayType::Stack {
                        direction: forma_workflow::FlexDirection::Row,
                        gap: forma_workflow::Gap::default(),
                        align: forma_workflow::Align::Center,
                        justify: forma_workflow::Justify::Between,
                        wrap: false,
                        content: vec![
                            WorkflowDisplay::text("text-sm text-neutral-400", "Workflow not found"),
                            WorkflowDisplay {
                                class: String::new(),
                                mark: None,
                                r#type: forma_workflow::DisplayType::Button {
                                    content: vec![WorkflowDisplay::text("text-sm font-medium text-white", "Retry")],
                                    input_map: None,
                                    action_id: Some("__retry".into()),
                                    variant: Some("secondary".into()),
                                    size: Some("sm".into()),
                                    r#type: forma_workflow::ButtonType::Button,
                                },
                            },
                        ],
                    },
                }],
                center: false,
                backdrop: forma_workflow::BackdropTone::Default,
                typeface: None,
                accent: None,
            },
        }]
    } else {
        vec![WorkflowVisual {
            id: "offline".into(),
            display: VisualDisplay::Page {
                width: forma_workflow::PageWidth::Narrow,
                content: vec![WorkflowDisplay {
                    class: String::new(),
                    mark: None,
                    r#type: forma_workflow::DisplayType::Empty {
                        icon: Some("refresh-cw".into()),
                        title: format!("Couldn't load {channel}"),
                        body: Some(
                            "The Tawks server didn't return this channel right now. Click Retry to reconnect or refresh your session."
                                .into(),
                        ),
                        loading: false,
                        actions: vec![WorkflowDisplay {
                            class: String::new(),
                            mark: None,
                            r#type: forma_workflow::DisplayType::Button {
                                content: vec![WorkflowDisplay::text("text-sm font-medium text-white", "Retry")],
                                input_map: None,
                                action_id: Some("__retry".into()),
                                variant: Some("primary".into()),
                                size: Some("sm".into()),
                                r#type: forma_workflow::ButtonType::Button,
                            },
                        }],
                    },
                }],
                center: false,
                backdrop: forma_workflow::BackdropTone::Default,
                typeface: None,
                accent: None,
            },
        }]
    };
    WorkflowResource {
        instance_id: format!("offline-{wf_id}"),
        workflow_id: wf_id.into(),
        user_id: "dazed".into(),
        status: "offline".into(),
        waiting: false,
        updated_at: String::new(),
        inputs,
        host_title: if is_embedded_builtin { None } else { Some((icon, channel.to_string())) },
        visuals,
    }
}

fn friendly_loading_meta(channel_or_id: &str) -> (String, String) {
    let raw = channel_or_id.trim();
    let lower = raw.to_ascii_lowercase();
    if lower.contains("prediction") {
        return ("sparkles".into(), "Warming up Predictions".into());
    }
    if lower.contains("watch_party") || lower.contains("watch-party") {
        return ("tv".into(), "Tuning in Watch Party".into());
    }
    if lower.contains("bracket") {
        return ("trophy".into(), "Setting up the Bracket".into());
    }
    if lower.contains("encore") || lower.contains("karaoke") {
        return ("mic".into(), "Warming up the mic".into());
    }
    if lower.contains("news") {
        return ("newspaper".into(), "Gathering the latest".into());
    }
    if lower.contains("tonight") || lower.contains("hockey") || lower.contains("nhl") {
        return ("zap".into(), "Dropping the puck".into());
    }
    if lower.contains("fantasy") {
        return ("trophy".into(), "Checking the roster".into());
    }
    if lower.contains("linkup") || lower.contains("connections") || lower.contains("railyard") || lower.contains("game") {
        return ("gamepad-2".into(), "Dealing the board".into());
    }
    // Never show raw workflow IDs (`wf-...`), UUIDs, or underscore slugs to the user!
    let looks_internal = raw.is_empty()
        || lower.starts_with("wf-")
        || lower.starts_with("wf_")
        || (raw.len() >= 28 && raw.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
        || (raw.contains('_') && !raw.contains(' '));
    if looks_internal {
        ("ghost".into(), String::new())
    } else {
        let icon = titlebar_icon_for_channel(raw);
        (icon, format!("Opening {raw}"))
    }
}

fn loading_workflow(channel: &str) -> WorkflowResource {
    let (icon, fun_title) = friendly_loading_meta(channel);
    let host_name = if fun_title.is_empty() {
        None
    } else {
        Some((icon.clone(), channel.to_string()))
    };
    WorkflowResource {
        instance_id: format!("loading-{channel}"),
        workflow_id: String::new(),
        user_id: "dazed".into(),
        status: "loading".into(),
        waiting: true,
        updated_at: String::new(),
        inputs: HashMap::new(),
        host_title: host_name.filter(|(_, name)| {
            let l = name.to_ascii_lowercase();
            !l.starts_with("wf-") && !l.starts_with("wf_") && !(name.len() >= 28 && name.chars().all(|c| c.is_ascii_hexdigit() || c == '-'))
        }),
        visuals: vec![WorkflowVisual {
            id: "loading".into(),
            display: VisualDisplay::Page {
                width: forma_workflow::PageWidth::Narrow,
                content: vec![WorkflowDisplay {
                    class: String::new(),
                    mark: None,
                    r#type: forma_workflow::DisplayType::Empty {
                        icon: Some(icon),
                        title: fun_title,
                        body: None,
                        loading: true,
                        actions: Vec::new(),
                    },
                }],
                center: true,
                backdrop: forma_workflow::BackdropTone::Default,
                typeface: None,
                accent: None,
            },
        }],
    }
}

fn hydrate_attached_workflows(raw: &Value, res: &mut WorkflowResource) -> Option<WorkflowResource> {
    let attached = raw.get("attached_workflows")?.as_object()?;
    let mut active_replacement: Option<WorkflowResource> = None;
    for (wf_key, child_summary) in attached {
        let Some(child_id) = child_summary.get("instance_id").and_then(|v| v.as_str()) else {
            continue;
        };
        if child_id.is_empty() {
            continue;
        }
        let Some(full_val) = crate::stack::find_workflow(child_id) else {
            continue;
        };
        let status = full_val
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if matches!(status, "completed" | "failed" | "cancelled") {
            continue;
        }
        let inject = full_val.get("inject");
        let is_tile_or_modal = inject
            .and_then(|v| v.as_object())
            .is_some_and(|obj| obj.contains_key("Tile") || obj.contains_key("Modal"));
        if is_tile_or_modal {
            let child_wf_id = full_val
                .get("workflow_id")
                .and_then(|v| v.as_str())
                .unwrap_or(wf_key.as_str());
            res.inputs
                .insert(format!("__attached::{wf_key}"), full_val.clone());
            if child_wf_id != wf_key {
                res.inputs
                    .insert(format!("__attached::{child_wf_id}"), full_val);
            }
        } else if active_replacement.is_none() {
            if let Ok(child_res) = serde_json::from_value::<WorkflowResource>(full_val) {
                active_replacement = Some(child_res);
            }
        }
    }
    active_replacement
}

static LAST_REUSED_WORKFLOW: OnceLock<Mutex<Option<(String, String, String, Option<String>)>>> =
    OnceLock::new();

fn feed_title_of(res: &WorkflowResource) -> Option<String> {
    res.inputs
        .get("feed_title")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn load_live_resource_blocking(hub: &str, channel: &str) -> Option<WorkflowResource> {
    load_live_resource_blocking_seq(hub, channel, None)
}

fn load_live_resource_blocking_seq(
    hub: &str,
    channel: &str,
    expected_seq: Option<u64>,
) -> Option<WorkflowResource> {
    let icon = titlebar_icon_for_channel(channel);
    let meta = crate::lookup_channel_meta_in_hub(hub, channel)?;
    let prev_loaded = LAST_REUSED_WORKFLOW
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| g.clone());

    // Web parity (`workflow.svelte:93`): ALWAYS start a fresh page workflow first for ALL
    // channel workflow types (`tiles`, `feed`, `post`) so Hockey/NHL channels never show stale
    // resumed instances from earlier days; `start_channel_page_workflow` falls back to
    // `start_channel_workflow` automatically if needed.
    let mut val = crate::stack::start_channel_page_workflow(&meta.channel_id)?;
    let mut res: WorkflowResource = serde_json::from_value(val.clone()).ok()?;

    // Singleton channel workflows (e.g. `wf-feed-bot` shared across `news/All news`, `news/World`,
    // `news/Politics`, `kta/*`) reuse the same `instance_id` and update `responses` asynchronously
    // via a bot server action (~300-1200ms). Detect stale responses from the previous channel and
    // keep the Loading state visible while polling until the new channel's data lands!
    let init_updated = res.updated_at.clone();
    let init_title = feed_title_of(&res);
    let reused_other_channel = prev_loaded.as_ref().is_some_and(|(piid, pch, pupd, ptitle)| {
        *piid == res.instance_id
            && *pch != meta.channel_id
            && (res.updated_at == *pupd || (init_title.is_some() && init_title == *ptitle))
    });
    let title_mismatch_stale = init_title.as_deref().is_some_and(|ft| {
        let fl = ft.to_ascii_lowercase();
        let cl = channel.to_ascii_lowercase();
        fl != cl && fl != "news" && !cl.contains(&fl) && !fl.contains(&cl)
    });
    let needs_settle =
        res.visuals.is_empty() || reused_other_channel || title_mismatch_stale;

    if needs_settle && !res.instance_id.is_empty() {
        let iid = res.instance_id.clone();
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_millis(5_000) {
            if let Some(seq) = expected_seq {
                if REQ_SEQ.load(Ordering::Relaxed) != seq {
                    return None;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
            let Some(polled_val) = crate::stack::find_workflow(&iid) else {
                continue;
            };
            let Ok(polled_res) = serde_json::from_value::<WorkflowResource>(polled_val.clone())
            else {
                continue;
            };
            let polled_title = feed_title_of(&polled_res);
            let updated_changed =
                !polled_res.updated_at.is_empty() && polled_res.updated_at != init_updated;
            let title_changed = polled_title != init_title && polled_title.is_some();
            let title_matches = polled_title.as_deref().is_some_and(|ft| {
                let fl = ft.to_ascii_lowercase();
                let cl = channel.to_ascii_lowercase();
                fl == cl || cl.contains(&fl) || fl.contains(&cl)
            });
            val = polled_val;
            res = polled_res;
            if title_matches || (updated_changed && (res.waiting || title_changed)) {
                break;
            }
        }
    }

    if let Ok(mut g) = LAST_REUSED_WORKFLOW.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some((
            res.instance_id.clone(),
            meta.channel_id.clone(),
            res.updated_at.clone(),
            feed_title_of(&res),
        ));
    }

    if let Some(mut active_child) = hydrate_attached_workflows(&val, &mut res) {
        active_child.host_title = Some((icon, channel.to_string()));
        return Some(active_child);
    }
    res.host_title = Some((icon, channel.to_string()));
    Some(res)
}

fn clear_active_instance() {
    if let Ok(mut g) = ACTIVE_INSTANCE_TRACKER.get_or_init(|| Mutex::new(None)).lock() {
        *g = None;
    }
}

fn track_active_instance(res: &WorkflowResource) {
    if let Ok(mut g) = ACTIVE_INSTANCE_TRACKER.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some((res.instance_id.clone(), res.host_title.clone()));
    }
}

struct ActiveWorkflowState {
    hub: String,
    channel: String,
    live_resource: Option<WorkflowResource>,
    fallback: Option<LoadedWorkflow>,
    node_id: String,
    responses: HashMap<String, Value>,
}

impl ActiveWorkflowState {
    fn for_channel(hub: &str, channel: &str) -> Self {
        let meta = crate::lookup_channel_meta_in_hub(hub, channel);
        if let Some(m) = &meta {
            crate::events::set_active_location(Some(m.niche_id.clone()), Some(m.channel_id.clone()));
        }

        if let Some(res) = load_live_resource_blocking(hub, channel) {
            track_active_instance(&res);
            return Self {
                hub: hub.to_string(),
                channel: channel.to_string(),
                live_resource: Some(res),
                fallback: None,
                node_id: String::new(),
                responses: HashMap::new(),
            };
        }

        let wf_id = meta
            .and_then(|m| m.workflow_id)
            .unwrap_or_else(|| match channel {
                "Standings" => "wf-nhl_standings_workflow-hockey".into(),
                "Scoreboard" | "Tonight" => "wf-nhl_tonight-hockey".into(),
                "Pick'em" => "wf-hockey_pickem-hockey".into(),
                "Fantasy Line Change" | "Fantasy" => "wf-fourlines-hockey".into(),
                "News" => "wf-all_feed-hockey".into(),
                "Linkup" => "wf-connections-bot".into(),
                _ => "wf-nhl_tonight-hockey".into(),
            });

        // In live API mode (outside unit tests), never fall back to stale local Postgres fixtures —
        // surface an honest Retry card if the live API failed to return this channel's workflow.
        if crate::stack::is_live_api() && !cfg!(test) {
            return Self {
                hub: hub.to_string(),
                channel: channel.to_string(),
                live_resource: None,
                fallback: None,
                node_id: String::new(),
                responses: HashMap::new(),
            };
        }

        if let Some(lw) = load_fallback_catalog().by_workflow_id.get(&wf_id).cloned() {
            let node_id = lw.current_node_id.clone();
            let responses = lw.responses.clone();
            Self {
                hub: hub.to_string(),
                channel: channel.to_string(),
                live_resource: None,
                fallback: Some(lw),
                node_id,
                responses,
            }
        } else {
            Self {
                hub: hub.to_string(),
                channel: channel.to_string(),
                live_resource: None,
                fallback: None,
                node_id: String::new(),
                responses: HashMap::new(),
            }
        }
    }

    fn build_resource(&self) -> WorkflowResource {
        if let Some(res) = &self.live_resource {
            return res.clone();
        }
        if let Some(lw) = &self.fallback {
            let mut res = lw.definition.into_resource(
                &lw.instance_id,
                &lw.workflow_id,
                &self.node_id,
                &self.responses,
            );
            res.host_title = Some((titlebar_icon_for_channel(&self.channel), self.channel.clone()));
            res
        } else {
            fallback_workflow(&self.channel, "")
        }
    }

    fn apply_action_blocking(&mut self, action_id: &str, payload: &HashMap<String, Value>) {
        if let Some((instance_id, host_title, prev_updated_at)) = self
            .live_resource
            .as_ref()
            .map(|cur| (cur.instance_id.clone(), cur.host_title.clone(), cur.updated_at.clone()))
        {
            if !action_id.starts_with("__") {
                if crate::stack::dispatch_live_workflow_action(&instance_id, action_id, payload) {
                    for delay in [40u64, 60, 80, 120, 160, 220] {
                        std::thread::sleep(Duration::from_millis(delay));
                        if let Some(val) = crate::stack::find_workflow(&instance_id) {
                            if let Ok(mut updated) = serde_json::from_value::<WorkflowResource>(val) {
                                updated.host_title = host_title.clone();
                                let settled =
                                    !updated.waiting && updated.updated_at != prev_updated_at;
                                self.live_resource = Some(updated);
                                if settled {
                                    break;
                                }
                            }
                        }
                    }
                    return;
                }
            }
        }

        if action_id == "__switch_node" || action_id == "set_view" || action_id == "st_view" {
            let target = payload
                .get("node")
                .or_else(|| payload.get("view"))
                .and_then(|v| v.as_str());
            if let (Some(t), Some(lw)) = (target, &self.fallback) {
                if lw.definition.nodes.contains_key(t) {
                    self.node_id = t.to_string();
                }
            }
            return;
        }
        for (k, v) in payload {
            self.responses.insert(k.clone(), v.clone());
        }
    }
}

pub struct WorkflowHost;

pub struct WorkflowHostProps {
    pub active_hub: forma_core::Signal<String>,
    pub active_channel: forma_core::Signal<String>,
    pub messages: forma_core::Signal<Vec<crate::ChatMsg>>,
    pub echo_chamber: forma_core::Signal<bool>,
    pub compact_mode: forma_core::Signal<bool>,
    pub show_userlist: forma_core::Signal<bool>,
    pub search_open: forma_core::Signal<bool>,
    pub settings_open: forma_core::Signal<bool>,
    pub settings_tab: forma_core::Signal<String>,
    pub session_rev: forma_core::Signal<u64>,
}

impl WorkflowHost {
    pub fn mount(props: WorkflowHostProps) -> NodeId {
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: WorkflowHostProps) -> NodeId {
        with_ui(|ui| {
            ui.register_sheet(StyleSheet {
                rules: vec![StyleRule {
                    class: "WorkflowHost::pane",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        bg: forma_core::resolve_token("tawks.bg"),
                        radius: Some(forma_core::Corners::new(0.0, 8.0, 0.0, 0.0)),
                        overflow: Some(forma_core::Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                }],
            });
        });

        let pane = el_col();
        with_ui(|ui| {
            ui.add_class(pane, "WorkflowHost::pane");
            ui.append_child(parent, pane);
        });

        // Register embedded Chat renderer so workflows with `VisualDisplay::Chat` (like NHL/NFL
        // Team Hubs' Chat tab) mount the real interactive `ChatPane` right inside the workflow.
        {
            let ch_hub = props.active_hub;
            let ch_chan = props.active_channel;
            let ch_msgs = props.messages;
            let ch_echo = props.echo_chamber;
            let ch_compact = props.compact_mode;
            let ch_ul = props.show_userlist;
            let ch_search = props.search_open;
            let ch_set_open = props.settings_open;
            let ch_set_tab = props.settings_tab;
            forma_workflow::set_chat_embed_renderer(Rc::new(move |slot, _chat_id| {
                crate::ChatPane::mount_into(
                    slot,
                    crate::ChatPaneProps {
                        active_hub: ch_hub,
                        active_channel: ch_chan,
                        messages: ch_msgs,
                        echo_chamber: ch_echo,
                        compact_mode: ch_compact,
                        show_userlist: ch_ul,
                        search_open: ch_search,
                        settings_open: ch_set_open,
                        settings_tab: ch_set_tab,
                    },
                );
                true
            }));
        }

        let initial_hub = props.active_hub.get_untracked();
        let initial_ch = props.active_channel.get_untracked();
        let (state_cell, wf_sig) = if is_sync_mode() {
            let st = ActiveWorkflowState::for_channel(&initial_hub, &initial_ch);
            let res = st.build_resource();
            (Rc::new(RefCell::new(st)), create_signal(res))
        } else {
            // Never block the UI thread on mount: show the Loading state immediately and let
            // the channel-load effect below fetch the live workflow on a background thread!
            clear_active_instance();
            let st = ActiveWorkflowState {
                hub: String::new(),
                channel: String::new(),
                live_resource: None,
                fallback: None,
                node_id: String::new(),
                responses: HashMap::new(),
            };
            (
                Rc::new(RefCell::new(st)),
                create_signal(loading_workflow(&initial_ch)),
            )
        };

        // Wire live WebSocket `/events` push updates (`workflow_updated`, `tile_update`) straight to `wf_sig`!
        let latest_pushed: Arc<Mutex<Option<WorkflowResource>>> = Arc::new(Mutex::new(None));
        let pushed_for_ws = latest_pushed.clone();
        let ws_rev = create_signal(0u64);
        crate::events::set_workflow_listener(move |ev| {
            let _ = dispatch_embedded_ws_event(&ev);
            let active = ACTIVE_INSTANCE_TRACKER
                .get_or_init(|| Mutex::new(None))
                .lock()
                .ok()
                .and_then(|g| g.clone());
            let Some((active_iid, host_title)) = active else {
                return;
            };
            match ev {
                LiveWorkflowEvent::Updated(mut wf) => {
                    if wf.instance_id == active_iid {
                        wf.host_title = host_title;
                        if let Ok(mut g) = pushed_for_ws.lock() {
                            *g = Some(wf);
                        }
                        forma_core::post_ui_task(move || {
                            ws_rev.update(|v| *v = v.wrapping_add(1));
                        });
                    }
                }
                LiveWorkflowEvent::TileUpdate {
                    workflow_id,
                    updates,
                    ..
                } => {
                    if workflow_id == active_iid {
                        let pushed_c = pushed_for_ws.clone();
                        forma_core::post_ui_task(move || {
                            let Some(mut cur) = wf_sig.try_get() else {
                                return;
                            };
                            for (k, v) in updates {
                                cur.inputs.insert(k, v);
                            }
                            if let Ok(mut g) = pushed_c.lock() {
                                *g = Some(cur);
                            }
                            ws_rev.update(|v| *v = v.wrapping_add(1));
                        });
                    }
                }
            }
        });

        let state_for_ws = state_cell.clone();
        let pushed_for_eff = latest_pushed.clone();
        create_effect(move || {
            let rev = ws_rev.get();
            if rev == 0 {
                return;
            }
            if let Some(wf) = pushed_for_eff.lock().ok().and_then(|mut g| g.take()) {
                let unchanged = state_for_ws
                    .borrow()
                    .live_resource
                    .as_ref()
                    .is_some_and(|prev| {
                        prev.instance_id == wf.instance_id
                            && !prev.updated_at.is_empty()
                            && prev.updated_at == wf.updated_at
                            && prev.waiting == wf.waiting
                            && prev.visuals.len() == wf.visuals.len()
                            && prev.inputs == wf.inputs
                    });
                if !unchanged {
                    state_for_ws.borrow_mut().live_resource = Some(wf.clone());
                    wf_sig.set(wf);
                }
            }
        });

        // Switch workflow when sidebar hub or channel changes (async non-blocking in GUI mode!)
        let state_for_eff = state_cell.clone();
        let hub_sig_eff = props.active_hub;
        let channel_sig = props.active_channel;
        let pending_load: Arc<Mutex<Option<(u64, String, String, WorkflowResource)>>> =
            Arc::new(Mutex::new(None));
        let load_rev = create_signal(0u64);

        let state_for_load = state_cell.clone();
        let pending_for_load = pending_load.clone();
        create_effect(move || {
            let rev = load_rev.get();
            if rev == 0 {
                return;
            }
            if let Some((seq, hub_name, ch_name, res)) =
                pending_for_load.lock().ok().and_then(|mut g| g.take())
            {
                if seq == REQ_SEQ.load(Ordering::Relaxed) {
                    track_active_instance(&res);
                    let mut st = state_for_load.borrow_mut();
                    let unchanged = st.hub == hub_name
                        && st.channel == ch_name
                        && st.live_resource.as_ref().is_some_and(|prev| {
                            prev.instance_id == res.instance_id
                                && !prev.updated_at.is_empty()
                                && prev.updated_at == res.updated_at
                                && prev.waiting == res.waiting
                                && prev.visuals.len() == res.visuals.len()
                                && prev.inputs == res.inputs
                        });
                    st.hub = hub_name;
                    st.channel = ch_name;
                    if !unchanged {
                        st.live_resource = Some(res.clone());
                        drop(st);
                        wf_sig.set(res);
                    }
                }
            }
        });

        let pending_for_ch = pending_load.clone();
        let session_rev_eff = props.session_rev;
        let last_session_rev = Rc::new(RefCell::new(session_rev_eff.get_untracked()));
        create_effect(move || {
            let hub = hub_sig_eff.get();
            let ch = channel_sig.get();
            let srev = session_rev_eff.get();
            let session_changed = {
                let mut prev = last_session_rev.borrow_mut();
                if *prev != srev {
                    *prev = srev;
                    true
                } else {
                    false
                }
            };
            let same = !session_changed && {
                let st = state_for_eff.borrow();
                st.hub == hub && st.channel == ch
            };
            if same {
                return;
            }
            let seq = REQ_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
            if is_sync_mode() {
                let next_res = {
                    let mut st = state_for_eff.borrow_mut();
                    *st = ActiveWorkflowState::for_channel(&hub, &ch);
                    st.build_resource()
                };
                wf_sig.set(next_res);
            } else {
                {
                    let mut st = state_for_eff.borrow_mut();
                    st.hub = hub.clone();
                    st.channel = ch.clone();
                }
                if let Some(meta) = crate::lookup_channel_meta_in_hub(&hub, &ch) {
                    crate::events::set_active_location(
                        Some(meta.niche_id),
                        Some(meta.channel_id),
                    );
                }
                clear_active_instance();
                wf_sig.set(loading_workflow(&ch));
                let slot = pending_for_ch.clone();
                forma_core::spawn_bg(move || {
                    let res = load_live_resource_blocking_seq(&hub, &ch, Some(seq)).unwrap_or_else(|| {
                        let st = ActiveWorkflowState::for_channel(&hub, &ch);
                        st.build_resource()
                    });
                    if REQ_SEQ.load(Ordering::Relaxed) != seq {
                        return;
                    }
                    if let Ok(mut g) = slot.lock() {
                        *g = Some((seq, hub, ch, res));
                    }
                    forma_core::post_ui_task(move || {
                        load_rev.update(|v| *v = v.wrapping_add(1));
                    });
                });
            }
        });

        // Dispatch live workflow actions AND in-app `__link` navigation (async non-blocking in GUI mode!)
        let state_for_act = state_cell.clone();
        let hub_sig = props.active_hub;
        let ch_sig_nav = props.active_channel;
        let settings_open_sig = props.settings_open;
        let settings_tab_sig = props.settings_tab;
        let pending_for_act = pending_load.clone();
        let on_action: WorkflowActionHandler = Rc::new(move |action_id, payload| {
            if action_id == "__retry" {
                let (hub_name, ch_name) = {
                    let st = state_for_act.borrow();
                    (st.hub.clone(), st.channel.clone())
                };
                let seq = REQ_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
                if is_sync_mode() {
                    let _ = crate::stack::force_refresh_access_token(None);
                    let next_res = {
                        let mut st = state_for_act.borrow_mut();
                        *st = ActiveWorkflowState::for_channel(&hub_name, &ch_name);
                        st.build_resource()
                    };
                    wf_sig.set(next_res);
                } else {
                    wf_sig.set(loading_workflow(&ch_name));
                    let slot = pending_for_act.clone();
                    forma_core::spawn_bg(move || {
                        let _ = crate::stack::force_refresh_access_token(None);
                        let res = load_live_resource_blocking(&hub_name, &ch_name).unwrap_or_else(|| {
                            let st = ActiveWorkflowState::for_channel(&hub_name, &ch_name);
                            st.build_resource()
                        });
                        if let Ok(mut g) = slot.lock() {
                            *g = Some((seq, hub_name, ch_name, res));
                        }
                        forma_core::post_ui_task(move || {
                            load_rev.update(|v| *v = v.wrapping_add(1));
                        });
                    });
                }
                return;
            }
            if action_id == "__arcade_score" {
                if let (Some(game), Some(score)) = (
                    payload.get("game").and_then(|v| v.as_str()),
                    payload.get("score").and_then(|v| v.as_i64()),
                ) {
                    let g = game.to_string();
                    forma_core::spawn_bg(move || {
                        let _ = crate::stack::submit_arcade_score(&g, score);
                    });
                }
                return;
            }
            if action_id == "__share" {
                return;
            }
            if action_id == "__link" {
                if let Some(href) = payload.get("href").and_then(|v| v.as_str()) {
                    let p = href.split('?').next().unwrap_or(href).trim();
                    if p == "/login" || p == "/signup" || p.starts_with("/login/") || p.starts_with("/link") {
                        settings_tab_sig.set("account".into());
                        settings_open_sig.set(true);
                        return;
                    }
                    if let Some((hub, ch)) = crate::resolve_href_to_channel(href) {
                        hub_sig.set(hub);
                        ch_sig_nav.set(ch);
                        return;
                    }
                }
                return;
            }
            if is_sync_mode() {
                let next_res = {
                    let mut st = state_for_act.borrow_mut();
                    st.apply_action_blocking(&action_id, &payload);
                    st.build_resource()
                };
                wf_sig.set(next_res);
            } else {
                let (hub_name, ch_name, live_info) = {
                    let st = state_for_act.borrow();
                    (
                        st.hub.clone(),
                        st.channel.clone(),
                        st.live_resource.as_ref().map(|cur| {
                            (
                                cur.instance_id.clone(),
                                cur.host_title.clone(),
                                cur.updated_at.clone(),
                            )
                        }),
                    )
                };
                if let Some((instance_id, host_title, prev_updated_at)) = live_info {
                    // Silent persistence actions (e.g. Railyard debounced `save`) return empty
                    // UpdateResponses on the server — fire-and-forget so we never clobber local
                    // board state with a stale workflow re-mount!
                    if action_id == "save" {
                        let aid = action_id.clone();
                        let pl = payload.clone();
                        forma_core::spawn_bg(move || {
                            let _ = crate::stack::dispatch_live_workflow_action(
                                &instance_id,
                                &aid,
                                &pl,
                            );
                        });
                        return;
                    }
                    let seq = REQ_SEQ.load(Ordering::Relaxed);
                    let slot = pending_for_act.clone();
                    forma_core::spawn_bg(move || {
                        if crate::stack::dispatch_live_workflow_action(
                            &instance_id,
                            &action_id,
                            &payload,
                        ) {
                            let delays: &[u64] = if crate::events::is_connected() {
                                &[120, 220]
                            } else {
                                &[40, 60, 80, 120, 160, 220]
                            };
                            for &d in delays {
                                std::thread::sleep(Duration::from_millis(d));
                                if let Some(val) = crate::stack::find_workflow(&instance_id) {
                                    if let Ok(mut updated) =
                                        serde_json::from_value::<WorkflowResource>(val)
                                    {
                                        updated.host_title = host_title.clone();
                                        let settled = !updated.waiting
                                            && updated.updated_at != prev_updated_at;
                                        if let Ok(mut g) = slot.lock() {
                                            *g = Some((seq, hub_name.clone(), ch_name.clone(), updated));
                                        }
                                        forma_core::post_ui_task(move || {
                                            load_rev.update(|v| *v = v.wrapping_add(1));
                                        });
                                        if settled {
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    });
                } else {
                    let next_res = {
                        let mut st = state_for_act.borrow_mut();
                        st.apply_action_blocking(&action_id, &payload);
                        st.build_resource()
                    };
                    wf_sig.set(next_res);
                }
            }
        });

        mount_workflow_reactive(pane, wf_sig, on_action);
        pane
    }
}

/// Mounts a first-party built-in server workflow (e.g. `wf-settings-privacy-`, `wf-schedule-`,
/// `wf-notifications-inbox-`) directly inside any Forma container (`SettingsView`, `SchedulePane`,
/// `ChannelSidebar` notification popover).
///
/// Returns `true` when the live API served the workflow and mounted it, or `false` when offline /
/// unavailable so callers can gracefully render a local fallback.
fn strip_birthday_value(val: &mut Value) {
    match val {
        Value::Array(arr) => {
            arr.retain(|item| {
                if let Some(obj) = item.as_object() {
                    let is_block = obj.contains_key("Panel")
                        || obj.contains_key("Switch")
                        || obj.contains_key("Row")
                        || matches!(
                            obj.get("type").and_then(|v| v.as_str()),
                            Some("panel" | "switch" | "row")
                        );
                    if is_block {
                        let s = item.to_string().to_ascii_lowercase();
                        if s.contains("birthday") || s.contains("bday_") {
                            return false;
                        }
                    }
                }
                true
            });
            for item in arr.iter_mut() {
                strip_birthday_value(item);
            }
        }
        Value::Object(map) => {
            if let Some(Value::String(lead)) = map.get_mut("lead") {
                if lead.contains(", birthday,") {
                    *lead = lead.replace(", birthday,", ",");
                }
            }
            for (_, v) in map.iter_mut() {
                strip_birthday_value(v);
            }
        }
        _ => {}
    }
}

fn sanitize_embedded_workflow(workflow_id: &str, mut val: Value) -> Value {
    if workflow_id != "wf-settings-account-" && workflow_id != "wf-settings-privacy-" {
        return val;
    }
    if let Some(def) = val.get_mut("definition") {
        strip_birthday_value(def);
    }
    if let Some(resp) = val.get_mut("responses").and_then(|v| v.as_object_mut()) {
        if let Some(Value::Array(arr)) = resp.get_mut("friend_toggles") {
            arr.retain(|t| {
                let is_takeover = t.get("key").and_then(|v| v.as_str()) == Some("takeovers");
                let has_bday = t
                    .get("title")
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| s.to_ascii_lowercase().contains("birthday"));
                !is_takeover && !has_bday
            });
        }
    }
    val
}

pub fn mount_embedded_workflow(
    parent: NodeId,
    workflow_id: &str,
    input: Option<Value>,
    on_link: Option<Rc<dyn Fn(&str)>>,
) -> bool {
    if !crate::stack::is_live_api() {
        return false;
    }
    let Some(raw_val) = crate::stack::start_builtin_workflow(workflow_id, input.as_ref()) else {
        return false;
    };
    let val = sanitize_embedded_workflow(workflow_id, raw_val);
    let Ok(mut res) = serde_json::from_value::<WorkflowResource>(val) else {
        return false;
    };
    res.host_title = None;

    let wrap = el_col();
    with_ui(|ui| {
        if !ui.has_rule("EmbeddedWorkflow::wrap") {
            ui.register_sheet(StyleSheet {
                rules: vec![StyleRule {
                    class: "EmbeddedWorkflow::wrap",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                }],
            });
        }
        ui.add_class(wrap, "EmbeddedWorkflow::wrap");
        ui.append_child(parent, wrap);
    });

    let instance_id_init = res.instance_id.clone();
    let wf_sig = create_signal(res);

    let pending_ws: Arc<Mutex<Option<WorkflowResource>>> = Arc::new(Mutex::new(None));
    let ws_rev = create_signal(0u64);
    let pending_ws_sink = pending_ws.clone();
    let iid_cleanup = instance_id_init.clone();
    forma_core::on_cleanup(move || {
        unregister_embedded_sink(&iid_cleanup);
    });
    register_embedded_sink(instance_id_init.clone(), move |ev| match ev {
        LiveWorkflowEvent::Updated(mut wf) => {
            wf.host_title = None;
            if let Ok(mut g) = pending_ws_sink.lock() {
                *g = Some(wf);
            }
            forma_core::post_ui_task(move || {
                ws_rev.update(|v| *v = v.wrapping_add(1));
            });
        }
        LiveWorkflowEvent::TileUpdate { updates, .. } => {
            let slot = pending_ws_sink.clone();
            forma_core::post_ui_task(move || {
                let Some(mut cur) = wf_sig.try_get() else {
                    return;
                };
                for (k, v) in updates {
                    cur.inputs.insert(k, v);
                }
                if let Ok(mut g) = slot.lock() {
                    *g = Some(cur);
                }
                ws_rev.update(|v| *v = v.wrapping_add(1));
            });
        }
    });

    let pending_ws_eff = pending_ws.clone();
    create_effect(move || {
        let rev = ws_rev.get();
        if rev == 0 {
            return;
        }
        if let Some(wf) = pending_ws_eff.lock().ok().and_then(|mut g| g.take()) {
            wf_sig.set(wf);
        }
    });

    let pending_act: Arc<Mutex<Option<WorkflowResource>>> = Arc::new(Mutex::new(None));
    let act_rev = create_signal(0u64);
    let pending_act_eff = pending_act.clone();
    create_effect(move || {
        let rev = act_rev.get();
        if rev == 0 {
            return;
        }
        if let Some(wf) = pending_act_eff.lock().ok().and_then(|mut g| g.take()) {
            wf_sig.set(wf);
        }
    });

    let wf_id_owned = workflow_id.to_string();
    let input_owned = input;
    let on_action: WorkflowActionHandler = Rc::new(move |action_id, payload| {
        if action_id == "__share" {
            return;
        }
        if action_id == "__link" {
            if let Some(href) = payload.get("href").and_then(|v| v.as_str()) {
                if let Some(cb) = &on_link {
                    cb(href);
                }
            }
            return;
        }
        if action_id == "__retry" {
            if is_sync_mode() {
                if let Some(val) =
                    crate::stack::start_builtin_workflow(&wf_id_owned, input_owned.as_ref())
                {
                    if let Ok(mut refreshed) = serde_json::from_value::<WorkflowResource>(val) {
                        refreshed.host_title = None;
                        wf_sig.set(refreshed);
                    }
                }
            } else {
                let slot = pending_act.clone();
                let wf_id_bg = wf_id_owned.clone();
                let inp_bg = input_owned.clone();
                forma_core::spawn_bg(move || {
                    if let Some(val) =
                        crate::stack::start_builtin_workflow(&wf_id_bg, inp_bg.as_ref())
                    {
                        if let Ok(mut refreshed) = serde_json::from_value::<WorkflowResource>(val) {
                            refreshed.host_title = None;
                            if let Ok(mut g) = slot.lock() {
                                *g = Some(refreshed);
                            }
                            forma_core::post_ui_task(move || {
                                act_rev.update(|v| *v = v.wrapping_add(1));
                            });
                        }
                    }
                });
            }
            return;
        }
        let Some(cur) = wf_sig.try_get() else {
            return;
        };
        let iid = cur.instance_id.clone();
        let prev_updated = cur.updated_at.clone();
        if is_sync_mode() {
            if crate::stack::dispatch_live_workflow_action(&iid, &action_id, &payload) {
                for delay in [30u64, 50, 80, 120, 180] {
                    std::thread::sleep(Duration::from_millis(delay));
                    if let Some(val) = crate::stack::find_workflow(&iid) {
                        if let Ok(mut updated) = serde_json::from_value::<WorkflowResource>(val) {
                            updated.host_title = None;
                            let settled = !updated.waiting && updated.updated_at != prev_updated;
                            wf_sig.set(updated);
                            if settled {
                                break;
                            }
                        }
                    }
                }
            }
        } else {
            let slot = pending_act.clone();
            forma_core::spawn_bg(move || {
                if crate::stack::dispatch_live_workflow_action(&iid, &action_id, &payload) {
                    let delays: &[u64] = if crate::events::is_connected() {
                        &[80, 160]
                    } else {
                        &[30, 60, 100, 160, 220]
                    };
                    for &d in delays {
                        std::thread::sleep(Duration::from_millis(d));
                        if let Some(val) = crate::stack::find_workflow(&iid) {
                            if let Ok(mut updated) =
                                serde_json::from_value::<WorkflowResource>(val)
                            {
                                updated.host_title = None;
                                let settled =
                                    !updated.waiting && updated.updated_at != prev_updated;
                                if let Ok(mut g) = slot.lock() {
                                    *g = Some(updated);
                                }
                                forma_core::post_ui_task(move || {
                                    act_rev.update(|v| *v = v.wrapping_add(1));
                                });
                                if settled {
                                    break;
                                }
                            }
                        }
                    }
                }
            });
        }
    });

    mount_workflow_reactive(wrap, wf_sig, on_action);
    true
}

/// Drop-in Forma component for mounting the live server `wf-notifications-inbox-`
/// workflow inside the Bell Notifications popover/drawer, matching
/// `apps/tawks/src/lib/components/app-layout/notification-inbox.svelte` 1:1.
pub struct NotificationInboxBox;

pub struct NotificationInboxBoxProps {
    pub active_hub: forma_core::Signal<String>,
    pub active_channel: forma_core::Signal<String>,
    pub notif_open: forma_core::Signal<bool>,
}

impl NotificationInboxBox {
    #[allow(dead_code)]
    pub fn mount(props: NotificationInboxBoxProps) -> NodeId {
        let root = forma_core::el_col();
        with_ui(|ui| ui.root = Some(root));
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: NotificationInboxBoxProps) -> NodeId {
        let host = forma_core::el_col();
        with_ui(|ui| {
            if !ui.has_rule("NotifInbox::host") {
                ui.register_sheet(StyleSheet {
                    rules: vec![
                        StyleRule {
                            class: "NotifInbox::host",
                            base: StylePatch {
                                w: Some(Size::Fill),
                                pad: Some(forma_core::Edges::xy(4.0, 4.0)),
                                gap: Some(6.0),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "NotifInbox::hdr",
                            base: StylePatch {
                                w: Some(Size::Fill),
                                align: Some(forma_core::Align::Center),
                                justify: Some(forma_core::Justify::Between),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "NotifInbox::title",
                            base: StylePatch {
                                font_size: Some(15.0),
                                font_weight: Some(600),
                                color: Some(forma_core::Color::rgb(250, 250, 250)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "NotifInbox::empty",
                            base: StylePatch {
                                w: Some(Size::Fill),
                                pad: Some(forma_core::Edges::xy(20.0, 12.0)),
                                gap: Some(6.0),
                                align: Some(forma_core::Align::Center),
                                justify: Some(forma_core::Justify::Center),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "NotifInbox::empty_ico",
                            base: StylePatch {
                                w: Some(Size::Px(22.0)),
                                h: Some(Size::Px(22.0)),
                                color: Some(forma_core::Color::rgb(113, 113, 122)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "NotifInbox::empty_title",
                            base: StylePatch {
                                font_size: Some(14.0),
                                font_weight: Some(600),
                                color: Some(forma_core::Color::rgb(228, 228, 231)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                        StyleRule {
                            class: "NotifInbox::empty_sub",
                            base: StylePatch {
                                font_size: Some(12.5),
                                color: Some(forma_core::Color::rgb(161, 161, 170)),
                                ..Default::default()
                            },
                            hover: None,
                            pressed: None,
                            focus: None,
                            variants: vec![],
                        },
                    ],
                });
            }
            ui.add_class(host, "NotifInbox::host");
            ui.append_child(parent, host);
        });

        let active_hub = props.active_hub;
        let active_channel = props.active_channel;
        let notif_open = props.notif_open;
        let on_link: Rc<dyn Fn(&str)> = Rc::new(move |href: &str| {
            if let Some((h, c)) = crate::resolve_href_to_channel(href) {
                active_hub.set(h);
                active_channel.set(c);
                notif_open.set(false);
            }
        });

        if !mount_embedded_workflow(host, "wf-notifications-inbox-", None, Some(on_link)) {
            let hdr = forma_core::el_row();
            let title = forma_core::el_text("Notifications");
            let empty = forma_core::el_col();
            let ico = forma_core::el_icon("bell");
            let et = forma_core::el_text("You're all caught up!");
            let es = forma_core::el_text("Mentions, replies, schedule alerts, and invites show up here.");
            with_ui(|ui| {
                ui.add_class(hdr, "NotifInbox::hdr");
                ui.add_class(title, "NotifInbox::title");
                ui.add_class(empty, "NotifInbox::empty");
                ui.add_class(ico, "NotifInbox::empty_ico");
                ui.add_class(et, "NotifInbox::empty_title");
                ui.add_class(es, "NotifInbox::empty_sub");
                ui.append_child(hdr, title);
                ui.append_child(empty, ico);
                ui.append_child(empty, et);
                ui.append_child(empty, es);
                ui.append_child(host, hdr);
                ui.append_child(host, empty);
            });
        }
        host
    }
}

/// Drop-in Forma component for mounting a built-in server workflow as a full pane
/// (e.g. `wf-schedule-`) with automatic navigation handling for `__link` actions.
pub struct BuiltinWorkflowPane;

pub struct BuiltinWorkflowPaneProps {
    pub workflow_id: forma_core::Prop<String>,
    pub active_hub: forma_core::Signal<String>,
    pub active_channel: forma_core::Signal<String>,
}

impl BuiltinWorkflowPane {
    pub fn mount(props: BuiltinWorkflowPaneProps) -> NodeId {
        let root = el_col();
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: BuiltinWorkflowPaneProps) -> NodeId {
        let pane = el_col();
        with_ui(|ui| {
            if !ui.has_rule("BuiltinWorkflowPane::pane") {
                ui.register_sheet(StyleSheet {
                    rules: vec![StyleRule {
                        class: "BuiltinWorkflowPane::pane",
                        base: StylePatch {
                            w: Some(Size::Fill),
                            h: Some(Size::Fill),
                            pad: Some(forma_core::Edges::xy(24.0, 16.0)),
                            bg: forma_core::resolve_token("tawks.bg"),
                            radius: Some(forma_core::Corners::new(0.0, 8.0, 0.0, 0.0)),
                            overflow: Some(forma_core::Overflow::Clip),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    }],
                });
            }
            ui.add_class(pane, "BuiltinWorkflowPane::pane");
            ui.append_child(parent, pane);
        });
        let wf_prop = props.workflow_id;
        let hub_sig = props.active_hub;
        let ch_sig = props.active_channel;
        let nav_rev = create_signal(0u64);
        crate::register_builtin_wf_nav_signal(nav_rev);
        let on_link: Rc<dyn Fn(&str)> = Rc::new(move |href| {
            let trimmed = href.trim();
            if trimmed == "/login" || trimmed == "/signup" || trimmed.starts_with("/login?") || trimmed.starts_with("/signup?") {
                crate::deep_link::launch_browser_login();
                return;
            }
            if let Some((h, c)) = crate::resolve_href_to_channel(trimmed) {
                hub_sig.set(h);
                ch_sig.set(c);
            }
        });
        create_effect(move || {
            let rev = nav_rev.get();
            let wf_id = if rev > 0 {
                crate::peek_pending_builtin_workflow_id()
            } else {
                wf_prop.get()
            };
            with_ui(|ui| ui.clear_children(pane));
            let pending_input = crate::take_pending_builtin_workflow_input();
            let on_link_cur = on_link.clone();
            let on_link_retry = on_link.clone();
            if !mount_embedded_workflow(pane, &wf_id, pending_input.clone(), Some(on_link_cur)) {
                let fallback = fallback_workflow(&wf_id, &wf_id);
                let wf_sig = create_signal(fallback);
                let wf_retry = wf_id.clone();
                let retry_input = pending_input;
                let retry_handler: WorkflowActionHandler = Rc::new(move |act, _| {
                    if act == "__retry" || act == "retry" || act == "reload" || act == "refresh" {
                        with_ui(|ui| ui.clear_children(pane));
                        if !mount_embedded_workflow(pane, &wf_retry, retry_input.clone(), Some(on_link_retry.clone())) {
                            crate::tawks_runtime::toast_info("Still unable to load workflow — check your connection.");
                        }
                    }
                });
                mount_workflow_reactive(pane, wf_sig, retry_handler);
            }
        });
        pane
    }
}

/// Drop-in Forma component for mounting a compact built-in server workflow inside a Popover
/// (e.g. `wf-notifications-inbox-` inside `ChannelSidebar`'s bell popover).
#[allow(dead_code)]
pub struct EmbeddedWorkflowBox;

#[allow(dead_code)]
pub struct EmbeddedWorkflowBoxProps {
    pub workflow_id: forma_core::Prop<String>,
    pub active_hub: forma_core::Signal<String>,
    pub active_channel: forma_core::Signal<String>,
    pub on_dismiss: forma_core::Signal<bool>,
}

#[allow(dead_code)]
impl EmbeddedWorkflowBox {
    pub fn mount(props: EmbeddedWorkflowBoxProps) -> NodeId {
        let root = el_col();
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: EmbeddedWorkflowBoxProps) -> NodeId {
        let box_node = el_col();
        with_ui(|ui| {
            if !ui.has_rule("EmbeddedWorkflowBox::root") {
                ui.register_sheet(StyleSheet {
                    rules: vec![StyleRule {
                        class: "EmbeddedWorkflowBox::root",
                        base: StylePatch {
                            w: Some(Size::Fill),
                            max_h: Some(420.0),
                            overflow: Some(forma_core::Overflow::Clip),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    }],
                });
            }
            ui.add_class(box_node, "EmbeddedWorkflowBox::root");
            ui.append_child(parent, box_node);
        });
        let wf_id = props.workflow_id.get();
        let hub_sig = props.active_hub;
        let ch_sig = props.active_channel;
        let open_sig = props.on_dismiss;
        let on_link: Rc<dyn Fn(&str)> = Rc::new(move |href| {
            if let Some((h, c)) = crate::resolve_href_to_channel(href) {
                hub_sig.set(h);
                ch_sig.set(c);
                open_sig.set(false);
            }
        });
        let _ = mount_embedded_workflow(box_node, &wf_id, None, Some(on_link));
        box_node
    }
}

fn ensure_tv_picker_styles() {
    if with_ui(|ui| ui.has_rule("TvPicker::root")) {
        return;
    }
    with_ui(|ui| {
        ui.register_sheet(StyleSheet {
            rules: vec![
                StyleRule {
                    class: "TvPicker::root",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::tabs_wrap",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::trbl(14.0, 20.0, 0.0, 20.0)),
                        align: Some(Align::Start),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![VariantBlock {
                        name: "hidden",
                        patch: StylePatch {
                            h: Some(Size::Px(0.0)),
                            pad: Some(Edges::all(0.0)),
                            overflow: Some(Overflow::Clip),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "TvPicker::tabs_list",
                    base: StylePatch {
                        pad: Some(Edges::all(3.0)),
                        gap: Some(2.0),
                        radius: Some(Corners::all(9.0)),
                        bg: Some(Color::rgb(28, 28, 31)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 16)),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::tab",
                    base: StylePatch {
                        h: Some(Size::Px(28.0)),
                        pad: Some(Edges::xy(0.0, 11.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgba(0, 0, 0, 0)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 10)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![VariantBlock {
                        name: "active",
                        patch: StylePatch {
                            bg: Some(Color::rgb(46, 46, 50)),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "TvPicker::tab_lbl",
                    base: StylePatch {
                        font_size: Some(12.5),
                        font_weight: Some(500),
                        color: Some(Color::rgb(161, 161, 170)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![VariantBlock {
                        name: "active",
                        patch: StylePatch {
                            color: Some(Color::rgb(250, 250, 250)),
                            font_weight: Some(600),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "TvPicker::search_wrap",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::trbl(12.0, 20.0, 10.0, 20.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![VariantBlock {
                        name: "hidden",
                        patch: StylePatch {
                            h: Some(Size::Px(0.0)),
                            pad: Some(Edges::all(0.0)),
                            overflow: Some(Overflow::Clip),
                            ..Default::default()
                        },
                    }],
                },
                StyleRule {
                    class: "TvPicker::search_box",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(36.0)),
                        pad: Some(Edges::xy(0.0, 11.0)),
                        gap: Some(8.0),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgb(24, 24, 27)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgb(39, 39, 42)),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::search_ico",
                    base: StylePatch {
                        w: Some(Size::Px(15.0)),
                        h: Some(Size::Px(15.0)),
                        color: Some(Color::rgb(113, 113, 122)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::search_input",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(34.0)),
                        bg: Some(Color::rgba(0, 0, 0, 0)),
                        color: Some(Color::rgb(244, 244, 245)),
                        font_size: Some(13.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::scroll",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::body",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::trbl(4.0, 20.0, 20.0, 20.0)),
                        gap: Some(16.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::panel_body",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::trbl(16.0, 20.0, 20.0, 20.0)),
                        gap: Some(12.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::sec",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        gap: Some(8.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::sec_title",
                    base: StylePatch {
                        font_size: Some(11.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(161, 161, 170)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::grid_row",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        gap: Some(8.0),
                        align: Some(Align::Stretch),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::game_card",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(10.0, 12.0)),
                        gap: Some(10.0),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgba(255, 255, 255, 8)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 26)),
                        align: Some(Align::Center),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 14)),
                        border_color: Some(Color::rgba(255, 255, 255, 64)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::game_spacer",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::dot_live",
                    base: StylePatch {
                        w: Some(Size::Px(8.0)),
                        h: Some(Size::Px(8.0)),
                        radius: Some(Corners::all(4.0)),
                        bg: Some(Color::rgb(239, 68, 68)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::dot_soon",
                    base: StylePatch {
                        w: Some(Size::Px(8.0)),
                        h: Some(Size::Px(8.0)),
                        radius: Some(Corners::all(4.0)),
                        bg: Some(Color::rgb(113, 113, 122)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::game_copy",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        gap: Some(2.0),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::game_title",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        font_size: Some(13.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(244, 244, 245)),
                        max_lines: Some(1),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::game_meta",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        font_size: Some(11.5),
                        color: Some(Color::rgb(113, 113, 122)),
                        max_lines: Some(1),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::ch_btn",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(36.0)),
                        pad: Some(Edges::xy(0.0, 12.0)),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgb(24, 24, 27)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgb(39, 39, 42)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Start),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgb(39, 39, 42)),
                        border_color: Some(Color::rgb(63, 63, 70)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::ch_lbl",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        font_size: Some(12.5),
                        font_weight: Some(500),
                        color: Some(Color::rgb(228, 228, 231)),
                        max_lines: Some(1),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::warn",
                    base: StylePatch {
                        font_size: Some(12.0),
                        color: Some(Color::rgb(251, 191, 36)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::err",
                    base: StylePatch {
                        font_size: Some(12.0),
                        color: Some(Color::rgb(248, 113, 113)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "TvPicker::empty",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(28.0, 16.0)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
            ],
        });
    });
}

/// Extract server-defined tab `(key, label)` pairs from `wf-lobby.tv-` without hardcoding
/// provider/source labels in open client code.
fn extract_tv_tabs(wf: &WorkflowResource) -> Vec<(String, String)> {
    let mut tabs = Vec::new();
    let Ok(val) = serde_json::to_value(&wf.visuals) else {
        return tabs;
    };
    fn walk(v: &Value, out: &mut Vec<(String, String)>) {
        match v {
            Value::Object(m) => {
                if let Some(act_obj) = m.get("act").and_then(|a| a.as_object()) {
                    if act_obj.get("action").and_then(|s| s.as_str()) == Some("lobby.tv.tab") {
                        let tab_key = act_obj
                            .get("inputs")
                            .and_then(|i| i.get("tab"))
                            .and_then(|s| s.as_str())
                            .unwrap_or_default();
                        let label = m.get("label").and_then(|s| s.as_str()).unwrap_or_default();
                        if !tab_key.is_empty() && !label.is_empty() {
                            if !out.iter().any(|(k, _)| k == tab_key) {
                                out.push((tab_key.to_string(), label.to_string()));
                            }
                        }
                    }
                }
                for child in m.values() {
                    walk(child, out);
                }
            }
            Value::Array(a) => {
                for item in a {
                    walk(item, out);
                }
            }
            _ => {}
        }
    }
    walk(&val, &mut tabs);
    tabs
}

/// Clone `wf` with the server's `lobby.tv.tab` row stripped out and `inputs["tab"]` set to
/// `active_tab`, so non-live tabs render server-owned panel copy/actions without duplicate tabs.
fn strip_tv_tab_bar(wf: &WorkflowResource, active_tab: &str) -> WorkflowResource {
    let mut cloned = wf.clone();
    cloned.inputs.insert("tab".into(), json!(active_tab));
    if let Ok(mut vis_val) = serde_json::to_value(&cloned.visuals) {
        fn prune(v: &mut Value) {
            match v {
                Value::Array(arr) => {
                    arr.retain(|item| {
                        let s = item.to_string();
                        !(s.contains("\"lobby.tv.tab\"") && !s.contains("\"lobby.tv.pick\""))
                    });
                    for item in arr.iter_mut() {
                        prune(item);
                    }
                }
                Value::Object(m) => {
                    for val in m.values_mut() {
                        prune(val);
                    }
                }
                _ => {}
            }
        }
        prune(&mut vis_val);
        if let Ok(new_vis) = serde_json::from_value(vis_val) {
            cloned.visuals = new_vis;
        }
    }
    cloned
}

/// Server-driven TV picker / remote workflow container.
/// Mounts a built-in server workflow (`wf-lobby.tv-` or `wf-lobby.tv.remote-`) with `{ lobby_id }`
/// so the server owns the full source catalog, channel lineup, and remote controls.
pub struct TvWorkflowBox;

pub struct TvWorkflowBoxProps {
    pub workflow_id: forma_core::Prop<String>,
    pub lobby_id: forma_core::Prop<String>,
}

impl TvWorkflowBox {
    pub fn mount(props: TvWorkflowBoxProps) -> NodeId {
        let root = el_col();
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: TvWorkflowBoxProps) -> NodeId {
        ensure_tv_picker_styles();
        let box_node = el_col();
        with_ui(|ui| {
            ui.add_class(box_node, "TvPicker::root");
            ui.append_child(parent, box_node);
        });

        let wf_id = props.workflow_id.get();
        let lobby_id = props.lobby_id.get();
        let lid = if lobby_id.trim().is_empty() {
            "watch-tv".to_string()
        } else {
            lobby_id
        };
        let input = serde_json::json!({ "lobby_id": lid });

        let mount_scrollable_fallback = |msg: &str| {
            let sc = el_scroll();
            let inner = el_col();
            with_ui(|ui| {
                ui.add_class(sc, "TvPicker::scroll");
                ui.add_class(inner, "TvPicker::panel_body");
                ui.append_child(sc, inner);
                ui.append_child(box_node, sc);
            });
            let empty = fallback_workflow(&wf_id, msg);
            let sig = create_signal(empty);
            let noop: WorkflowActionHandler = Rc::new(|_, _| {});
            mount_workflow_reactive(inner, sig, noop);
        };

        if cfg!(test) || !crate::stack::is_live_api() {
            mount_scrollable_fallback("Sign in to load server media sources.");
            return box_node;
        }

        let Some(raw_val) = crate::stack::start_builtin_workflow(&wf_id, Some(&input)) else {
            mount_scrollable_fallback("Media source picker is unavailable right now.");
            return box_node;
        };

        let Ok(mut res) = serde_json::from_value::<WorkflowResource>(raw_val) else {
            mount_scrollable_fallback("Media source picker is unavailable right now.");
            return box_node;
        };
        res.host_title = None;

        let wf_sig = create_signal(res);
        let pending_act: Arc<Mutex<Option<WorkflowResource>>> = Arc::new(Mutex::new(None));
        let act_rev = create_signal(0u64);
        let pending_act_eff = pending_act.clone();
        create_effect(move || {
            let rev = act_rev.get();
            if rev == 0 {
                return;
            }
            if let Some(wf) = pending_act_eff.lock().ok().and_then(|mut g| g.take()) {
                let done = wf
                    .inputs
                    .get("done")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let open_music = wf
                    .inputs
                    .get("open_music")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                wf_sig.set(wf);
                if done {
                    crate::lobby_rtc::close_tv_picker();
                }
                if open_music {
                    crate::lobby_rtc::open_music_picker(true);
                }
            }
        });

        let pending_act_cb = pending_act.clone();
        let on_action: WorkflowActionHandler = Rc::new(move |action_id, payload| {
            let cur = wf_sig.get_untracked();
            let iid = cur.instance_id.clone();
            let prev_updated = cur.updated_at.clone();
            if iid.is_empty() {
                return;
            }
            let act_owned = action_id.to_string();
            let slot = pending_act_cb.clone();
            forma_core::spawn_bg(move || {
                if crate::stack::dispatch_live_workflow_action(&iid, &act_owned, &payload) {
                    let delays: &[u64] = &[40, 80, 140, 220, 350];
                    for &d in delays {
                        std::thread::sleep(Duration::from_millis(d));
                        if let Some(updated_val) = crate::stack::find_workflow(&iid) {
                            if let Ok(mut updated) =
                                serde_json::from_value::<WorkflowResource>(updated_val)
                            {
                                updated.host_title = None;
                                let settled =
                                    !updated.waiting && updated.updated_at != prev_updated;
                                if let Ok(mut g) = slot.lock() {
                                    *g = Some(updated);
                                }
                                forma_core::post_ui_task(move || {
                                    act_rev.update(|v| *v = v.wrapping_add(1));
                                });
                                if settled {
                                    break;
                                }
                            }
                        }
                    }
                }
            });
        });

        // For non-picker TV workflows (e.g. `wf-lobby.tv.remote-`), mount inside a scrollable container.
        if wf_id != "wf-lobby.tv-" {
            let sc = el_scroll();
            let inner = el_col();
            with_ui(|ui| {
                ui.add_class(sc, "TvPicker::scroll");
                ui.add_class(inner, "TvPicker::panel_body");
                ui.append_child(sc, inner);
                ui.append_child(box_node, sc);
            });
            mount_workflow_reactive(inner, wf_sig, on_action);
            return box_node;
        }

        // Rich Tauri-parity `wf-lobby.tv-` picker: segmented tabs, instant live search, scrollable
        // 2-col games grid + 3-col sports/channels grids, and server-owned non-live tab panels.
        let initial_tab = wf_sig
            .get_untracked()
            .inputs
            .get("tab")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("live")
            .to_string();
        let active_tab = create_signal(initial_tab);
        let search_q = create_signal(String::new());

        let tabs_wrap = el_row();
        let tabs_list = el_row();
        let search_wrap = el_col();
        let search_box = el_row();
        let search_ico = el_icon("search");
        let search_inp = el_input();
        let scroll = el_scroll();
        let content_host = el_col();

        with_ui(|ui| {
            ui.add_class(tabs_wrap, "TvPicker::tabs_wrap");
            ui.add_class(tabs_list, "TvPicker::tabs_list");
            ui.append_child(tabs_wrap, tabs_list);

            ui.add_class(search_wrap, "TvPicker::search_wrap");
            ui.add_class(search_box, "TvPicker::search_box");
            ui.add_class(search_ico, "TvPicker::search_ico");
            ui.add_class(search_inp, "TvPicker::search_input");
            ui.set_placeholder(search_inp, "Find a channel".into());
            ui.bind_input(search_inp, search_q);
            ui.append_child(search_box, search_ico);
            ui.append_child(search_box, search_inp);
            ui.append_child(search_wrap, search_box);

            ui.add_class(scroll, "TvPicker::scroll");
            ui.add_class(content_host, "TvPicker::body");
            ui.append_child(scroll, content_host);

            ui.append_child(box_node, tabs_wrap);
            ui.append_child(box_node, search_wrap);
            ui.append_child(box_node, scroll);
        });

        // Reactive tab bar (driven by the server workflow's own tab definitions)
        create_effect(move || {
            let wf = wf_sig.get();
            let cur_tab = active_tab.get();
            let allowed = wf
                .inputs
                .get("allowed")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let tabs = if allowed {
                extract_tv_tabs(&wf)
            } else {
                Vec::new()
            };
            with_ui(|ui| {
                ui.set_variant(tabs_wrap, "hidden", tabs.is_empty());
                ui.set_variant(search_wrap, "hidden", !(allowed && cur_tab == "live"));
                ui.clear_children(tabs_list);
                for (tkey, tlabel) in tabs {
                    let is_act = tkey == cur_tab;
                    let btn = ui.mk_row();
                    let lbl = ui.mk_text(tlabel);
                    ui.add_class(btn, "TvPicker::tab");
                    ui.add_class(lbl, "TvPicker::tab_lbl");
                    ui.set_variant(btn, "active", is_act);
                    ui.set_variant(lbl, "active", is_act);
                    let tk = tkey.clone();
                    ui.set_on_press(btn, move || {
                        active_tab.set(tk.clone());
                    });
                    ui.append_child(btn, lbl);
                    ui.append_child(tabs_list, btn);
                }
            });
        });

        // Reactive scrollable body: Live TV grid vs server-owned non-live tab panel
        let on_action_body = on_action.clone();
        create_effect(move || {
            let wf = wf_sig.get();
            let cur_tab = active_tab.get();
            let q = search_q.get();
            let allowed = wf
                .inputs
                .get("allowed")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let offline = wf
                .inputs
                .get("offline")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let err_msg = wf
                .inputs
                .get("error_msg")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();

            with_ui(|ui| {
                ui.clear_children(content_host);
            });

            if !allowed {
                with_ui(|ui| {
                    let e = ui.mk_col();
                    let t = ui.mk_text("You don't have permission to use the shared TV.");
                    ui.add_class(e, "TvPicker::empty");
                    ui.add_class(t, "TvPicker::warn");
                    ui.append_child(e, t);
                    ui.append_child(content_host, e);
                });
                return;
            }

            if !err_msg.is_empty() {
                with_ui(|ui| {
                    let t = ui.mk_text(err_msg.clone());
                    ui.add_class(t, "TvPicker::err");
                    ui.append_child(content_host, t);
                });
            }

            if offline {
                with_ui(|ui| {
                    let t = ui.mk_text("The TV host is offline right now.");
                    ui.add_class(t, "TvPicker::warn");
                    ui.append_child(content_host, t);
                });
            }

            if cur_tab != "live" {
                let panel_wf = strip_tv_tab_bar(&wf, &cur_tab);
                let panel_sig = create_signal(panel_wf);
                mount_workflow_reactive(content_host, panel_sig, on_action_body.clone());
                return;
            }

            let busy_live = wf
                .inputs
                .get("busy_live")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if busy_live {
                with_ui(|ui| {
                    let t = ui.mk_text("Every live TV tuner is in use right now.");
                    ui.add_class(t, "TvPicker::warn");
                    ui.append_child(content_host, t);
                });
            }

            let q_lower = q.trim().to_ascii_lowercase();
            let words: Vec<&str> = q_lower.split_whitespace().collect();

            let games: Vec<(String, String, bool, String, String, String)> = wf
                .inputs
                .get("games")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|g| {
                            let title = g.get("title")?.as_str()?.to_string();
                            let meta = g
                                .get("meta")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string();
                            let badge = g
                                .get("badge")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default();
                            let is_live = badge.eq_ignore_ascii_case("live");
                            let kind = g
                                .get("kind")
                                .and_then(|v| v.as_str())
                                .unwrap_or("live")
                                .to_string();
                            let channel = g
                                .get("channel")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string();
                            let event = g
                                .get("event")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string();
                            if !words.is_empty() {
                                let hay = format!("{title} {meta} {badge}").to_ascii_lowercase();
                                if !words.iter().all(|w| hay.contains(w)) {
                                    return None;
                                }
                            }
                            Some((title, meta, is_live, kind, channel, event))
                        })
                        .collect()
                })
                .unwrap_or_default();

            let parse_channels = |key: &str| -> Vec<(String, String)> {
                wf.inputs
                    .get(key)
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|c| {
                                let ck = c.get("key")?.as_str()?.to_string();
                                let name = c
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or(&ck)
                                    .to_string();
                                let number = c
                                    .get("number")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or_default();
                                if !q_lower.is_empty()
                                    && !name.to_ascii_lowercase().contains(&q_lower)
                                    && !number.starts_with(&q_lower)
                                {
                                    return None;
                                }
                                Some((ck, name))
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let sports_ch = parse_channels("sports_channels");
            let other_ch = parse_channels("other_channels");

            // 1. Games on now and soon (2-column grid matching tv-picker.svelte)
            if !games.is_empty() {
                let sec = el_col();
                let hdr = el_text("GAMES ON NOW AND SOON");
                with_ui(|ui| {
                    ui.add_class(sec, "TvPicker::sec");
                    ui.add_class(hdr, "TvPicker::sec_title");
                    ui.append_child(sec, hdr);
                    for pair in games.chunks(2) {
                        let row = ui.mk_row();
                        ui.add_class(row, "TvPicker::grid_row");
                        for (title, meta, is_live, kind, channel, event) in pair {
                            let card = ui.mk_row();
                            let dot = ui.mk_col();
                            let copy = ui.mk_col();
                            let t = ui.mk_text(title.clone());
                            let m = ui.mk_text(meta.clone());
                            ui.add_class(card, "TvPicker::game_card");
                            ui.add_class(
                                dot,
                                if *is_live {
                                    "TvPicker::dot_live"
                                } else {
                                    "TvPicker::dot_soon"
                                },
                            );
                            ui.add_class(copy, "TvPicker::game_copy");
                            ui.add_class(t, "TvPicker::game_title");
                            ui.add_class(m, "TvPicker::game_meta");
                            let act_cb = on_action_body.clone();
                            let k_s = kind.clone();
                            let c_s = channel.clone();
                            let e_s = event.clone();
                            ui.set_on_press(card, move || {
                                let mut payload = HashMap::new();
                                payload.insert("kind".into(), json!(k_s));
                                payload.insert("channel".into(), json!(c_s));
                                payload.insert("event".into(), json!(e_s));
                                act_cb("lobby.tv.pick".into(), payload);
                            });
                            ui.append_child(copy, t);
                            ui.append_child(copy, m);
                            ui.append_child(card, dot);
                            ui.append_child(card, copy);
                            ui.append_child(row, card);
                        }
                        if pair.len() == 1 {
                            let sp = ui.mk_col();
                            ui.add_class(sp, "TvPicker::game_spacer");
                            ui.append_child(row, sp);
                        }
                        ui.append_child(sec, row);
                    }
                    ui.append_child(content_host, sec);
                });
            }

            // 2. Sports & All channels (3-column grids matching tv-picker.svelte)
            let channel_groups: [(&str, Vec<(String, String)>); 2] =
                [("SPORTS", sports_ch), ("ALL CHANNELS", other_ch)];
            let mut any_ch = false;
            for (group_title, list) in channel_groups {
                if list.is_empty() {
                    continue;
                }
                any_ch = true;
                let sec = el_col();
                let hdr = el_text(group_title);
                with_ui(|ui| {
                    ui.add_class(sec, "TvPicker::sec");
                    ui.add_class(hdr, "TvPicker::sec_title");
                    ui.append_child(sec, hdr);
                    for trio in list.chunks(3) {
                        let row = ui.mk_row();
                        ui.add_class(row, "TvPicker::grid_row");
                        for (ckey, cname) in trio {
                            let btn = ui.mk_row();
                            let lbl = ui.mk_text(cname.clone());
                            ui.add_class(btn, "TvPicker::ch_btn");
                            ui.add_class(lbl, "TvPicker::ch_lbl");
                            let act_cb = on_action_body.clone();
                            let c_s = ckey.clone();
                            ui.set_on_press(btn, move || {
                                let mut payload = HashMap::new();
                                payload.insert("kind".into(), json!("live"));
                                payload.insert("channel".into(), json!(c_s));
                                act_cb("lobby.tv.pick".into(), payload);
                            });
                            ui.append_child(btn, lbl);
                            ui.append_child(row, btn);
                        }
                        for _ in trio.len()..3 {
                            let sp = ui.mk_col();
                            ui.add_class(sp, "TvPicker::game_spacer");
                            ui.append_child(row, sp);
                        }
                        ui.append_child(sec, row);
                    }
                    ui.append_child(content_host, sec);
                });
            }

            if games.is_empty() && !any_ch {
                with_ui(|ui| {
                    let e = ui.mk_col();
                    let msg = if !q.trim().is_empty() {
                        format!("No channels match \"{}\".", q.trim())
                    } else {
                        "No channels are available yet. Try again in a moment.".to_string()
                    };
                    let t = ui.mk_text(msg);
                    ui.add_class(e, "TvPicker::empty");
                    ui.add_class(t, "TvPicker::game_meta");
                    ui.append_child(e, t);
                    ui.append_child(content_host, e);
                });
            }
        });

        box_node
    }
}

/// Reactive Lobby Activity Host matching `apps/tawks/src/lib/components/lobby/workflow.svelte`:
/// passes `{ lobby_id, niche_id }` to `workflow_start`, reacts immediately when `workflow_id`
/// changes (e.g. picking a minigame from `wf-made-arcade-bot`), and streams live `/events` pushes!
pub struct LobbyActivityPane;

pub struct LobbyActivityPaneProps {
    pub workflow_id: forma_core::Prop<String>,
    pub lobby_id: forma_core::Prop<String>,
    pub active_hub: forma_core::Signal<String>,
    pub active_channel: forma_core::Signal<String>,
}

impl LobbyActivityPane {
    pub fn mount(props: LobbyActivityPaneProps) -> NodeId {
        let root = el_col();
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: LobbyActivityPaneProps) -> NodeId {
        let pane = el_col();
        with_ui(|ui| {
            if !ui.has_rule("LobbyActivityPane::pane") {
                ui.register_sheet(StyleSheet {
                    rules: vec![StyleRule {
                        class: "LobbyActivityPane::pane",
                        base: StylePatch {
                            w: Some(Size::Fill),
                            h: Some(Size::Fill),
                            bg: forma_core::resolve_token("tawks.bg"),
                            overflow: Some(forma_core::Overflow::Clip),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    }],
                });
            }
            ui.add_class(pane, "LobbyActivityPane::pane");
            ui.append_child(parent, pane);
        });

        let wf_id_prop = props.workflow_id;
        let lobby_id_prop = props.lobby_id;
        let hub_sig = props.active_hub;
        let ch_sig = props.active_channel;

        let wf_sig = create_signal(loading_workflow("Activity"));
        let active_iid: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
        let active_iid_cleanup = active_iid.clone();
        forma_core::on_cleanup(move || {
            if let Ok(g) = active_iid_cleanup.lock() {
                unregister_embedded_sink(&g);
            }
            crate::activity_webview::close_active();
        });
        let pending_res: Arc<Mutex<Option<(u64, WorkflowResource)>>> = Arc::new(Mutex::new(None));
        let rev_sig = create_signal(0u64);
        let load_seq = Arc::new(AtomicU64::new(0));

        // Apply async loaded / WS-pushed workflow snapshots on the UI thread
        let pending_eff = pending_res.clone();
        let active_iid_eff = active_iid.clone();
        let load_seq_eff = load_seq.clone();
        create_effect(move || {
            let rev = rev_sig.get();
            if rev == 0 {
                return;
            }
            if let Some((seq, wf)) = pending_eff.lock().ok().and_then(|mut g| g.take()) {
                if seq == 0 || seq == load_seq_eff.load(Ordering::Relaxed) {
                    if let Ok(mut g) = active_iid_eff.lock() {
                        if !g.is_empty() && *g != wf.instance_id {
                            unregister_embedded_sink(&g);
                        }
                        *g = wf.instance_id.clone();
                    }
                    let iid = wf.instance_id.clone();
                    let pending_ws = pending_eff.clone();
                    register_embedded_sink(iid, move |ev| match ev {
                        LiveWorkflowEvent::Updated(mut updated) => {
                            crate::activity_webview::push_ws_inputs_for_instance(
                                &updated.instance_id,
                                &updated.inputs,
                            );
                            updated.host_title = None;
                            if let Ok(mut g) = pending_ws.lock() {
                                *g = Some((0, updated));
                            }
                            forma_core::post_ui_task(move || {
                                rev_sig.update(|v| *v = v.wrapping_add(1));
                            });
                        }
                        LiveWorkflowEvent::TileUpdate { updates, .. } => {
                            let slot = pending_ws.clone();
                            forma_core::post_ui_task(move || {
                                let Some(mut cur) = wf_sig.try_get() else {
                                    return;
                                };
                                for (k, v) in updates {
                                    cur.inputs.insert(k, v);
                                }
                                crate::activity_webview::push_ws_inputs_for_instance(
                                    &cur.instance_id,
                                    &cur.inputs,
                                );
                                if let Ok(mut g) = slot.lock() {
                                    *g = Some((0, cur));
                                }
                                rev_sig.update(|v| *v = v.wrapping_add(1));
                            });
                        }
                    });
                    wf_sig.set(wf);
                }
            }
        });

        // Reactively start/resume ONLY when (workflow_id, lobby_id) actually changes!
        // `rtc` ticks on every LiveKit/Soundhouse update, so deduplicating by key prevents
        // wiping the mounted activity back to `Loading ...` on every RTC poll.
        let pending_load = pending_res.clone();
        let load_seq_load = load_seq.clone();
        let wf_id_eff = wf_id_prop.clone();
        let lobby_id_eff = lobby_id_prop.clone();
        let last_loaded_key: std::rc::Rc<std::cell::RefCell<Option<(String, String)>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        create_effect(move || {
            let wf_id = wf_id_eff.get();
            let lid = lobby_id_eff.get();
            if wf_id.is_empty() {
                return;
            }
            let lobby_arg = if lid.is_empty() {
                "local-lobby".to_string()
            } else {
                lid
            };
            let key = (wf_id.clone(), lobby_arg.clone());
            if last_loaded_key.borrow().as_ref() == Some(&key) {
                return;
            }
            *last_loaded_key.borrow_mut() = Some(key);

            let seq = load_seq_load.fetch_add(1, Ordering::Relaxed) + 1;
            let input_val = json!({
                "lobby_id": lobby_arg,
                "niche_id": "tawks",
            });
            wf_sig.set(loading_workflow(&wf_id));

            if is_sync_mode() {
                let mut res = crate::stack::start_or_resume_workflow(&wf_id, Some(&input_val))
                    .and_then(|v| serde_json::from_value::<WorkflowResource>(v).ok())
                    .unwrap_or_else(|| fallback_activity_resource(&wf_id, &lobby_arg));
                res.host_title = None;
                res.inputs.entry("lobby_id".into()).or_insert_with(|| json!(lobby_arg));
                wf_sig.set(res);
            } else {
                let slot = pending_load.clone();
                forma_core::spawn_bg(move || {
                    let mut res = crate::stack::start_or_resume_workflow(&wf_id, Some(&input_val))
                        .and_then(|v| serde_json::from_value::<WorkflowResource>(v).ok())
                        .unwrap_or_else(|| fallback_activity_resource(&wf_id, &lobby_arg));
                    if matches!(res.status.as_str(), "completed" | "ended" | "cancelled") {
                        if let Some(fresh) = crate::stack::start_builtin_workflow(&wf_id, Some(&input_val))
                            .and_then(|v| serde_json::from_value::<WorkflowResource>(v).ok())
                        {
                            res = fresh;
                        }
                    }
                    res.host_title = None;
                    res.inputs.entry("lobby_id".into()).or_insert_with(|| json!(lobby_arg));
                    let needs_pass_poll = !res.instance_id.starts_with("local-")
                        && (res.waiting
                            || (res.inputs.contains_key("party")
                                && res.inputs.get("party").map(|v| v.is_null()).unwrap_or(true))
                            || (res.inputs.contains_key("made")
                                && res.inputs.get("made").map(|v| v.is_null()).unwrap_or(true)));
                    let iid_poll = res.instance_id.clone();
                    let lobby_poll = lobby_arg.clone();
                    if let Ok(mut g) = slot.lock() {
                        *g = Some((seq, res));
                    }
                    forma_core::post_ui_task(move || {
                        rev_sig.update(|v| *v = v.wrapping_add(1));
                    });
                    if needs_pass_poll {
                        for delay in [150u64, 350, 750, 1500] {
                            std::thread::sleep(Duration::from_millis(delay));
                            if let Some(val) = crate::stack::find_workflow(&iid_poll) {
                                if let Ok(mut updated) = serde_json::from_value::<WorkflowResource>(val) {
                                    updated.host_title = None;
                                    updated.inputs.entry("lobby_id".into()).or_insert_with(|| json!(lobby_poll));
                                    let ready = !updated.waiting
                                        && (!updated.inputs.contains_key("party")
                                            || !updated.inputs.get("party").map(|v| v.is_null()).unwrap_or(true))
                                        && (!updated.inputs.contains_key("made")
                                            || !updated.inputs.get("made").map(|v| v.is_null()).unwrap_or(true));
                                    if let Ok(mut g) = slot.lock() {
                                        *g = Some((seq, updated));
                                    }
                                    forma_core::post_ui_task(move || {
                                        rev_sig.update(|v| *v = v.wrapping_add(1));
                                    });
                                    if ready {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                });
            }
        });

        let pending_act = pending_res.clone();
        let on_action: WorkflowActionHandler = Rc::new(move |action_id, payload| {
            if action_id == "__link" {
                if let Some(href) = payload.get("href").and_then(|v| v.as_str()) {
                    if let Some((h, c)) = crate::resolve_href_to_channel(href) {
                        hub_sig.set(h);
                        ch_sig.set(c);
                    }
                }
                return;
            }
            if action_id == "__retry" {
                let wf_id = wf_id_prop.get();
                let lid = lobby_id_prop.get();
                let lobby_arg = if lid.is_empty() { "local-lobby".to_string() } else { lid };
                let input_val = json!({ "lobby_id": lobby_arg, "niche_id": "tawks" });
                let slot = pending_act.clone();
                forma_core::spawn_bg(move || {
                    let mut res = crate::stack::start_or_resume_workflow(&wf_id, Some(&input_val))
                        .and_then(|v| serde_json::from_value::<WorkflowResource>(v).ok())
                        .unwrap_or_else(|| fallback_activity_resource(&wf_id, &lobby_arg));
                    res.host_title = None;
                    res.inputs.entry("lobby_id".into()).or_insert_with(|| json!(lobby_arg));
                    if let Ok(mut g) = slot.lock() {
                        *g = Some((0, res));
                    }
                    forma_core::post_ui_task(move || {
                        rev_sig.update(|v| *v = v.wrapping_add(1));
                    });
                });
                return;
            }
            let Some(cur) = wf_sig.try_get() else {
                return;
            };
            let iid = cur.instance_id.clone();
            let prev_updated = cur.updated_at.clone();
            let slot = pending_act.clone();
            forma_core::spawn_bg(move || {
                if crate::stack::dispatch_live_workflow_action(&iid, &action_id, &payload) {
                    for delay in [50u64, 100, 180, 260] {
                        std::thread::sleep(Duration::from_millis(delay));
                        if let Some(val) = crate::stack::find_workflow(&iid) {
                            if let Ok(mut updated) = serde_json::from_value::<WorkflowResource>(val) {
                                updated.host_title = None;
                                let settled = !updated.waiting && updated.updated_at != prev_updated;
                                if let Ok(mut g) = slot.lock() {
                                    *g = Some((0, updated));
                                }
                                forma_core::post_ui_task(move || {
                                    rev_sig.update(|v| *v = v.wrapping_add(1));
                                });
                                if settled {
                                    break;
                                }
                            }
                        }
                    }
                }
            });
        });

        mount_workflow_reactive(pane, wf_sig, on_action);
        pane
    }
}

/// Offline / direct-routing fallback when a lobby activity workflow cannot be started via API.
fn fallback_activity_resource(workflow_id: &str, lobby_id: &str) -> WorkflowResource {
    let mut inputs = HashMap::new();
    inputs.insert("lobby_id".into(), json!(lobby_id));
    inputs.insert("niche_id".into(), json!("tawks"));
    let disp = if workflow_id == "wf-made-arcade-bot" {
        forma_workflow::DisplayType::MadeArcade
    } else if workflow_id == "wf-predictions-bot" {
        forma_workflow::DisplayType::LobbyPredictions
    } else if workflow_id.starts_with("wf-remote_play") {
        let plat = workflow_id
            .trim_start_matches("wf-remote_play_")
            .trim_end_matches("-bot");
        inputs.insert("platform".into(), json!(if plat == "wf-remote_play" { "ps3" } else { plat }));
        forma_workflow::DisplayType::RemotePlayCanvas
    } else if workflow_id.starts_with("wf-made-act_") {
        forma_workflow::DisplayType::MadeCanvas
    } else if workflow_id.starts_with("wf-classic-")
        || workflow_id == "wf-coven-bot"
        || workflow_id == "wf-landlord-bot"
        || workflow_id == "wf-party-bot"
    {
        forma_workflow::DisplayType::PartyCanvas
    } else if workflow_id == "wf-tracklines_board-bot" {
        forma_workflow::DisplayType::TracklinesCanvas
    } else {
        return fallback_workflow(workflow_id, workflow_id);
    };
    WorkflowResource {
        instance_id: format!("local-{workflow_id}"),
        workflow_id: workflow_id.to_string(),
        user_id: crate::current_username(),
        status: "active".into(),
        waiting: false,
        updated_at: String::new(),
        inputs,
        host_title: None,
        visuals: vec![WorkflowVisual {
            id: "stage".into(),
            display: VisualDisplay::Tile {
                content: vec![WorkflowDisplay {
                    class: String::new(),
                    mark: None,
                    r#type: disp,
                }],
            },
        }],
    }
}
