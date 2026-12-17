//! Native Forma `UiTree` mounter for real Tawks server-driven `WorkflowResource` trees.
//! Zero-copy `EvalScope` traversal + O(1) style-rule interning + full CSS `mx-*`/`border-t` fidelity.

use crate::eval::{
    evaluate_condition_scope, extract_wysiwyg_text, format_time_display, interpolate_scope,
    interpolate_value_scope, value_to_display_string, EvalScope,
};
use crate::look;
use crate::schema::*;
use crate::tailwind::{compile_tailwind, LayoutHint};
use forma_core::{
    create_effect, create_scope, create_signal, dispose_scope, el_col, el_icon, el_image, el_input,
    el_overlay, el_popover, el_row, el_scroll, el_slot, el_text, mount_if, on_cleanup, with_scope,
    with_ui, Color, Edges, NodeId, ScopeId, Signal, Size, StylePatch, StyleRule, StyleSheet,
};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub type WorkflowActionHandler = Rc<dyn Fn(String, HashMap<String, Value>)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CustomDisplayKind {
    MadeArcade,
    MadeCanvas,
    PartyCanvas,
    RemotePlayCanvas,
    LobbyPredictions,
    TracklinesCanvas,
    BattlefieldCanvas,
    Activity { state: String, action: String },
    PlayerCard { data: Value },
    CosmeticPreview { data: Value },
}

pub type CustomDisplayRenderer =
    Rc<dyn Fn(NodeId, CustomDisplayKind, &WorkflowResource, &WorkflowActionHandler) -> bool>;

pub type ChatEmbedRenderer = Rc<dyn Fn(NodeId, &str) -> bool>;

#[derive(Clone)]
struct FormCtx {
    server_action_id: String,
    values: Rc<RefCell<HashMap<String, Value>>>,
}

thread_local! {
    static CLASS_INTERNER: RefCell<HashMap<String, (&'static str, LayoutHint)>> =
        RefCell::new(HashMap::new());
    static DIVIDER_INTERNER: RefCell<HashMap<u32, &'static str>> =
        RefCell::new(HashMap::new());
    static MARGIN_INTERNER: RefCell<HashMap<(u16, u16), &'static str>> =
        RefCell::new(HashMap::new());
    static FORM_STACK: RefCell<Vec<FormCtx>> = RefCell::new(Vec::new());
    static CURRENT_WORKFLOW: RefCell<Option<WorkflowResource>> = RefCell::new(None);
    static CUSTOM_RENDERER: RefCell<Option<CustomDisplayRenderer>> = RefCell::new(None);
    static CHAT_EMBED_RENDERER: RefCell<Option<ChatEmbedRenderer>> = RefCell::new(None);
    static CELEBRATED_RESULTS: RefCell<Option<std::collections::HashSet<String>>> =
        RefCell::new(None);
    static SEEN_WORKFLOW_INSTANCES: RefCell<std::collections::HashSet<String>> =
        RefCell::new(std::collections::HashSet::new());
}

fn finished_games_path() -> std::path::PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        std::path::PathBuf::from(home).join(".config/tawks/forma_finished_games.json")
    } else {
        std::path::PathBuf::from("/tmp/forma_finished_games.json")
    }
}

fn should_celebrate_share_result(share_val: &Value) -> bool {
    if cfg!(test) || std::env::var_os("FORMA_SCREENSHOT").is_some() {
        return false;
    }
    let wf = CURRENT_WORKFLOW.with(|w| w.borrow().clone());
    let Some(wf) = wf else {
        return false;
    };
    let path = share_val
        .get("path")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let text = share_val
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let key = if !path.is_empty() {
        format!("{path}::{text}")
    } else if !text.is_empty() {
        format!("{}::{text}", wf.workflow_id)
    } else {
        wf.instance_id.clone()
    };

    // If this is the very first render of this workflow instance (i.e. user just navigated
    // to a channel like Railyard that already had a solved puzzle from earlier), remember
    // the existing result silently without firing fireworks!
    let is_initial_instance_render = SEEN_WORKFLOW_INSTANCES.with(|seen| {
        let mut s = seen.borrow_mut();
        s.insert(wf.instance_id.clone())
    });

    CELEBRATED_RESULTS.with(|cell| {
        let mut opt = cell.borrow_mut();
        let set = opt.get_or_insert_with(|| {
            std::fs::read_to_string(finished_games_path())
                .ok()
                .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
                .map(|v| v.into_iter().collect())
                .unwrap_or_default()
        });
        if !set.insert(key) {
            return false;
        }
        // Persist the last 200 keys to disk (matching `tawks:finished-games` in share-result.svelte).
        let mut list: Vec<String> = set.iter().cloned().collect();
        if list.len() > 200 {
            list.drain(0..list.len() - 200);
        }
        let path = finished_games_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json_str) = serde_json::to_string(&list) {
            let _ = std::fs::write(&path, json_str);
        }
        !is_initial_instance_render
    })
}

pub fn set_custom_display_renderer(renderer: CustomDisplayRenderer) {
    CUSTOM_RENDERER.with(|slot| {
        *slot.borrow_mut() = Some(renderer);
    });
}

pub fn set_chat_embed_renderer(renderer: ChatEmbedRenderer) {
    CHAT_EMBED_RENDERER.with(|slot| {
        *slot.borrow_mut() = Some(renderer);
    });
}

fn try_mount_chat_embed(parent: NodeId, chat_id: &str) -> bool {
    let cb = CHAT_EMBED_RENDERER.with(|c| c.borrow().clone());
    if let Some(cb) = cb {
        cb(parent, chat_id)
    } else {
        false
    }
}

fn try_mount_custom_display(
    parent: NodeId,
    kind: CustomDisplayKind,
    on_action: &WorkflowActionHandler,
) -> bool {
    let wf = CURRENT_WORKFLOW.with(|w| w.borrow().clone());
    let cb = CUSTOM_RENDERER.with(|c| c.borrow().clone());
    if let (Some(wf), Some(cb)) = (wf, cb) {
        cb(parent, kind, &wf, on_action)
    } else {
        false
    }
}

fn current_form() -> Option<FormCtx> {
    FORM_STACK.with(|s| s.borrow().last().cloned())
}

fn ensure_tailwind_class(class_str: &str, force_w_fill: bool) -> (Option<&'static str>, LayoutHint) {
    let trimmed = class_str.trim();
    if trimmed.is_empty() && !force_w_fill {
        return (None, Default::default());
    }
    let mob_prefix = if forma_core::is_mobile_viewport() {
        "__mob|"
    } else {
        ""
    };
    let cache_key = if force_w_fill {
        format!("{mob_prefix}__fill|{trimmed}")
    } else if !mob_prefix.is_empty() {
        format!("{mob_prefix}{trimmed}")
    } else {
        trimmed.to_string()
    };

    if let Some((interned, hint)) = CLASS_INTERNER.with(|c| c.borrow().get(&cache_key).copied()) {
        // O(1) HashMap lookup via UiTree::has_rule
        let has_rule = with_ui(|ui| ui.has_rule(interned));
        if !has_rule {
            let mut compiled = compile_tailwind(trimmed);
            if force_w_fill && compiled.base.w.is_none() {
                compiled.base.w = Some(Size::Fill);
            }
            with_ui(|ui| {
                ui.register_sheet(StyleSheet {
                    rules: vec![compiled.into_rule(interned)],
                });
            });
        }
        return (Some(interned), hint);
    }

    let mut compiled = compile_tailwind(trimmed);
    if force_w_fill && compiled.base.w.is_none() {
        compiled.base.w = Some(Size::Fill);
    }
    let hint = compiled.layout;
    let leaked: &'static str = Box::leak(format!("wf::{cache_key}").into_boxed_str());
    let rule = compiled.into_rule(leaked);
    with_ui(|ui| ui.register_sheet(StyleSheet { rules: vec![rule] }));
    CLASS_INTERNER.with(|c| c.borrow_mut().insert(cache_key, (leaked, hint)));
    (Some(leaked), hint)
}

fn ensure_margin_wrapper_class(ml: f32, mr: f32) -> &'static str {
    let key = (ml.round() as u16, mr.round() as u16);
    let interned = MARGIN_INTERNER.with(|m| {
        let mut map = m.borrow_mut();
        *map.entry(key).or_insert_with(|| {
            Box::leak(format!("wf::__mx_{}_{}", key.0, key.1).into_boxed_str())
        })
    });
    if !with_ui(|ui| ui.has_rule(interned)) {
        with_ui(|ui| {
            ui.register_sheet(StyleSheet {
                rules: vec![StyleRule {
                    class: interned,
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::trbl(0.0, mr, 0.0, ml)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                }],
            });
        });
    }
    interned
}

fn ensure_divider_class(col: Color) -> &'static str {
    let key = ((col.r as u32) << 24)
        | ((col.g as u32) << 16)
        | ((col.b as u32) << 8)
        | (col.a as u32);
    let interned = DIVIDER_INTERNER.with(|m| {
        let mut map = m.borrow_mut();
        *map.entry(key)
            .or_insert_with(|| Box::leak(format!("wf::__hr_{key:08x}").into_boxed_str()))
    });
    if !with_ui(|ui| ui.has_rule(interned)) {
        with_ui(|ui| {
            ui.register_sheet(StyleSheet {
                rules: vec![StyleRule {
                    class: interned,
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(1.0)),
                        bg: Some(col),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                }],
            });
        });
    }
    interned
}

fn ensure_builtin_wf_classes() {
    if with_ui(|ui| ui.has_rule("wf::__root")) {
        return;
    }
    with_ui(|ui| {
        ui.register_sheet(StyleSheet {
            rules: vec![
                StyleRule {
                    class: "wf::__root",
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
                    class: "wf::__flow_root",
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
                    class: "wf::__scroll",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Fill),
                        align: Some(forma_core::Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wf::__sticky",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        align: Some(forma_core::Align::Center),
                        pad: Some(Edges::trbl(16.0, 24.0, 8.0, 24.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wf::__self_center",
                    base: StylePatch {
                        h: Some(Size::Fill),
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
                    class: "wf::__text_wrap",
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
                    class: "wf::__text_center",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        justify: Some(forma_core::Justify::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "wf::__text_end",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        justify: Some(forma_core::Justify::End),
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

#[derive(Clone, Copy, Default)]
struct MountCtx {
    uppercase: bool,
    parent_is_col: bool,
    in_inline_row: bool,
    in_between_row: bool,
    text_align: Option<forma_core::Justify>,
    clip_top_radius: f32,
    inherit_text_color: Option<&'static str>,
}

fn emit_spacer_v(parent: NodeId, px: f32) {
    if px <= 0.0 {
        return;
    }
    let key = format!("h-[{}px] shrink-0", px.round() as i32);
    let (cls, _) = ensure_tailwind_class(&key, false);
    let sp = el_col();
    with_ui(|ui| {
        if let Some(c) = cls {
            ui.add_class(sp, c);
        }
        ui.append_child(parent, sp);
    });
}

/// Apply true CSS `mt-*`, `mx-*`/`ml-*`/`mr-*`, and `border-t` 1px top hairline inside a column parent.
/// Returns the target `NodeId` to append the element into.
fn prepare_col_slot(parent: NodeId, ctx: MountCtx, hint: LayoutHint) -> NodeId {
    if !ctx.parent_is_col {
        return parent;
    }
    if hint.margin_top > 0.0 {
        emit_spacer_v(parent, hint.margin_top);
    }
    let target = if hint.margin_left > 0.0 || hint.margin_right > 0.0 {
        let wrap_cls = ensure_margin_wrapper_class(hint.margin_left, hint.margin_right);
        let wrap = el_col();
        with_ui(|ui| {
            ui.add_class(wrap, wrap_cls);
            ui.append_child(parent, wrap);
        });
        wrap
    } else {
        parent
    };
    if let Some(col) = hint.border_top_color {
        let wrap = if target == parent {
            let w = el_col();
            with_ui(|ui| {
                ui.add_class(w, "wf::__flow_root");
                ui.append_child(parent, w);
            });
            w
        } else {
            target
        };
        let hr_cls = ensure_divider_class(col);
        let hr = el_col();
        with_ui(|ui| {
            ui.add_class(hr, hr_cls);
            ui.append_child(wrap, hr);
        });
        return wrap;
    }
    target
}

fn finish_col_slot(target: NodeId, parent: NodeId, ctx: MountCtx, hint: LayoutHint) {
    if !ctx.parent_is_col {
        return;
    }
    if let Some(col) = hint.border_bottom_color {
        let hr_cls = ensure_divider_class(col);
        let hr = el_col();
        with_ui(|ui| {
            ui.add_class(hr, hr_cls);
            ui.append_child(target, hr);
        });
    }
    if hint.margin_bottom > 0.0 {
        emit_spacer_v(parent, hint.margin_bottom);
    }
}

fn collect_shown_displays<'a>(
    content: &'a [WorkflowDisplay],
    scope: &EvalScope<'_>,
    out: &mut Vec<&'a WorkflowDisplay>,
) {
    for d in content {
        if let DisplayType::Condition { condition, content } = &d.r#type {
            if evaluate_condition_scope(condition, scope) {
                collect_shown_displays(content, scope, out);
            }
        } else {
            out.push(d);
        }
    }
}

fn display_has_title(display: &WorkflowDisplay, scope: &EvalScope<'_>, depth: usize) -> bool {
    match &display.r#type {
        DisplayType::Hero { .. } => true,
        DisplayType::Typography {
            role: TextRole::Title | TextRole::Display,
            ..
        } => true,
        _ if depth >= 6 => false,
        DisplayType::Condition { condition, content } => {
            evaluate_condition_scope(condition, scope)
                && content.iter().any(|c| display_has_title(c, scope, depth + 1))
        }
        DisplayType::Div { content }
        | DisplayType::Stack { content, .. }
        | DisplayType::Grid { content, .. }
        | DisplayType::Panel { content, .. }
        | DisplayType::Section { content, .. }
        | DisplayType::Card { content, .. }
        | DisplayType::Form { content, .. }
        | DisplayType::Overlay { content } => {
            content.iter().any(|c| display_has_title(c, scope, depth + 1))
        }
        _ => false,
    }
}

/// Mirror of `open/web/workflow-ui/src/lib/page-title.ts` `needsPageTitle`.
fn needs_page_title(content: &[WorkflowDisplay], scope: &EvalScope<'_>) -> bool {
    let mut shown = Vec::new();
    collect_shown_displays(content, scope, &mut shown);
    let blocks: Vec<&WorkflowDisplay> = shown
        .into_iter()
        .filter(|d| !matches!(d.r#type, DisplayType::Notice { .. }))
        .collect();
    if blocks.is_empty()
        || blocks.iter().all(|d| {
            matches!(
                d.r#type,
                DisplayType::Loader | DisplayType::Empty { loading: true, .. }
            )
        })
    {
        return false;
    }
    !display_has_title(blocks[0], scope, 0)
}

fn extract_sticky_bottom(
    content: &[WorkflowDisplay],
    scope: &EvalScope<'_>,
    sticky_bottom: &mut Vec<WorkflowDisplay>,
) -> Vec<WorkflowDisplay> {
    let mut kept = Vec::with_capacity(content.len());
    for item in content {
        let resolved = interpolate_scope(scope, &item.class);
        let hint = compile_tailwind(&resolved).layout;
        if hint.sticky_bottom {
            let cleaned = resolved
                .split_whitespace()
                .filter(|t| {
                    !matches!(
                        *t,
                        "sticky" | "bottom-0" | "-mx-4" | "-mb-4" | "md:-mx-6" | "md:-mb-6" | "mt-auto"
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            let mut hoisted = item.clone();
            hoisted.class = format!("w-full {cleaned}");
            sticky_bottom.push(hoisted);
        } else {
            kept.push(item.clone());
        }
    }
    kept
}

/// Reactively mount a `Signal<WorkflowResource>` into `parent`.
pub fn mount_workflow_reactive(
    parent: NodeId,
    workflow_sig: Signal<WorkflowResource>,
    on_action: WorkflowActionHandler,
) -> NodeId {
    let anchor = el_slot();
    with_ui(|ui| ui.append_child(parent, anchor));

    let active_scope: Rc<RefCell<Option<ScopeId>>> = Rc::new(RefCell::new(None));
    let mob_sig = create_signal(forma_core::is_mobile_viewport());
    forma_core::on_viewport_resize(move |w, _h| {
        let next = w < forma_core::MOBILE_BREAKPOINT_PX;
        if mob_sig.try_get() != Some(next) {
            mob_sig.set(next);
        }
    });
    create_effect(move || {
        let _mob = mob_sig.get();
        let wf = workflow_sig.get();
        if let Some(old) = active_scope.borrow_mut().take() {
            dispose_scope(old);
        }
        with_ui(|ui| ui.clear_children(anchor));

        let scope = create_scope();
        *active_scope.borrow_mut() = Some(scope);
        let on_action = on_action.clone();
        with_scope(scope, || {
            on_cleanup(move || {
                with_ui(|ui| ui.clear_children(anchor));
            });
            mount_workflow(anchor, &wf, &on_action);
        });
        if std::env::var_os("FORMA_PARITY_PORT").is_none() {
            forma_core::post_ui_task(|| {
                forma_core::focus_first_input();
            });
        }
    });

    anchor
}

fn is_fullscreen_game_display(d: &WorkflowDisplay) -> bool {
    matches!(
        d.r#type,
        DisplayType::MadeArcade
            | DisplayType::MadeCanvas
            | DisplayType::PartyCanvas
            | DisplayType::RemotePlayCanvas
            | DisplayType::LobbyPredictions
            | DisplayType::TracklinesCanvas
            | DisplayType::BattlefieldCanvas
            | DisplayType::Activity { .. }
    )
}

fn contains_fullscreen_game(d: &WorkflowDisplay) -> bool {
    if is_fullscreen_game_display(d) {
        return true;
    }
    match &d.r#type {
        DisplayType::Div { content }
        | DisplayType::Form { content, .. }
        | DisplayType::Stack { content, .. }
        | DisplayType::Condition { content, .. } => content.iter().any(contains_fullscreen_game),
        _ => false,
    }
}

/// Mount a single `WorkflowResource` snapshot into `parent`.
pub fn mount_workflow(
    parent: NodeId,
    workflow: &WorkflowResource,
    on_action: &WorkflowActionHandler,
) -> NodeId {
    ensure_builtin_wf_classes();
    let prev_wf = CURRENT_WORKFLOW.with(|w| w.borrow_mut().replace(workflow.clone()));
    // Mark workflow instances that have no `ShareResult` yet as seen so that when a user
    // later solves a puzzle within this instance, `should_celebrate_share_result` fires once.
    let wf_iid_for_seen = workflow.instance_id.clone();

    let is_embedded_block = !workflow.visuals.is_empty()
        && workflow.visuals.iter().all(|v| {
            matches!(
                v.display,
                VisualDisplay::Block { .. }
                    | VisualDisplay::Notification { .. }
                    | VisualDisplay::Modal { .. }
            )
        });

    let root = el_col();
    with_ui(|ui| {
        ui.add_class(
            root,
            if is_embedded_block {
                "wf::__flow_root"
            } else {
                "wf::__root"
            },
        );
        ui.append_child(parent, root);
    });

    let root_scope = EvalScope::Root(&workflow.inputs);
    let user_val = Value::String(workflow.user_id.clone());
    let user_scope = EvalScope::Bind {
        key: "$user_id",
        val: &user_val,
        index: None,
        parent: &root_scope,
    };
    let client_val = serde_json::json!({ "desktop": true, "renderer": 3 });
    let scope = EvalScope::Bind {
        key: "$client",
        val: &client_val,
        index: None,
        parent: &user_scope,
    };

    let mut sticky_top: Vec<WorkflowDisplay> = Vec::new();
    let mut main_displays: Vec<WorkflowDisplay> = Vec::new();
    let mut sticky_bottom: Vec<WorkflowDisplay> = Vec::new();
    let mut modals: Vec<Vec<WorkflowDisplay>> = Vec::new();
    let mut embedded_chat_id: Option<String> = None;

    let mut titled_first_page = false;
    for v in &workflow.visuals {
        match &v.display {
            VisualDisplay::Page {
                width,
                content,
                backdrop,
                ..
            } => {
                let mut kept = extract_sticky_bottom(content, &scope, &mut sticky_bottom);
                // Hoist trailing `TabBar { style: Bottom }` to sticky bottom dock
                if let Some(last) = kept.last() {
                    if matches!(
                        last.r#type,
                        DisplayType::TabBar {
                            style: TabStyle::Bottom,
                            ..
                        }
                    ) {
                        if let Some(tb) = kept.pop() {
                            sticky_bottom.push(tb);
                        }
                    }
                }
                if !titled_first_page {
                    titled_first_page = true;
                    if let Some((icon_name, ch_title)) = &workflow.host_title {
                        if !ch_title.is_empty() && needs_page_title(&kept, &scope) {
                            let title_cls = if forma_core::is_mobile_viewport() {
                                "text-2xl font-bold tracking-tight text-foreground"
                            } else {
                                "text-2xl leading-8 font-semibold tracking-tight text-foreground"
                            };
                            let host_row = WorkflowDisplay::div(
                                "flex w-full min-w-0 items-center gap-2",
                                vec![
                                    WorkflowDisplay::lucide_icon(
                                        "size-5 shrink-0 text-primary",
                                        icon_name.clone(),
                                    ),
                                    WorkflowDisplay::text(
                                        title_cls,
                                        ch_title.clone(),
                                    ),
                                ],
                            );
                            if let Some(first) = kept.first().cloned() {
                                kept[0] = WorkflowDisplay::div(
                                    "flex w-full min-w-0 flex-col gap-3",
                                    vec![host_row, first],
                                );
                            } else {
                                kept.insert(0, host_row);
                            }
                        }
                    }
                }
                main_displays.push(WorkflowDisplay {
                    class: look::page_cls(*width, *backdrop),
                    mark: None,
                    r#type: DisplayType::Div { content: kept },
                });
            }
            VisualDisplay::Block { class, content } => {
                let kept = extract_sticky_bottom(content, &scope, &mut sticky_bottom);
                let blk_cls = if kept.iter().any(contains_fullscreen_game) && !class.contains("h-") {
                    format!("{class} h-full w-full").trim().to_string()
                } else {
                    class.clone()
                };
                main_displays.push(WorkflowDisplay {
                    class: blk_cls,
                    mark: None,
                    r#type: DisplayType::Div { content: kept },
                });
            }
            VisualDisplay::Tile { content } => {
                let kept = extract_sticky_bottom(content, &scope, &mut sticky_bottom);
                if kept.len() == 1 && is_fullscreen_game_display(&kept[0]) {
                    main_displays.push(kept.into_iter().next().unwrap());
                } else if kept.iter().any(contains_fullscreen_game) {
                    main_displays.push(WorkflowDisplay {
                        class: "flex h-full w-full flex-col".into(),
                        mark: None,
                        r#type: DisplayType::Div { content: kept },
                    });
                } else {
                    main_displays.push(WorkflowDisplay {
                        class: "flex w-full flex-col gap-3 p-4".into(),
                        mark: None,
                        r#type: DisplayType::Div { content: kept },
                    });
                }
            }
            VisualDisplay::Sticky { position, content } => match position {
                StickyPosition::Top => sticky_top.extend(content.iter().cloned()),
                StickyPosition::Bottom | StickyPosition::Toolbar => {
                    sticky_bottom.extend(content.iter().cloned())
                }
            },
            VisualDisplay::Notification { variant, content } => {
                let tone = match variant {
                    NotificationVariant::Success => "Success",
                    NotificationVariant::Warning => "Warning",
                    NotificationVariant::Error => "Danger",
                    NotificationVariant::Info => "Info",
                };
                main_displays.push(WorkflowDisplay {
                    class: format!(
                        "mx-auto flex w-full max-w-4xl items-center gap-3 rounded-xl border px-4 py-3 {}",
                        look::tone_soft(tone, "Muted")
                    ),
                    mark: None,
                    r#type: DisplayType::Div {
                        content: content.clone(),
                    },
                });
            }
            VisualDisplay::Display(d) => main_displays.push(d.clone()),
            VisualDisplay::Modal { content, .. } => modals.push(content.clone()),
            VisualDisplay::Chat { chat_id } => {
                let resolved = interpolate_scope(&scope, chat_id);
                embedded_chat_id = Some(resolved);
            }
            VisualDisplay::Redirect { .. } | VisualDisplay::Other => {}
        }
    }

    let root_ctx = MountCtx {
        uppercase: false,
        parent_is_col: true,
        in_inline_row: false,
        in_between_row: false,
        text_align: None,
        clip_top_radius: 0.0,
        inherit_text_color: None,
    };

    if !sticky_top.is_empty() {
        let bar = el_col();
        with_ui(|ui| {
            ui.add_class(bar, "wf::__sticky");
            ui.append_child(root, bar);
        });
        for d in &sticky_top {
            mount_display(bar, d, &scope, on_action, root_ctx);
        }
    }

    let is_fullscreen_game = main_displays.iter().any(contains_fullscreen_game);

    if let Some(chat_id) = embedded_chat_id {
        if !main_displays.is_empty() {
            let hdr = el_col();
            with_ui(|ui| {
                ui.add_class(hdr, "wf::__sticky");
                ui.append_child(root, hdr);
            });
            for d in &main_displays {
                mount_display(hdr, d, &scope, on_action, root_ctx);
            }
        }
        let chat_wrap = el_col();
        let (fill_cls, _) = ensure_tailwind_class("w-full h-full flex-1 min-h-0 flex flex-col", true);
        with_ui(|ui| {
            if let Some(c) = fill_cls {
                ui.add_class(chat_wrap, c);
            }
            ui.append_child(root, chat_wrap);
        });
        if !try_mount_chat_embed(chat_wrap, &chat_id) {
            let fallback = WorkflowDisplay::div(
                "flex items-center gap-2 rounded-xl border border-white/10 bg-white/[0.03] px-4 py-3 text-xs text-zinc-400",
                vec![
                    WorkflowDisplay::lucide_icon("size-4 text-primary", "message-circle"),
                    WorkflowDisplay::text("", format!("Embedded chat channel ({chat_id})")),
                ],
            );
            mount_display(chat_wrap, &fallback, &scope, on_action, root_ctx);
        }
    } else if (is_embedded_block || is_fullscreen_game)
        && sticky_top.is_empty()
        && sticky_bottom.is_empty()
    {
        for d in &main_displays {
            mount_display(root, d, &scope, on_action, root_ctx);
        }
    } else {
        let scroll = el_scroll();
        with_ui(|ui| {
            ui.add_class(scroll, "wf::__scroll");
            ui.append_child(root, scroll);
        });
        for d in &main_displays {
            mount_display(scroll, d, &scope, on_action, root_ctx);
        }
    }

    if !sticky_bottom.is_empty() {
        let bar = el_col();
        with_ui(|ui| {
            ui.add_class(bar, "wf::__sticky");
            ui.append_child(root, bar);
        });
        for d in &sticky_bottom {
            mount_display(bar, d, &scope, on_action, root_ctx);
        }
    }

    for modal_content in &modals {
        let modal_slot = el_col();
        let ov = el_overlay();
        let (ov_cls, _) = ensure_tailwind_class(
            "fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4",
            true,
        );
        let card = el_col();
        let (card_cls, _) = ensure_tailwind_class(
            "w-full max-w-lg rounded-2xl border border-white/10 bg-zinc-950 p-5 gap-3",
            true,
        );
        with_ui(|ui| {
            ui.add_class(ov, "wf::overlay");
            if let Some(c) = ov_cls {
                ui.add_class(ov, c);
            }
            if let Some(c) = card_cls {
                ui.add_class(card, c);
            }
            ui.set_on_dismiss(ov, move || {
                with_ui(|u| u.clear_children(modal_slot));
            });
            ui.append_child(ov, card);
            ui.append_child(modal_slot, ov);
            ui.append_child(root, modal_slot);
        });
        for d in modal_content {
            mount_display(card, d, &scope, on_action, root_ctx);
        }
    }

    if !wf_iid_for_seen.is_empty() && !wf_iid_for_seen.starts_with("loading-") {
        SEEN_WORKFLOW_INSTANCES.with(|seen| {
            seen.borrow_mut().insert(wf_iid_for_seen);
        });
    }
    CURRENT_WORKFLOW.with(|w| *w.borrow_mut() = prev_wf);
    root
}

fn mount_display(
    parent: NodeId,
    display: &WorkflowDisplay,
    scope: &EvalScope<'_>,
    on_action: &WorkflowActionHandler,
    ctx: MountCtx,
) {
    let resolved_class = interpolate_scope(scope, &display.class);

    match &display.r#type {
        // ── Production `workflow_model::ui` semantic building blocks ──
        DisplayType::Typography {
            text,
            role,
            tone,
            style,
        } => {
            let label = interpolate_scope(scope, text);
            if label.is_empty() {
                return;
            }
            let rtone = look::resolve_tone(tone, scope);
            let mut cls_str = look::text_cls(*role, &rtone, style);
            if let Some(ov) = ctx.inherit_text_color {
                cls_str.push(' ');
                cls_str.push_str(ov);
            }
            let synth = WorkflowDisplay::text(cls_str, label);
            mount_display(parent, &synth, scope, on_action, ctx);
        }
        DisplayType::Stack {
            direction,
            gap,
            align,
            justify,
            wrap,
            content,
        } => {
            let dir_cls = match direction {
                FlexDirection::Col => "flex flex-col",
                FlexDirection::Row => "flex flex-row",
            };
            let is_col = matches!(direction, FlexDirection::Col);
            let wrap_cls = if *wrap { "flex-wrap" } else { "" };
            let fill_row = matches!(direction, FlexDirection::Row)
                && (ctx.parent_is_col || (*wrap && !ctx.in_between_row));
            let is_inline_select_col = is_col
                && !ctx.parent_is_col
                && content.len() == 1
                && matches!(
                    &content[0].r#type,
                    DisplayType::Input { input, .. } if input.get("type").and_then(|t| t.get("Select")).is_some()
                );
            // A Column inside a Row (e.g. poster + text metadata in Now Playing) fills remaining
            // horizontal width (`flex-1 min-w-0`), EXCEPT a compact single-Select wrapper inside a
            // wrapping filter toolbar (`All topics` / `All sources` in News).
            let fill_col_in_row = is_col && !ctx.parent_is_col && !is_inline_select_col;
            let fill_col = is_col && (ctx.parent_is_col || fill_col_in_row);
            let w_cls = if fill_row {
                "w-full"
            } else if fill_col_in_row {
                "flex-1"
            } else {
                ""
            };
            let cls_str = format!(
                "{dir_cls} {w_cls} {} {} {} {wrap_cls} min-w-0",
                look::gap_cls(*gap),
                look::align_cls(*align),
                look::justify_cls(*justify)
            );
            let (cls, hint) = ensure_tailwind_class(&cls_str, fill_col || fill_row);
            let node = if is_col { el_col() } else { el_row() };
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(node, c);
                }
                ui.append_child(parent, node);
            });
            let cctx = MountCtx {
                uppercase: ctx.uppercase || hint.uppercase,
                parent_is_col: is_col,
                in_inline_row: !is_col || is_inline_select_col,
                in_between_row: !is_col && matches!(justify, Justify::Between),
                text_align: ctx.text_align,
                clip_top_radius: 0.0,
                inherit_text_color: ctx.inherit_text_color,
            };
            for child in content {
                mount_display(node, child, scope, on_action, cctx);
            }
        }
        DisplayType::Grid {
            columns,
            gap,
            content,
            fixed,
        } => {
            let mobile = forma_core::is_mobile_viewport();
            let cols = if *fixed {
                (*columns).clamp(1, 8)
            } else if mobile {
                match *columns {
                    0 | 1 | 2 | 3 => 1,
                    4 | 5 => 2,
                    6 => 3,
                    _ => 4,
                }
            } else {
                (*columns).clamp(1, 8)
            };
            let gap_cls = look::gap_cls(*gap);
            // Semantic `Grid { columns, content: [List { items_key, as, content }] }`:
            // expand the List items directly into equal-width `cols` flex-1 grid rows so
            // multi-column card/video grids align cleanly across every row!
            if content.len() == 1 {
                if let DisplayType::List {
                    items_key,
                    r#as,
                    content: item_tpl,
                } = &content[0].r#type
                {
                    let (col_cls, _) =
                        ensure_tailwind_class(&format!("flex w-full flex-col {gap_cls}"), true);
                    let (row_cls, _) = ensure_tailwind_class(
                        &format!("flex w-full flex-row items-stretch {gap_cls}"),
                        true,
                    );
                    let cell_str = "flex flex-1 min-w-0 h-full flex-col";
                    let (cell_cls, _) = ensure_tailwind_class(cell_str, true);
                    let outer = el_col();
                    with_ui(|ui| {
                        if let Some(c) = col_cls {
                            ui.add_class(outer, c);
                        }
                        ui.append_child(parent, outer);
                    });
                    if let Some(Value::Array(items)) = scope.get_nested(items_key) {
                        let c_usize = (cols as usize).max(1);
                        for (row_idx, chunk) in items.chunks(c_usize).enumerate() {
                            let r = el_row();
                            with_ui(|ui| {
                                if let Some(c) = row_cls {
                                    ui.add_class(r, c);
                                }
                                ui.append_child(outer, r);
                            });
                            for (col_idx, item) in chunk.iter().enumerate() {
                                let cell = el_col();
                                with_ui(|ui| {
                                    if let Some(c) = cell_cls {
                                        ui.add_class(cell, c);
                                    }
                                    ui.append_child(r, cell);
                                });
                                let child_scope = EvalScope::Bind {
                                    key: r#as.as_str(),
                                    val: item,
                                    index: Some(row_idx * c_usize + col_idx),
                                    parent: scope,
                                };
                                let cctx = MountCtx {
                                    parent_is_col: true,
                                    ..MountCtx::default()
                                };
                                for child in item_tpl {
                                    mount_display(cell, child, &child_scope, on_action, cctx);
                                }
                            }
                            for _ in chunk.len()..c_usize {
                                let spacer = el_col();
                                with_ui(|ui| {
                                    if let Some(c) = cell_cls {
                                        ui.add_class(spacer, c);
                                    }
                                    ui.append_child(r, spacer);
                                });
                            }
                        }
                    }
                    return;
                }
            }
            let cls_str = format!("grid grid-cols-{cols} w-full {gap_cls}");
            let (cls, _) = ensure_tailwind_class(&cls_str, true);
            let grid_node = if cols == 1 { el_col() } else { el_row() };
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(grid_node, c);
                }
                ui.append_child(parent, grid_node);
            });
            // Render children inside equal-width flex-1 cells per row of `cols`
            if content.len() > cols as usize {
                // Multi-row grid: split into explicit rows of `cols` items so Forma's flex engine lays out clean columns
                let (col_cls, _) = ensure_tailwind_class(&format!("flex w-full flex-col {}", look::gap_cls(*gap)), true);
                let (row_cls, _) = ensure_tailwind_class(&format!("flex w-full flex-row items-stretch {}", look::gap_cls(*gap)), true);
                let cell_str = if mobile { "flex flex-1 min-w-0 h-full flex-col" } else { "flex flex-1 min-w-0 flex-col" };
                let (cell_cls, _) = ensure_tailwind_class(cell_str, true);
                let outer = el_col();
                with_ui(|ui| {
                    ui.clear_children(grid_node);
                    if let Some(c) = col_cls {
                        ui.add_class(outer, c);
                    }
                    ui.append_child(grid_node, outer);
                });
                for chunk in content.chunks(cols as usize) {
                    let r = el_row();
                    with_ui(|ui| {
                        if let Some(c) = row_cls {
                            ui.add_class(r, c);
                        }
                        ui.append_child(outer, r);
                    });
                    for child in chunk {
                        let cell = el_col();
                        with_ui(|ui| {
                            if let Some(c) = cell_cls {
                                ui.add_class(cell, c);
                            }
                            ui.append_child(r, cell);
                        });
                        let cctx = MountCtx {
                            parent_is_col: true,
                            ..MountCtx::default()
                        };
                        mount_display(cell, child, scope, on_action, cctx);
                    }
                    // CSS Grid parity: pad incomplete trailing rows with empty flex-1 cells so lone items stay 1/cols wide
                    for _ in chunk.len()..(cols as usize) {
                        let spacer = el_col();
                        with_ui(|ui| {
                            if let Some(c) = cell_cls {
                                ui.add_class(spacer, c);
                            }
                            ui.append_child(r, spacer);
                        });
                    }
                }
            } else {
                let (cell_cls, _) = ensure_tailwind_class("flex flex-1 min-w-0 flex-col", true);
                for child in content {
                    if let DisplayType::Condition { condition, .. } = &child.r#type {
                        if !evaluate_condition_scope(condition, scope) {
                            continue;
                        }
                    }
                    let cell = el_col();
                    with_ui(|ui| {
                        if let Some(c) = cell_cls {
                            ui.add_class(cell, c);
                        }
                        ui.append_child(grid_node, cell);
                    });
                    let cctx = MountCtx {
                        parent_is_col: true,
                        ..MountCtx::default()
                    };
                    mount_display(cell, child, scope, on_action, cctx);
                }
            }
        }
        DisplayType::Panel { tone, content } => {
            let rtone = look::resolve_tone(tone, scope);
            let cls_str = format!(
                "flex w-full min-w-0 flex-col gap-3 overflow-hidden {}",
                look::panel_cls(&rtone)
            );
            let synth = WorkflowDisplay::div(cls_str, content.clone());
            mount_display(parent, &synth, scope, on_action, ctx);
        }
        DisplayType::Hero {
            eyebrow,
            title,
            lead,
            aside,
            actions,
        } => {
            let hero_cls = "flex w-full min-w-0 flex-col gap-4 py-3";
            let (hcls, _) = ensure_tailwind_class(hero_cls, true);
            let header = el_col();
            with_ui(|ui| {
                if let Some(c) = hcls {
                    ui.add_class(header, c);
                }
                ui.append_child(parent, header);
            });
            let cctx = MountCtx {
                parent_is_col: true,
                ..MountCtx::default()
            };
            if let Some(eb) = eyebrow {
                let s = interpolate_scope(scope, eb);
                if !s.is_empty() {
                    mount_display(
                        header,
                        &WorkflowDisplay::text(
                            look::text_cls(TextRole::Eyebrow, "Default", &TextStyle::default()),
                            s,
                        ),
                        scope,
                        on_action,
                        cctx,
                    );
                }
            }
            let (trow_cls, _) =
                ensure_tailwind_class("flex w-full items-center justify-between gap-4", true);
            let trow = el_row();
            with_ui(|ui| {
                if let Some(c) = trow_cls {
                    ui.add_class(trow, c);
                }
                ui.append_child(header, trow);
            });
            let resolved_title = interpolate_scope(scope, title);
            if !resolved_title.is_empty() {
                mount_display(
                    trow,
                    &WorkflowDisplay::text(
                        format!(
                            "flex-1 {}",
                            look::text_cls(TextRole::Display, "Default", &TextStyle::default())
                        ),
                        resolved_title,
                    ),
                    scope,
                    on_action,
                    MountCtx::default(),
                );
            }
            if !aside.is_empty() {
                let (acls, _) = ensure_tailwind_class("flex shrink-0 items-center gap-3", false);
                let arow = el_row();
                with_ui(|ui| {
                    if let Some(c) = acls {
                        ui.add_class(arow, c);
                    }
                    ui.append_child(trow, arow);
                });
                for ch in aside {
                    mount_display(arow, ch, scope, on_action, MountCtx::default());
                }
            }
            if let Some(ld) = lead {
                let s = interpolate_scope(scope, ld);
                if !s.is_empty() {
                    mount_display(
                        header,
                        &WorkflowDisplay::text(
                            look::text_cls(TextRole::Lead, "Default", &TextStyle::default()),
                            s,
                        ),
                        scope,
                        on_action,
                        cctx,
                    );
                }
            }
            if !actions.is_empty() {
                let (acls, _) =
                    ensure_tailwind_class("flex w-full flex-wrap items-center gap-3 pt-1", true);
                let arow = el_row();
                with_ui(|ui| {
                    if let Some(c) = acls {
                        ui.add_class(arow, c);
                    }
                    ui.append_child(header, arow);
                });
                for ch in actions {
                    mount_display(arow, ch, scope, on_action, MountCtx::default());
                }
            }
        }
        DisplayType::Section {
            eyebrow,
            title,
            lead,
            aside,
            content,
            open,
            ..
        } => {
            // Exact `look.ts:518-521`: no extra `mt-6`/`mt-4` beyond Page's own gap!
            let sec_cls = if *open {
                "flex w-full min-w-0 flex-col gap-4 pt-2"
            } else {
                "flex w-full min-w-0 flex-col gap-5 border-t border-foreground/10 pt-6"
            };
            let (scls, shint) = ensure_tailwind_class(sec_cls, true);
            let target = prepare_col_slot(parent, ctx, shint);
            let sec = el_col();
            with_ui(|ui| {
                if let Some(c) = scls {
                    ui.add_class(sec, c);
                }
                ui.append_child(target, sec);
            });
            let cctx = MountCtx {
                parent_is_col: true,
                ..MountCtx::default()
            };
            let (head_cls, _) =
                ensure_tailwind_class("flex w-full items-center justify-between gap-4", true);
            let hrow = el_row();
            let (lcls, _) = ensure_tailwind_class("flex min-w-0 flex-1 flex-col gap-1.5", true);
            let lcol = el_col();
            with_ui(|ui| {
                if let Some(c) = head_cls {
                    ui.add_class(hrow, c);
                }
                if let Some(c) = lcls {
                    ui.add_class(lcol, c);
                }
                ui.append_child(hrow, lcol);
                ui.append_child(sec, hrow);
            });
            if let Some(eb) = eyebrow {
                let s = interpolate_scope(scope, eb);
                if !s.is_empty() {
                    mount_display(
                        lcol,
                        &WorkflowDisplay::text(
                            look::text_cls(TextRole::Eyebrow, "Default", &TextStyle::default()),
                            s,
                        ),
                        scope,
                        on_action,
                        cctx,
                    );
                }
            }
            let rt = interpolate_scope(scope, title);
            if !rt.is_empty() {
                mount_display(
                    lcol,
                    &WorkflowDisplay::text(
                        look::text_cls(TextRole::Heading, "Default", &TextStyle::default()),
                        rt,
                    ),
                    scope,
                    on_action,
                    cctx,
                );
            }
            if let Some(ld) = lead {
                let s = interpolate_scope(scope, ld);
                if !s.is_empty() {
                    mount_display(
                        lcol,
                        &WorkflowDisplay::text(
                            look::text_cls(TextRole::Body, "Default", &TextStyle::default()),
                            s,
                        ),
                        scope,
                        on_action,
                        cctx,
                    );
                }
            }
            if !aside.is_empty() {
                let (acls, _) = ensure_tailwind_class("flex shrink-0 items-center gap-3", false);
                let arow = el_row();
                with_ui(|ui| {
                    if let Some(c) = acls {
                        ui.add_class(arow, c);
                    }
                    ui.append_child(hrow, arow);
                });
                for ch in aside {
                    mount_display(arow, ch, scope, on_action, MountCtx::default());
                }
            }
            for ch in content {
                mount_display(sec, ch, scope, on_action, cctx);
            }
            finish_col_slot(target, parent, ctx, shint);
        }
        DisplayType::Feature {
            icon,
            title,
            body,
            href,
        } => {
            let resolved_href = href
                .as_deref()
                .map(|h| interpolate_scope(scope, h))
                .unwrap_or_default();
            let card_cls = if !resolved_href.is_empty() {
                "flex w-full gap-4 rounded-2xl border border-foreground/10 bg-foreground/[0.03] p-4 hover:border-primary/40 hover:bg-foreground/[0.05]"
            } else {
                "flex w-full gap-4"
            };
            let (cls, _) = ensure_tailwind_class(card_cls, true);
            let row = el_row();
            let handler = on_action.clone();
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(row, c);
                }
                if !resolved_href.is_empty() {
                    let h = resolved_href.clone();
                    ui.set_on_press(row, move || {
                        let mut m = HashMap::new();
                        m.insert("href".into(), Value::String(h.clone()));
                        handler("__link".into(), m);
                    });
                }
                ui.append_child(parent, row);
            });
            if let Some(ico) = icon {
                let name = interpolate_scope(scope, ico);
                if !name.is_empty() {
                    let (tcls, _) = ensure_tailwind_class(
                        "flex size-10 shrink-0 items-center justify-center rounded-xl bg-primary/10 text-primary",
                        false,
                    );
                    let (icls, _) = ensure_tailwind_class("size-5 text-primary", false);
                    let tile = el_row();
                    let ic = el_icon(name);
                    with_ui(|ui| {
                        if let Some(c) = tcls {
                            ui.add_class(tile, c);
                        }
                        if let Some(c) = icls {
                            ui.add_class(ic, c);
                        }
                        ui.append_child(tile, ic);
                        ui.append_child(row, tile);
                    });
                }
            }
            let (bcls, _) = ensure_tailwind_class("flex min-w-0 flex-1 flex-col gap-1", true);
            let col = el_col();
            with_ui(|ui| {
                if let Some(c) = bcls {
                    ui.add_class(col, c);
                }
                ui.append_child(row, col);
            });
            let cctx = MountCtx {
                parent_is_col: true,
                ..MountCtx::default()
            };
            if !resolved_href.is_empty() {
                let (hcls, _) = ensure_tailwind_class(
                    "flex w-full min-w-0 items-baseline justify-between gap-2",
                    true,
                );
                let (twrap_cls, _) = ensure_tailwind_class("flex flex-1 min-w-0 flex-col", true);
                let hrow = el_row();
                let twrap = el_col();
                with_ui(|ui| {
                    if let Some(c) = hcls {
                        ui.add_class(hrow, c);
                    }
                    if let Some(c) = twrap_cls {
                        ui.add_class(twrap, c);
                    }
                    ui.append_child(hrow, twrap);
                    ui.append_child(col, hrow);
                });
                mount_display(
                    twrap,
                    &WorkflowDisplay::text("text-sm font-semibold leading-5 text-foreground", interpolate_scope(scope, title)),
                    scope,
                    on_action,
                    cctx,
                );
                mount_display(
                    hrow,
                    &WorkflowDisplay::text("shrink-0 text-xs leading-relaxed text-primary", "Open"),
                    scope,
                    on_action,
                    MountCtx::default(),
                );
            } else {
                mount_display(
                    col,
                    &WorkflowDisplay::text("text-sm font-semibold leading-5 text-foreground", interpolate_scope(scope, title)),
                    scope,
                    on_action,
                    cctx,
                );
            }
            let bd = interpolate_scope(scope, body);
            if !bd.is_empty() {
                mount_display(
                    col,
                    &WorkflowDisplay::text("text-[13.9px] leading-[22px] text-muted-foreground", bd),
                    scope,
                    on_action,
                    cctx,
                );
            }
        }
        DisplayType::Chip {
            icon,
            text,
            act,
            state,
        } => {
            let label = interpolate_scope(scope, text);
            let st = state
                .as_deref()
                .map(|s| look::resolve_state(s, scope))
                .unwrap_or_else(|| "Default".into());
            let on = st == "Selected";
            let chip_cls = if act.is_some() {
                if on {
                    "inline-flex items-center gap-2 rounded-full border border-primary/50 bg-primary/15 py-1.5 px-3 text-sm font-medium text-foreground hover:bg-primary/20"
                } else {
                    "inline-flex items-center gap-2 rounded-full border border-foreground/10 bg-foreground/[0.03] py-1.5 px-3 text-sm font-medium text-foreground hover:border-foreground/25 hover:bg-foreground/[0.06]"
                }
            } else {
                "inline-flex items-center gap-2 rounded-full border border-foreground/10 bg-foreground/[0.03] py-1.5 px-3 text-sm font-medium text-foreground"
            };
            let (cls, _) = ensure_tailwind_class(chip_cls, false);
            let chip_node = el_row();
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(chip_node, c);
                }
                if let Some(a) = act {
                    bind_act(ui, chip_node, a, scope, on_action);
                }
                ui.append_child(parent, chip_node);
            });
            if let Some(ico) = icon {
                let name = interpolate_scope(scope, ico);
                if !name.is_empty() {
                    let (icls, _) = ensure_tailwind_class(
                        if act.is_none() || on {
                            "size-4 shrink-0 text-primary"
                        } else {
                            "size-4 shrink-0 text-muted-foreground"
                        },
                        false,
                    );
                    let ic = el_icon(name);
                    with_ui(|ui| {
                        if let Some(c) = icls {
                            ui.add_class(ic, c);
                        }
                        ui.append_child(chip_node, ic);
                    });
                }
            }
            let txt = el_text(label);
            with_ui(|ui| ui.append_child(chip_node, txt));
            if act.is_some() && on {
                let (xcls, _) = ensure_tailwind_class("size-3.5 shrink-0 text-muted-foreground", false);
                let x = el_icon("x");
                with_ui(|ui| {
                    if let Some(c) = xcls {
                        ui.add_class(x, c);
                    }
                    ui.append_child(chip_node, x);
                });
            }
        }
        DisplayType::Notice {
            tone,
            icon,
            title,
            body,
            actions,
        } => {
            let bd = interpolate_scope(scope, body);
            let ttl = title
                .as_deref()
                .map(|t| interpolate_scope(scope, t))
                .unwrap_or_default();
            if bd.is_empty() && ttl.is_empty() {
                return;
            }
            let rtone = look::resolve_tone(tone, scope);
            let box_cls = format!(
                "flex w-full items-start gap-3 rounded-xl border px-4 py-[14px] {}",
                look::tone_soft(&rtone, "Muted")
            );
            let (cls, _) = ensure_tailwind_class(&box_cls, true);
            let row = el_row();
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(row, c);
                }
                ui.append_child(parent, row);
            });
            if let Some(ico) = icon {
                let name = interpolate_scope(scope, ico);
                if !name.is_empty() {
                    let (icls, _) = ensure_tailwind_class(
                        &format!("size-4 shrink-0 {}", look::tone_text(&rtone, "Muted")),
                        false,
                    );
                    let ic = el_icon(name);
                    with_ui(|ui| {
                        if let Some(c) = icls {
                            ui.add_class(ic, c);
                        }
                        ui.append_child(row, ic);
                    });
                }
            }
            let (mcls, _) = ensure_tailwind_class("flex min-w-0 flex-1 flex-col gap-0.5", true);
            let mid = el_col();
            with_ui(|ui| {
                if let Some(c) = mcls {
                    ui.add_class(mid, c);
                }
                ui.append_child(row, mid);
            });
            let cctx = MountCtx {
                parent_is_col: true,
                ..MountCtx::default()
            };
            if !ttl.is_empty() {
                mount_display(
                    mid,
                    &WorkflowDisplay::text("text-sm font-semibold text-foreground", ttl),
                    scope,
                    on_action,
                    cctx,
                );
            }
            if !bd.is_empty() {
                let body_cls = if title.is_some() {
                    "text-sm text-muted-foreground"
                } else {
                    "text-sm text-foreground"
                };
                mount_display(mid, &WorkflowDisplay::text(body_cls, bd), scope, on_action, cctx);
            }
            if !actions.is_empty() {
                let (acls, _) = ensure_tailwind_class("flex shrink-0 items-center gap-2", false);
                let arow = el_row();
                with_ui(|ui| {
                    if let Some(c) = acls {
                        ui.add_class(arow, c);
                    }
                    ui.append_child(row, arow);
                });
                for ch in actions {
                    mount_display(arow, ch, scope, on_action, MountCtx::default());
                }
            }
        }
        DisplayType::TabBar { style, tabs } => {
            let wrap_cls = match style {
                TabStyle::Bottom => "flex w-full justify-center border-t border-foreground/10 bg-background py-2",
                _ => "flex items-center",
            };
            let (wcls, _) = ensure_tailwind_class(wrap_cls, matches!(style, TabStyle::Bottom));
            let (bcls, _) = ensure_tailwind_class(
                "inline-flex items-center gap-0.5 rounded-full border border-foreground/10 bg-foreground/[0.03] p-1.5",
                false,
            );
            let wrap = el_row();
            let bar = el_row();
            with_ui(|ui| {
                if let Some(c) = wcls {
                    ui.add_class(wrap, c);
                }
                if let Some(c) = bcls {
                    ui.add_class(bar, c);
                }
                ui.append_child(wrap, bar);
                ui.append_child(parent, wrap);
            });
            let tab_px = if forma_core::is_mobile_viewport() {
                "px-2"
            } else {
                "px-3"
            };
            for t in tabs {
                let on = evaluate_condition_scope(&t.active, scope);
                let tcls_str = if on {
                    format!("inline-flex h-7 shrink-0 items-center justify-center gap-1.5 rounded-full bg-primary {tab_px} text-xs font-semibold text-primary-foreground whitespace-nowrap transition-all duration-150 active:scale-97")
                } else {
                    format!("inline-flex h-7 shrink-0 items-center justify-center gap-1.5 rounded-full {tab_px} text-xs font-semibold text-muted-foreground transition-all duration-150 hover:text-foreground active:scale-97 whitespace-nowrap")
                };
                let (tcls, _) = ensure_tailwind_class(&tcls_str, false);
                let tab_btn = el_row();
                with_ui(|ui| {
                    if let Some(c) = tcls {
                        ui.add_class(tab_btn, c);
                    }
                    if let Some(href) = &t.href {
                        let h = interpolate_scope(scope, href);
                        let handler = on_action.clone();
                        ui.set_on_press(tab_btn, move || {
                            let mut m = HashMap::new();
                            m.insert("href".into(), Value::String(h.clone()));
                            handler("__link".into(), m);
                        });
                    } else if let Some(act) = &t.act {
                        if !on {
                            bind_act(ui, tab_btn, act, scope, on_action);
                        }
                    }
                    ui.append_child(bar, tab_btn);
                });
                if let Some(ico) = &t.icon {
                    let name = interpolate_scope(scope, ico);
                    if !name.is_empty() {
                        let (icls, _) = ensure_tailwind_class(
                            if on {
                                "size-3.5 shrink-0 text-primary-foreground"
                            } else {
                                "size-3.5 shrink-0 text-muted-foreground"
                            },
                            false,
                        );
                        let ic = el_icon(name);
                        with_ui(|ui| {
                            if let Some(c) = icls {
                                ui.add_class(ic, c);
                            }
                            ui.append_child(tab_btn, ic);
                        });
                    }
                }
                let lbl = el_text(interpolate_scope(scope, &t.label));
                with_ui(|ui| ui.append_child(tab_btn, lbl));
            }
        }
        DisplayType::ButtonGroup { buttons } => {
            let (bcls, _) = ensure_tailwind_class(
                "inline-flex items-center gap-1 rounded-full border border-foreground/10 bg-foreground/[0.03] p-1",
                false,
            );
            let (tcls, _) = ensure_tailwind_class(
                "inline-flex items-center rounded-full px-3.5 py-1.5 text-xs font-semibold whitespace-nowrap text-muted-foreground transition-all duration-150 hover:bg-primary hover:text-primary-foreground active:scale-97",
                false,
            );
            let bar = el_row();
            with_ui(|ui| {
                if let Some(c) = bcls {
                    ui.add_class(bar, c);
                }
                ui.append_child(parent, bar);
            });
            for b in buttons {
                let btn = el_row();
                let txt = el_text(interpolate_scope(scope, &b.label));
                with_ui(|ui| {
                    if let Some(c) = tcls {
                        ui.add_class(btn, c);
                    }
                    bind_act(ui, btn, &b.act, scope, on_action);
                    ui.append_child(btn, txt);
                    ui.append_child(bar, btn);
                });
            }
        }
        DisplayType::Stepper {
            title,
            subtitle,
            previous,
            next,
        } => {
            let (rcls, _) =
                ensure_tailwind_class("flex w-full items-center justify-between gap-3", true);
            let (btn_cls, _) = ensure_tailwind_class(&look::action_cls(ActionLook::Icon, false), false);
            let (ico_cls, _) = ensure_tailwind_class("size-4", false);
            let row = el_row();
            with_ui(|ui| {
                if let Some(c) = rcls {
                    ui.add_class(row, c);
                }
                ui.append_child(parent, row);
            });
            // Prev button
            let prev_btn = el_row();
            let prev_ico = el_icon("chevron-left");
            with_ui(|ui| {
                if let Some(c) = btn_cls {
                    ui.add_class(prev_btn, c);
                }
                if let Some(c) = ico_cls {
                    ui.add_class(prev_ico, c);
                }
                if let Some(a) = previous {
                    bind_act(ui, prev_btn, a, scope, on_action);
                }
                ui.append_child(prev_btn, prev_ico);
                ui.append_child(row, prev_btn);
            });
            // Center title/subtitle
            let (mcls, _) = ensure_tailwind_class("flex min-w-0 flex-1 flex-col items-center", true);
            let mid = el_col();
            let (tcls, _) = ensure_tailwind_class("text-sm font-semibold text-foreground", false);
            let tnode = el_text(interpolate_scope(scope, title));
            let sub_pair = subtitle.as_ref().and_then(|sub| {
                let s = interpolate_scope(scope, sub);
                if s.is_empty() {
                    None
                } else {
                    let (scls, _) = ensure_tailwind_class("text-xs text-muted-foreground", false);
                    Some((scls, el_text(s)))
                }
            });
            with_ui(|ui| {
                if let Some(c) = mcls {
                    ui.add_class(mid, c);
                }
                if let Some(c) = tcls {
                    ui.add_class(tnode, c);
                }
                ui.append_child(mid, tnode);
                if let Some((scls, snode)) = sub_pair {
                    if let Some(c) = scls {
                        ui.add_class(snode, c);
                    }
                    ui.append_child(mid, snode);
                }
                ui.append_child(row, mid);
            });
            // Next button
            let next_btn = el_row();
            let next_ico = el_icon("chevron-right");
            with_ui(|ui| {
                if let Some(c) = btn_cls {
                    ui.add_class(next_btn, c);
                }
                if let Some(c) = ico_cls {
                    ui.add_class(next_ico, c);
                }
                if let Some(a) = next {
                    bind_act(ui, next_btn, a, scope, on_action);
                }
                ui.append_child(next_btn, next_ico);
                ui.append_child(row, next_btn);
            });
        }
        DisplayType::Row {
            lead,
            title,
            meta,
            trail,
            state,
            accent,
            href,
            act,
            ..
        } => {
            let st = look::resolve_state(state, scope);
            let accent_hex = accent
                .as_deref()
                .map(|a| interpolate_scope(scope, a))
                .map(|s| s.trim().to_string())
                .filter(|s| s.starts_with('#') && (s.len() == 4 || s.len() == 7));
            let resolved_href = href
                .as_deref()
                .map(|h| interpolate_scope(scope, h))
                .unwrap_or_default();
            let interactive = !resolved_href.is_empty() || act.is_some();
            let mut shown_trail = Vec::new();
            collect_shown_displays(trail, scope, &mut shown_trail);
            let trail_action_count = shown_trail
                .iter()
                .filter(|cur| {
                    matches!(
                        cur.r#type,
                        DisplayType::Action { .. }
                            | DisplayType::Button { .. }
                            | DisplayType::Link { .. }
                    )
                })
                .count();
            let has_tall_trail = trail_action_count > 0;
            // Exact `row.svelte:19-42`: Row always keeps title/meta on the left and trail actions inline on the right.
            let stack_trail_below = false;
            let py_cls = if has_tall_trail {
                "pt-3 pb-2.5"
            } else if meta.is_some() {
                "py-2"
            } else {
                "py-2.5"
            };
            let accent_cls = if let Some(ref hx) = accent_hex {
                format!("bg-[{hx}]/15 border-l-4 border-l-[{hx}]")
            } else {
                String::new()
            };
            let rcls_str = format!(
                "{} w-full min-w-0 rounded-xl border px-3 {py_cls} {} {} {}",
                if stack_trail_below {
                    "flex flex-col items-stretch gap-2"
                } else {
                    "flex items-center gap-3"
                },
                look::row_state_cls(&st),
                accent_cls,
                if interactive {
                    "hover:border-foreground/25 hover:bg-foreground/[0.05]"
                } else {
                    ""
                }
            );
            let (rcls, _) = ensure_tailwind_class(&rcls_str, true);
            let row = if stack_trail_below { el_col() } else { el_row() };
            with_ui(|ui| {
                if let Some(c) = rcls {
                    ui.add_class(row, c);
                }
                if !resolved_href.is_empty() {
                    let h = resolved_href.clone();
                    let handler = on_action.clone();
                    ui.set_on_press(row, move || {
                        let mut m = HashMap::new();
                        m.insert("href".into(), Value::String(h.clone()));
                        handler("__link".into(), m);
                    });
                } else if let Some(a) = act {
                    bind_act(ui, row, a, scope, on_action);
                }
                ui.append_child(parent, row);
            });
            let content_host = if stack_trail_below && !lead.is_empty() {
                let (hcls, _) = ensure_tailwind_class("flex w-full min-w-0 items-start gap-2.5", true);
                let hrow = el_row();
                with_ui(|ui| {
                    if let Some(c) = hcls {
                        ui.add_class(hrow, c);
                    }
                    ui.append_child(row, hrow);
                });
                hrow
            } else {
                row
            };
            if !lead.is_empty() {
                let (lcls, _) = ensure_tailwind_class("flex shrink-0 items-center gap-2", false);
                let lrow = el_row();
                with_ui(|ui| {
                    if let Some(c) = lcls {
                        ui.add_class(lrow, c);
                    }
                    ui.append_child(content_host, lrow);
                });
                for ch in lead {
                    mount_display(lrow, ch, scope, on_action, MountCtx::default());
                }
            }
            let (mcls, _) = ensure_tailwind_class(
                if stack_trail_below {
                    "flex w-full min-w-0 flex-col gap-1"
                } else {
                    "flex min-w-0 flex-1 flex-col"
                },
                true,
            );
            let mid = el_col();
            let title_tone = if st == "Done" {
                "w-full text-sm font-semibold text-muted-foreground line-through"
            } else if matches!(st.as_str(), "Muted" | "Disabled") {
                "w-full text-sm font-semibold text-muted-foreground"
            } else {
                "w-full text-sm font-semibold text-foreground"
            };
            let (tcls, _) = ensure_tailwind_class(title_tone, true);
            let tnode = el_text(interpolate_scope(scope, title));
            let meta_pair = meta.as_ref().and_then(|mt| {
                let s = interpolate_scope(scope, mt);
                if s.is_empty() {
                    None
                } else {
                    let (mtcls, _) = ensure_tailwind_class("w-full text-xs text-muted-foreground", true);
                    Some((mtcls, el_text(s)))
                }
            });
            with_ui(|ui| {
                if let Some(c) = mcls {
                    ui.add_class(mid, c);
                }
                if let Some(c) = tcls {
                    ui.add_class(tnode, c);
                }
                ui.append_child(mid, tnode);
                if let Some((mtcls, mnode)) = meta_pair {
                    if let Some(c) = mtcls {
                        ui.add_class(mnode, c);
                    }
                    ui.append_child(mid, mnode);
                }
                ui.append_child(content_host, mid);
            });
            if !trail.is_empty() {
                let (trcls, _) = ensure_tailwind_class(
                    if stack_trail_below {
                        "flex w-full items-center justify-end gap-1.5 pt-0.5"
                    } else {
                        "flex shrink-0 items-center gap-2"
                    },
                    stack_trail_below,
                );
                let trow = el_row();
                with_ui(|ui| {
                    if let Some(c) = trcls {
                        ui.add_class(trow, c);
                    }
                    ui.append_child(row, trow);
                });
                for ch in trail {
                    mount_display(trow, ch, scope, on_action, MountCtx::default());
                }
            }
        }
        DisplayType::Choice {
            content,
            state,
            act,
            direction,
        } => {
            let st = look::resolve_state(state, scope);
            let is_col = matches!(direction, FlexDirection::Col);
            let dir_cls = if is_col {
                "flex-col items-stretch justify-center gap-1.5 text-center"
            } else {
                "flex-row flex-wrap items-center gap-3 text-left"
            };
            let is_mob = forma_core::is_mobile_viewport();
            let py_cls = if is_col { "py-2.5" } else { "py-2" };
            let px_cls = if is_mob && is_col { "px-[13.5px]" } else { "px-3" };
            let h_cls = if is_mob && is_col { "h-full " } else { "" };
            let cls_str = format!(
                "flex w-full {h_cls}min-w-0 rounded-xl border {px_cls} {py_cls} {dir_cls} {}",
                look::choice_state_cls(&st)
            );
            let (cls, hint) = ensure_tailwind_class(&cls_str, true);
            let node = if is_col { el_col() } else { el_row() };
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(node, c);
                }
                if st != "Disabled" {
                    bind_act(ui, node, act, scope, on_action);
                }
                ui.append_child(parent, node);
            });
            let cctx = MountCtx {
                parent_is_col: is_col,
                text_align: hint.text_align,
                ..MountCtx::default()
            };
            for ch in content {
                mount_display(node, ch, scope, on_action, cctx);
            }
        }
        DisplayType::Stat { value, label, tone } => {
            let rtone = look::resolve_tone(tone, scope);
            let (bcls, _) = ensure_tailwind_class(
                "flex flex-1 min-w-0 flex-col items-center gap-0.5 rounded-xl border border-foreground/10 bg-foreground/[0.03] px-3 py-2.5",
                true,
            );
            let (vcls, _) =
                ensure_tailwind_class(&format!("text-xl font-bold {}", look::tone_text(&rtone, "Strong")), false);
            let (lcls, _) = ensure_tailwind_class(
                "text-[10px] font-semibold tracking-wider text-muted-foreground uppercase",
                false,
            );
            let card = el_col();
            let vnode = el_text(interpolate_scope(scope, value));
            let lnode = el_text(interpolate_scope(scope, label).to_uppercase());
            with_ui(|ui| {
                if let Some(c) = bcls {
                    ui.add_class(card, c);
                }
                if let Some(c) = vcls {
                    ui.add_class(vnode, c);
                }
                if let Some(c) = lcls {
                    ui.add_class(lnode, c);
                }
                ui.append_child(card, vnode);
                ui.append_child(card, lnode);
                ui.append_child(parent, card);
            });
        }
        DisplayType::Meter {
            label,
            value,
            percent,
            tone,
            ..
        } => {
            let rtone = look::resolve_tone(tone, scope);
            let pct: f32 = interpolate_scope(scope, percent)
                .trim()
                .parse::<f32>()
                .unwrap_or(0.0)
                .clamp(0.0, 100.0);
            let (bcls, _) = ensure_tailwind_class("flex w-full min-w-0 flex-col gap-1.5", true);
            let box_node = el_col();
            with_ui(|ui| {
                if let Some(c) = bcls {
                    ui.add_class(box_node, c);
                }
                ui.append_child(parent, box_node);
            });
            if label.is_some() || value.is_some() {
                let (hcls, _) =
                    ensure_tailwind_class("flex w-full items-center justify-between gap-3 text-xs", true);
                let hrow = el_row();
                let lbl_pair = label.as_ref().map(|l| {
                    let (lcls, _) = ensure_tailwind_class("text-xs text-muted-foreground", false);
                    (lcls, el_text(interpolate_scope(scope, l)))
                });
                let val_pair = value.as_ref().map(|v| {
                    let (vcls, _) = ensure_tailwind_class(
                        "text-xs font-medium text-foreground",
                        false,
                    );
                    (vcls, el_text(interpolate_scope(scope, v)))
                });
                with_ui(|ui| {
                    if let Some(c) = hcls {
                        ui.add_class(hrow, c);
                    }
                    if let Some((lcls, ln)) = lbl_pair {
                        if let Some(c) = lcls {
                            ui.add_class(ln, c);
                        }
                        ui.append_child(hrow, ln);
                    }
                    if let Some((vcls, vn)) = val_pair {
                        if let Some(c) = vcls {
                            ui.add_class(vn, c);
                        }
                        ui.append_child(hrow, vn);
                    }
                    ui.append_child(box_node, hrow);
                });
            }
            let (tcls, _) =
                ensure_tailwind_class("h-1.5 w-full overflow-hidden rounded-full bg-foreground/10", true);
            let (fcls, _) = ensure_tailwind_class(
                &format!("h-full rounded-full {}", look::tone_solid(&rtone, "Primary")),
                false,
            );
            let track = el_col();
            let fill = el_col();
            with_ui(|ui| {
                if let Some(c) = tcls {
                    ui.add_class(track, c);
                }
                if let Some(c) = fcls {
                    ui.add_class(fill, c);
                }
                ui.set_w_pct(fill, pct);
                ui.append_child(track, fill);
                ui.append_child(box_node, track);
            });
        }
        DisplayType::Segments {
            items_key,
            r#as,
            state,
            label,
        } => {
            let (col_cls, _) =
                ensure_tailwind_class("flex w-full min-w-0 flex-col gap-1.5", true);
            let (rcls, _) = ensure_tailwind_class("flex w-full gap-1", true);
            let outer = el_col();
            let row = el_row();
            with_ui(|ui| {
                if let Some(c) = col_cls {
                    ui.add_class(outer, c);
                }
                if let Some(c) = rcls {
                    ui.add_class(row, c);
                }
                ui.append_child(outer, row);
                ui.append_child(parent, outer);
            });
            if let Some(Value::Array(items)) = scope.get_nested(items_key) {
                for (idx, item) in items.iter().enumerate() {
                    let cscope = EvalScope::Bind {
                        key: r#as.as_str(),
                        val: item,
                        index: Some(idx),
                        parent: scope,
                    };
                    let st = look::resolve_state(state, &cscope);
                    let (scls, _) = ensure_tailwind_class(
                        &format!("h-1.5 flex-1 rounded-full {}", look::segment_state_cls(&st)),
                        true,
                    );
                    let seg = el_col();
                    with_ui(|ui| {
                        if let Some(c) = scls {
                            ui.add_class(seg, c);
                        }
                        ui.append_child(row, seg);
                    });
                }
            }
            if let Some(lbl) = label {
                let s = interpolate_scope(scope, lbl);
                if !s.is_empty() {
                    let (lcls, _) =
                        ensure_tailwind_class("text-xs text-muted-foreground/80", false);
                    let ln = el_text(s);
                    with_ui(|ui| {
                        if let Some(c) = lcls {
                            ui.add_class(ln, c);
                        }
                        ui.append_child(outer, ln);
                    });
                }
            }
        }
        DisplayType::Empty {
            icon,
            title,
            body,
            loading,
            actions,
        } => {
            let rt = interpolate_scope(scope, title);
            if *loading {
                let ico_name = icon
                    .as_deref()
                    .map(|s| interpolate_scope(scope, s))
                    .filter(|s| !s.is_empty());
                mount_fun_loader(parent, ico_name.as_deref(), &rt);
                return;
            }
            let (cls, _) = ensure_tailwind_class(
                "flex w-full flex-col items-center gap-2 rounded-2xl border border-foreground/10 px-6 py-10 text-center",
                true,
            );
            let box_node = el_col();
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(box_node, c);
                }
                ui.append_child(parent, box_node);
            });
            if let Some(ico) = icon {
                let name = interpolate_scope(scope, ico);
                if !name.is_empty() {
                    let (icls, _) =
                        ensure_tailwind_class("size-6 text-muted-foreground mb-1", false);
                    let ic = el_icon(name);
                    with_ui(|ui| {
                        if let Some(c) = icls {
                            ui.add_class(ic, c);
                        }
                        ui.append_child(box_node, ic);
                    });
                }
            }
            let cctx = MountCtx {
                parent_is_col: true,
                text_align: Some(forma_core::Justify::Center),
                ..MountCtx::default()
            };
            mount_display(
                box_node,
                &WorkflowDisplay::text("w-full text-center text-sm font-semibold text-foreground", rt),
                scope,
                on_action,
                cctx,
            );
            if let Some(bd) = body {
                let s = interpolate_scope(scope, bd);
                if !s.is_empty() {
                    mount_display(
                        box_node,
                        &WorkflowDisplay::text("w-full text-center text-sm text-muted-foreground", s),
                        scope,
                        on_action,
                        cctx,
                    );
                }
            }
            if !actions.is_empty() {
                let (acls, _) =
                    ensure_tailwind_class("flex flex-wrap justify-center gap-3 mt-2", false);
                let arow = el_row();
                with_ui(|ui| {
                    if let Some(c) = acls {
                        ui.add_class(arow, c);
                    }
                    ui.append_child(box_node, arow);
                });
                for ch in actions {
                    mount_display(arow, ch, scope, on_action, MountCtx::default());
                }
            }
        }
        DisplayType::Person {
            avatar,
            name,
            meta,
            size,
            ..
        } => {
            let rname = interpolate_scope(scope, name);
            let ravatar = interpolate_scope(scope, avatar);
            let (rcls, _) = ensure_tailwind_class("flex min-w-0 items-center gap-2.5", false);
            let row = el_row();
            let av_sz = look::person_avatar_size(*size);
            let (av_cls, _) = ensure_tailwind_class(
                &format!("{av_sz} shrink-0 rounded-lg overflow-hidden bg-primary/15"),
                false,
            );
            let av = if !ravatar.is_empty() && (ravatar.starts_with("http") || ravatar.starts_with("avatar://")) {
                el_image(ravatar)
            } else {
                el_image(format!("avatar://{rname}"))
            };
            let (mcls, _) = ensure_tailwind_class("flex min-w-0 flex-col", false);
            let mid = el_col();
            let (ncls, _) = ensure_tailwind_class("text-sm font-semibold text-foreground", false);
            let nnode = el_text(rname);
            let pmeta_pair = meta.as_ref().and_then(|mt| {
                let s = interpolate_scope(scope, mt);
                if s.is_empty() {
                    None
                } else {
                    let (mtcls, _) = ensure_tailwind_class("text-xs text-muted-foreground", false);
                    Some((mtcls, el_text(s)))
                }
            });
            with_ui(|ui| {
                if let Some(c) = rcls {
                    ui.add_class(row, c);
                }
                if let Some(c) = av_cls {
                    ui.add_class(av, c);
                }
                if let Some(c) = mcls {
                    ui.add_class(mid, c);
                }
                if let Some(c) = ncls {
                    ui.add_class(nnode, c);
                }
                ui.append_child(row, av);
                ui.append_child(mid, nnode);
                if let Some((mtcls, mnode)) = pmeta_pair {
                    if let Some(c) = mtcls {
                        ui.add_class(mnode, c);
                    }
                    ui.append_child(mid, mnode);
                }
                ui.append_child(row, mid);
                ui.append_child(parent, row);
            });
        }
        DisplayType::Member { member, size } => {
            let rname = interpolate_scope(scope, member);
            let synth = WorkflowDisplay {
                class: String::new(),
                mark: None,
                r#type: DisplayType::Person {
                    avatar: String::new(),
                    name: rname,
                    meta: None,
                    size: *size,
                    user: None,
                },
            };
            mount_display(parent, &synth, scope, on_action, ctx);
        }
        DisplayType::AvatarStack {
            items_key,
            r#as,
            avatar,
            name,
            max,
        } => {
            let Some(Value::Array(items)) = scope.get_nested(items_key) else {
                return;
            };
            if items.is_empty() {
                return;
            }
            let (rcls, _) = ensure_tailwind_class("flex items-center gap-1", false);
            let (av_cls, _) =
                ensure_tailwind_class("size-6 shrink-0 rounded-md overflow-hidden bg-primary/15", false);
            let row = el_row();
            with_ui(|ui| {
                if let Some(c) = rcls {
                    ui.add_class(row, c);
                }
                ui.append_child(parent, row);
            });
            let cap = (*max).max(1) as usize;
            for (idx, item) in items.iter().take(cap).enumerate() {
                let cscope = EvalScope::Bind {
                    key: r#as.as_str(),
                    val: item,
                    index: Some(idx),
                    parent: scope,
                };
                let src = interpolate_scope(&cscope, avatar);
                let nm = interpolate_scope(&cscope, name);
                let url = if src.starts_with("http") {
                    src
                } else {
                    format!("avatar://{nm}")
                };
                let img = el_image(url);
                with_ui(|ui| {
                    if let Some(c) = av_cls {
                        ui.add_class(img, c);
                    }
                    ui.append_child(row, img);
                });
            }
            if items.len() > cap {
                let (mcls, _) = ensure_tailwind_class(
                    "rounded-full bg-foreground/10 px-1.5 py-0.5 text-[10px] font-bold text-muted-foreground",
                    false,
                );
                let more = el_text(format!("+{}", items.len() - cap));
                with_ui(|ui| {
                    if let Some(c) = mcls {
                        ui.add_class(more, c);
                    }
                    ui.append_child(row, more);
                });
            }
        }
        DisplayType::Divider { label } => {
            if let Some(lbl) = label {
                let s = interpolate_scope(scope, lbl).to_uppercase();
                let (rcls, _) = ensure_tailwind_class(
                    "flex w-full items-center gap-3 text-[10px] font-semibold tracking-wider text-muted-foreground",
                    true,
                );
                let (lcls, _) = ensure_tailwind_class("h-px flex-1 bg-foreground/10", true);
                let row = el_row();
                let left = el_col();
                let txt = el_text(s);
                let right = el_col();
                with_ui(|ui| {
                    if let Some(c) = rcls {
                        ui.add_class(row, c);
                    }
                    if let Some(c) = lcls {
                        ui.add_class(left, c);
                        ui.add_class(right, c);
                    }
                    ui.append_child(row, left);
                    ui.append_child(row, txt);
                    ui.append_child(row, right);
                    ui.append_child(parent, row);
                });
            } else {
                let hr_cls = ensure_divider_class(Color::rgba(255, 255, 255, 26));
                let hr = el_col();
                with_ui(|ui| {
                    ui.add_class(hr, hr_cls);
                    ui.append_child(parent, hr);
                });
            }
        }
        DisplayType::Log { text } => {
            let s = interpolate_scope(scope, text);
            mount_display(
                parent,
                &WorkflowDisplay::text(
                    "w-full rounded-xl border border-foreground/10 bg-black/50 p-3 font-mono text-xs text-zinc-300",
                    s,
                ),
                scope,
                on_action,
                ctx,
            );
        }
        DisplayType::Split {
            media,
            content,
            rail,
        } => {
            let is_rail = rail.unwrap_or(false);
            let (vw, _) = forma_core::viewport_size();
            let mobile = forma_core::is_mobile_viewport();
            // Match `split.svelte:15` (`hidden @2xl:flex` where @2xl = 672px main pane width, i.e. viewport >= 1340px with sidebars)
            // and `split.svelte:22` (`flex-col @xl:flex-row` where @xl = 576px main pane width).
            let show_rail = !is_rail || (!mobile && vw >= 1340.0);
            let stack_non_rail = !is_rail && (mobile || vw < 1240.0);
            let is_col_split = if is_rail { false } else { stack_non_rail };
            let (rcls, _) = ensure_tailwind_class(
                if is_col_split {
                    "flex w-full flex-col items-stretch gap-5"
                } else {
                    "flex w-full items-start gap-6"
                },
                true,
            );
            let (mcls, _) = ensure_tailwind_class(
                if is_col_split {
                    "flex w-full min-w-0 flex-col gap-4"
                } else {
                    "flex min-w-0 flex-1 flex-col gap-5"
                },
                true,
            );
            let (scls, _) = ensure_tailwind_class(
                if is_col_split {
                    "flex w-full min-w-0 flex-col gap-4"
                } else {
                    "flex w-56 shrink-0 flex-col gap-5"
                },
                is_col_split,
            );
            let row = if is_col_split { el_col() } else { el_row() };
            let main_col = el_col();
            let side_col = el_col();
            with_ui(|ui| {
                if let Some(c) = rcls {
                    ui.add_class(row, c);
                }
                if let Some(c) = mcls {
                    ui.add_class(main_col, c);
                }
                if let Some(c) = scls {
                    ui.add_class(side_col, c);
                }
                ui.append_child(parent, row);
            });
            let cctx = MountCtx {
                parent_is_col: true,
                ..MountCtx::default()
            };
            for ch in content {
                mount_display(main_col, ch, scope, on_action, cctx);
            }
            if show_rail {
                for ch in media {
                    mount_display(side_col, ch, scope, on_action, cctx);
                }
            }
            let has_side = show_rail && with_ui(|ui| !ui.nodes[side_col].children.is_empty());
            with_ui(|ui| {
                if has_side {
                    if is_rail {
                        ui.append_child(row, main_col);
                        ui.append_child(row, side_col);
                    } else {
                        ui.append_child(row, side_col);
                        ui.append_child(row, main_col);
                    }
                } else {
                    ui.append_child(row, main_col);
                }
            });
        }
        DisplayType::ActionBar { content } => {
            let (rcls, _) = ensure_tailwind_class(
                "flex w-full flex-wrap items-center justify-end gap-2 pt-2",
                true,
            );
            let row = el_row();
            with_ui(|ui| {
                if let Some(c) = rcls {
                    ui.add_class(row, c);
                }
                ui.append_child(parent, row);
            });
            for ch in content {
                mount_display(row, ch, scope, on_action, MountCtx::default());
            }
        }
        DisplayType::Media {
            src,
            aspect,
            size,
            shape,
            fit,
            badge,
            caption,
            caption_placement,
            ..
        } => {
            let url = interpolate_scope(scope, src);
            let rad = match shape {
                Shape::Round => "rounded-full",
                Shape::Square => "rounded-none",
                Shape::Rounded => match size {
                    UiSize::ExtraSmall | UiSize::Small => "rounded-md",
                    _ => "rounded-xl",
                },
            };
            let fit_cls = match fit {
                Fit::Contain => "object-contain",
                Fit::Cover => "object-cover",
            };
            let box_sz = look::media_box_cls(*size, *aspect);
            if !caption.is_empty() && matches!(caption_placement, CaptionPlacement::Below) {
                let (wcls, _) = ensure_tailwind_class(
                    &format!("flex w-full h-full flex-col overflow-hidden border border-foreground/10 bg-foreground/[0.03] {rad}"),
                    true,
                );
                let (icls, _) = ensure_tailwind_class(&format!("{box_sz} {fit_cls}"), false);
                let (ccls, _) = ensure_tailwind_class(
                    "flex flex-1 flex-col gap-0.5 bg-foreground/[0.06] px-2.5 py-2",
                    true,
                );
                let card = el_col();
                let cap = el_col();
                let img_opt = if !url.is_empty() && !url.contains('{') {
                    Some(el_image(url))
                } else {
                    None
                };
                if !badge.is_empty() {
                    let stack = forma_core::el_stack();
                    let badge_overlay = el_row();
                    let badge_pill = el_row();
                    let (scls, _) = ensure_tailwind_class(&format!("{box_sz} overflow-hidden"), false);
                    let (bov_cls, _) = ensure_tailwind_class("w-full flex justify-end p-2", true);
                    let (bp_cls, _) = ensure_tailwind_class(
                        "inline-flex items-center gap-1 rounded-full bg-black/80 px-2 py-0.5 text-xs font-medium text-white",
                        false,
                    );
                    with_ui(|ui| {
                        if let Some(c) = wcls {
                            ui.add_class(card, c);
                        }
                        if let Some(c) = scls {
                            ui.add_class(stack, c);
                        }
                        if let Some(c) = bov_cls {
                            ui.add_class(badge_overlay, c);
                        }
                        if let Some(c) = bp_cls {
                            ui.add_class(badge_pill, c);
                        }
                        if let Some(c) = ccls {
                            ui.add_class(cap, c);
                        }
                        if let Some(img) = img_opt {
                            if let Some(c) = icls {
                                ui.add_class(img, c);
                            }
                            ui.append_child(stack, img);
                        }
                        ui.append_child(badge_overlay, badge_pill);
                        ui.append_child(stack, badge_overlay);
                        ui.append_child(card, stack);
                        ui.append_child(card, cap);
                        ui.append_child(parent, card);
                    });
                    for bch in badge {
                        mount_display(badge_pill, bch, scope, on_action, MountCtx::default());
                    }
                } else {
                    with_ui(|ui| {
                        if let Some(c) = wcls {
                            ui.add_class(card, c);
                        }
                        if let Some(c) = ccls {
                            ui.add_class(cap, c);
                        }
                        if let Some(img) = img_opt {
                            if let Some(c) = icls {
                                ui.add_class(img, c);
                            }
                            ui.append_child(card, img);
                        }
                        ui.append_child(card, cap);
                        ui.append_child(parent, card);
                    });
                }
                let cctx = MountCtx {
                    parent_is_col: true,
                    ..MountCtx::default()
                };
                for ch in caption {
                    mount_display(cap, ch, scope, on_action, cctx);
                }
            } else {
                if url.is_empty() || url.contains('{') {
                    return;
                }
                let (icls, _) =
                    ensure_tailwind_class(&format!("{box_sz} {rad} {fit_cls} shrink-0 overflow-hidden"), false);
                let img = el_image(url);
                with_ui(|ui| {
                    if let Some(c) = icls {
                        ui.add_class(img, c);
                    }
                    ui.append_child(parent, img);
                });
            }
        }
        DisplayType::Backdrop {
            color,
            content,
            credit,
            ..
        } => {
            let rcol = interpolate_scope(scope, color);
            let bg = if rcol.starts_with('#') {
                format!("bg-[{rcol}]/25")
            } else {
                "bg-zinc-900".into()
            };
            let (bcls, _) = ensure_tailwind_class(
                &format!("flex w-full flex-col gap-3 rounded-2xl border border-white/10 p-5 {bg}"),
                true,
            );
            let box_node = el_col();
            with_ui(|ui| {
                if let Some(c) = bcls {
                    ui.add_class(box_node, c);
                }
                ui.append_child(parent, box_node);
            });
            let cctx = MountCtx {
                parent_is_col: true,
                ..MountCtx::default()
            };
            for ch in content {
                mount_display(box_node, ch, scope, on_action, cctx);
            }
            let rcred = interpolate_scope(scope, credit);
            if !rcred.is_empty() {
                mount_display(
                    parent,
                    &WorkflowDisplay::text("text-right text-xs text-muted-foreground/70", rcred),
                    scope,
                    on_action,
                    ctx,
                );
            }
        }
        DisplayType::Items {
            items_key,
            r#as,
            layout,
            content,
        } => {
            let Some(Value::Array(items)) = scope.get_nested(items_key) else {
                return;
            };
            if items.is_empty() {
                return;
            }
            match layout {
                ItemsLayout::Grid { columns, gap, .. } => {
                    let cols = (*columns).clamp(1, 8) as usize;
                    let (col_cls, _) = ensure_tailwind_class(
                        &format!("flex w-full flex-col {}", look::gap_cls(*gap)),
                        true,
                    );
                    let (row_cls, _) = ensure_tailwind_class(
                        &format!("flex w-full flex-row items-stretch {}", look::gap_cls(*gap)),
                        true,
                    );
                    let cell_str = if forma_core::is_mobile_viewport() {
                        "flex flex-1 min-w-0 h-full flex-col"
                    } else {
                        "flex flex-1 min-w-0 flex-col"
                    };
                    let (cell_cls, _) = ensure_tailwind_class(cell_str, true);
                    let outer = el_col();
                    with_ui(|ui| {
                        if let Some(c) = col_cls {
                            ui.add_class(outer, c);
                        }
                        ui.append_child(parent, outer);
                    });
                    for (chunk_idx, chunk) in items.chunks(cols).enumerate() {
                        let r = el_row();
                        with_ui(|ui| {
                            if let Some(c) = row_cls {
                                ui.add_class(r, c);
                            }
                            ui.append_child(outer, r);
                        });
                        for (ci, item) in chunk.iter().enumerate() {
                            let idx = chunk_idx * cols + ci;
                            let cell = el_col();
                            with_ui(|ui| {
                                if let Some(c) = cell_cls {
                                    ui.add_class(cell, c);
                                }
                                ui.append_child(r, cell);
                            });
                            let cscope = EvalScope::Bind {
                                key: r#as.as_str(),
                                val: item,
                                index: Some(idx),
                                parent: scope,
                            };
                            let cctx = MountCtx {
                                parent_is_col: true,
                                ..MountCtx::default()
                            };
                            for ch in content {
                                mount_display(cell, ch, &cscope, on_action, cctx);
                            }
                        }
                        for _ in chunk.len()..cols {
                            let spacer = el_col();
                            with_ui(|ui| {
                                if let Some(c) = cell_cls {
                                    ui.add_class(spacer, c);
                                }
                                ui.append_child(r, spacer);
                            });
                        }
                    }
                }
                ItemsLayout::Row { gap } => {
                    // When nested inside a flex-wrap Row (e.g. All news filter bar with alert_chip + items + pickers),
                    // mount directly into `parent` (matching Web's `<div class="contents">`) so all chips & pickers
                    // flow cleanly on the same wrapping line instead of forcing a full-width line break!
                    let target_row = if !ctx.parent_is_col {
                        parent
                    } else {
                        let (rcls, _) = ensure_tailwind_class(
                            &format!("flex w-full flex-wrap items-center {}", look::gap_cls(*gap)),
                            true,
                        );
                        let row = el_row();
                        with_ui(|ui| {
                            if let Some(c) = rcls {
                                ui.add_class(row, c);
                            }
                            ui.append_child(parent, row);
                        });
                        row
                    };
                    let item_ctx = MountCtx {
                        parent_is_col: false,
                        in_inline_row: true,
                        ..MountCtx::default()
                    };
                    for (idx, item) in items.iter().enumerate() {
                        let cscope = EvalScope::Bind {
                            key: r#as.as_str(),
                            val: item,
                            index: Some(idx),
                            parent: scope,
                        };
                        for ch in content {
                            mount_display(target_row, ch, &cscope, on_action, item_ctx);
                        }
                    }
                }
                ItemsLayout::Divided => {
                    let (ccls, _) = ensure_tailwind_class("flex w-full flex-col", true);
                    let hr_cls = ensure_divider_class(Color::rgba(255, 255, 255, 24));
                    let col = el_col();
                    with_ui(|ui| {
                        if let Some(c) = ccls {
                            ui.add_class(col, c);
                        }
                        ui.append_child(parent, col);
                    });
                    let total = items.len();
                    for (idx, item) in items.iter().enumerate() {
                        let cscope = EvalScope::Bind {
                            key: r#as.as_str(),
                            val: item,
                            index: Some(idx),
                            parent: scope,
                        };
                        let cctx = MountCtx {
                            parent_is_col: true,
                            ..MountCtx::default()
                        };
                        for ch in content {
                            mount_display(col, ch, &cscope, on_action, cctx);
                        }
                        if idx + 1 < total {
                            let hr = el_col();
                            with_ui(|ui| {
                                ui.add_class(hr, hr_cls);
                                ui.append_child(col, hr);
                            });
                        }
                    }
                }
                ItemsLayout::Stack { gap } | ItemsLayout::Scroll { gap, .. } => {
                    let (ccls, _) = ensure_tailwind_class(
                        &format!("flex w-full flex-col {}", look::gap_cls(*gap)),
                        true,
                    );
                    let col = el_col();
                    with_ui(|ui| {
                        if let Some(c) = ccls {
                            ui.add_class(col, c);
                        }
                        ui.append_child(parent, col);
                    });
                    let cctx = MountCtx {
                        parent_is_col: true,
                        ..MountCtx::default()
                    };
                    for (idx, item) in items.iter().enumerate() {
                        let cscope = EvalScope::Bind {
                            key: r#as.as_str(),
                            val: item,
                            index: Some(idx),
                            parent: scope,
                        };
                        for ch in content {
                            mount_display(col, ch, &cscope, on_action, cctx);
                        }
                    }
                }
            }
        }
        DisplayType::Action {
            label,
            icon,
            look: alook,
            act,
            full_width,
            submit,
            ..
        } => {
            let lbl = interpolate_scope(scope, label);
            let is_disabled = act
                .disabled
                .as_ref()
                .is_some_and(|c| evaluate_condition_scope(c, scope));
            let stretch = *full_width;
            let mut cls_str = look::action_cls(*alook, stretch);
            if is_disabled {
                cls_str.push_str(" opacity-50");
            }
            let (cls, _) = ensure_tailwind_class(&cls_str, stretch);
            let btn = el_row();
            let form_ctx = if *submit { current_form() } else { None };
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(btn, c);
                }
                if !is_disabled {
                    if let Some(fctx) = form_ctx {
                        let act_id = {
                            let resolved = interpolate_scope(scope, &act.action);
                            if resolved.is_empty() {
                                fctx.server_action_id.clone()
                            } else {
                                resolved
                            }
                        };
                        let base_payload: HashMap<String, Value> = act
                            .inputs
                            .as_ref()
                            .map(|m| {
                                m.iter()
                                    .map(|(k, v)| (k.clone(), interpolate_value_scope(scope, v)))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let values_ref = fctx.values.clone();
                        let handler = on_action.clone();
                        if !act_id.is_empty() {
                            ui.set_on_press(btn, move || {
                                let mut payload = base_payload.clone();
                                for (k, v) in values_ref.borrow().iter() {
                                    payload.insert(k.clone(), v.clone());
                                }
                                handler(act_id.clone(), payload);
                            });
                        }
                    } else {
                        bind_act(ui, btn, act, scope, on_action);
                    }
                }
                ui.append_child(parent, btn);
            });
            if let Some(ico) = icon {
                let name = interpolate_scope(scope, ico);
                if !name.is_empty() {
                    let (icls, _) = ensure_tailwind_class("size-4 shrink-0", false);
                    let ic = el_icon(name);
                    with_ui(|ui| {
                        if let Some(c) = icls {
                            ui.add_class(ic, c);
                        }
                        ui.append_child(btn, ic);
                    });
                }
            }
            if !matches!(alook, ActionLook::Icon) && !lbl.is_empty() {
                let t = el_text(lbl);
                with_ui(|ui| ui.append_child(btn, t));
            }
        }
        DisplayType::Dialog {
            label,
            icon,
            look: dlook,
            title,
            description,
            content,
        } => {
            let lbl = interpolate_scope(scope, label);
            let rtitle = interpolate_scope(scope, title);
            let rdesc = description
                .as_ref()
                .map(|d| interpolate_scope(scope, d))
                .unwrap_or_default();
            let open_sig = create_signal(false);

            let (cls, _) =
                ensure_tailwind_class(&look::action_cls(*dlook, false), false);
            let btn = el_row();
            let ico_pair = icon.as_ref().and_then(|ico| {
                let name = interpolate_scope(scope, ico);
                if name.is_empty() {
                    None
                } else {
                    let (icls, _) = ensure_tailwind_class("size-4 shrink-0", false);
                    Some((icls, el_icon(name)))
                }
            });
            let t = el_text(lbl);
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(btn, c);
                }
                ui.set_on_press(btn, move || open_sig.set(true));
                if let Some((icls, ic)) = ico_pair {
                    if let Some(c) = icls {
                        ui.add_class(ic, c);
                    }
                    ui.append_child(btn, ic);
                }
                ui.append_child(btn, t);
                ui.append_child(parent, btn);
            });

            // Capture snapshot of root scope values so the modal can mount reactively when opened
            let mut snap_inputs = HashMap::new();
            let mut cur_s = Some(scope);
            while let Some(s) = cur_s {
                match s {
                    EvalScope::Root(m) => {
                        for (k, v) in *m {
                            snap_inputs.entry(k.clone()).or_insert_with(|| v.clone());
                        }
                        cur_s = None;
                    }
                    EvalScope::Bind {
                        key, val, parent, ..
                    } => {
                        snap_inputs
                            .entry((*key).to_string())
                            .or_insert_with(|| (*val).clone());
                        cur_s = Some(parent);
                    }
                }
            }
            let content_owned = content.clone();
            let handler_owned = on_action.clone();
            mount_if(
                parent,
                move || open_sig.get(),
                move |slot| {
                    let ov = el_overlay();
        with_ui(|ui| ui.add_class(ov, "wf::overlay"));
                    let (ov_cls, _) = ensure_tailwind_class(
                        "flex items-center justify-center bg-black/70 p-6",
                        true,
                    );
                    let (card_cls, _) = ensure_tailwind_class(
                        "flex w-full max-w-lg flex-col gap-4 rounded-2xl border border-white/15 bg-zinc-950 p-6",
                        true,
                    );
                    let (hdr_cls, _) = ensure_tailwind_class(
                        "flex w-full items-center justify-between gap-3",
                        true,
                    );
                    let (t_cls, _) =
                        ensure_tailwind_class("text-lg font-bold text-foreground", false);
                    let (d_cls, _) =
                        ensure_tailwind_class("text-sm text-muted-foreground", false);
                    let (x_cls, _) = ensure_tailwind_class(
                        "flex size-8 items-center justify-center rounded-full bg-white/10 text-zinc-200 hover:bg-white/20",
                        false,
                    );

                    let card = el_col();
                    let hdr = el_row();
                    let t_node = el_text(rtitle.clone());
                    let close_btn = el_row();
                    let close_ico = el_icon("x");
                    let (icls, _) = ensure_tailwind_class("size-4", false);

                    let desc_node = if !rdesc.is_empty() {
                        Some(el_text(rdesc.clone()))
                    } else {
                        None
                    };

                    with_ui(|ui| {
                        if let Some(c) = ov_cls {
                            ui.add_class(ov, c);
                        }
                        ui.set_on_dismiss(ov, move || open_sig.set(false));
                        if let Some(c) = card_cls {
                            ui.add_class(card, c);
                        }
                        if let Some(c) = hdr_cls {
                            ui.add_class(hdr, c);
                        }
                        if let Some(c) = t_cls {
                            ui.add_class(t_node, c);
                        }
                        if let Some(c) = x_cls {
                            ui.add_class(close_btn, c);
                        }
                        if let Some(c) = icls {
                            ui.add_class(close_ico, c);
                        }
                        ui.set_on_press(close_btn, move || open_sig.set(false));
                        ui.append_child(close_btn, close_ico);
                        ui.append_child(hdr, t_node);
                        ui.append_child(hdr, close_btn);
                        ui.append_child(card, hdr);
                        if let Some(d_node) = desc_node {
                            if let Some(c) = d_cls {
                                ui.add_class(d_node, c);
                            }
                            ui.append_child(card, d_node);
                        }
                        ui.append_child(ov, card);
                        ui.append_child(slot, ov);
                    });

                    let modal_scope = EvalScope::Root(&snap_inputs);
                    let mctx = MountCtx {
                        parent_is_col: true,
                        ..MountCtx::default()
                    };
                    for ch in &content_owned {
                        mount_display(card, ch, &modal_scope, &handler_owned, mctx);
                    }
                },
                None,
            );
        }
        DisplayType::Overlay { content } => {
            let cctx = MountCtx {
                parent_is_col: true,
                ..ctx
            };
            for ch in content {
                mount_display(parent, ch, scope, on_action, cctx);
            }
        }
        DisplayType::Form {
            server_action_id,
            content,
        } => {
            let fctx = FormCtx {
                server_action_id: interpolate_scope(scope, server_action_id),
                values: Rc::new(RefCell::new(HashMap::new())),
            };
            // Match `open/web/workflow-ui/src/lib/components/displays/form.svelte:184`:
            // `<form>` is a plain block wrapper (`gap: 0`) so a surrounding Panel's `gap-3`
            // doesn't inject a phantom 12px gap between the form's Grid and submit row!
            let (form_cls, _) = ensure_tailwind_class("flex w-full min-w-0 flex-col gap-0.5", true);
            let form_box = el_col();
            with_ui(|ui| {
                if let Some(c) = form_cls {
                    ui.add_class(form_box, c);
                }
                ui.append_child(parent, form_box);
            });
            FORM_STACK.with(|s| s.borrow_mut().push(fctx));
            let cctx = MountCtx {
                parent_is_col: true,
                ..ctx
            };
            for ch in content {
                mount_display(form_box, ch, scope, on_action, cctx);
            }
            FORM_STACK.with(|s| {
                s.borrow_mut().pop();
            });
        }
        DisplayType::Discussion {
            reactions,
            comments,
            ..
        } => {
            let (rcls, _) = ensure_tailwind_class("flex flex-wrap items-center gap-1.5 py-1", false);
            let (ccls, _) = ensure_tailwind_class(
                "inline-flex items-center gap-1.5 rounded-full border border-foreground/10 bg-foreground/[0.03] px-2.5 py-1 text-xs font-medium text-muted-foreground",
                false,
            );
            let row = el_row();
            with_ui(|ui| {
                if let Some(c) = rcls {
                    ui.add_class(row, c);
                }
                ui.append_child(parent, row);
            });
            if let Some(Value::Array(list)) = scope.get_nested(reactions) {
                for item in list {
                    let emoji = item.get("emoji").and_then(|v| v.as_str()).unwrap_or("");
                    let count = item.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
                    if !emoji.is_empty() && count > 0 {
                        let pill = el_row();
                        let t = el_text(format!("{emoji} {count}"));
                        with_ui(|ui| {
                            if let Some(c) = ccls {
                                ui.add_class(pill, c);
                            }
                            ui.append_child(pill, t);
                            ui.append_child(row, pill);
                        });
                    }
                }
            }
            let cnt = scope
                .get_nested(comments)
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let pill = el_row();
            let ico = el_icon("message-square");
            let (icls, _) = ensure_tailwind_class("size-3.5 shrink-0", false);
            let txt = el_text(format!(
                "{cnt} {}",
                if cnt == 1 { "comment" } else { "comments" }
            ));
            with_ui(|ui| {
                if let Some(c) = ccls {
                    ui.add_class(pill, c);
                }
                if let Some(c) = icls {
                    ui.add_class(ico, c);
                }
                ui.append_child(pill, ico);
                ui.append_child(pill, txt);
                ui.append_child(row, pill);
            });
        }
        DisplayType::PlayGame {
            label,
            fallback_url,
            ..
        } => {
            let lbl = interpolate_scope(scope, label);
            let url = interpolate_scope(scope, fallback_url);
            let (cls, _) = ensure_tailwind_class(&look::action_cls(ActionLook::Primary, false), false);
            let btn = el_row();
            let txt = el_text(lbl);
            let handler = on_action.clone();
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(btn, c);
                }
                ui.set_on_press(btn, move || {
                    let mut m = HashMap::new();
                    m.insert("href".into(), Value::String(url.clone()));
                    handler("__link".into(), m);
                });
                ui.append_child(btn, txt);
                ui.append_child(parent, btn);
            });
        }
        DisplayType::Countdown {
            until,
            r#as,
            text,
            role,
            tone,
        } => {
            let target = interpolate_scope(scope, until);
            let label = text.replace(&format!("{{{}}}", r#as), &format_time_display(&target));
            let rtone = look::resolve_tone(tone, scope);
            let synth = WorkflowDisplay::text(
                look::text_cls(*role, &rtone, &TextStyle::default()),
                interpolate_scope(scope, &label),
            );
            mount_display(parent, &synth, scope, on_action, ctx);
        }
        DisplayType::Carousel {
            items_key,
            r#as,
            content,
            on_select_action,
            input_map,
            active_key,
        } => {
            let Some(Value::Array(items)) = scope.get_nested(items_key) else {
                return;
            };
            if items.is_empty() {
                return;
            }
            let init_idx = active_key
                .as_deref()
                .and_then(|ak| {
                    items
                        .iter()
                        .position(|it| it.get(ak).and_then(|v| v.as_bool()).unwrap_or(false))
                })
                .unwrap_or(0);
            let idx_sig = create_signal(init_idx);
            let total = items.len();

            let (wrap_cls, _) = ensure_tailwind_class("flex w-full flex-col gap-3", true);
            let (bar_cls, _) =
                ensure_tailwind_class("flex w-full items-center justify-between gap-2", true);
            let (nav_cls, _) = ensure_tailwind_class(
                "flex size-8 shrink-0 items-center justify-center rounded-full border border-white/15 bg-white/[0.05] text-zinc-200 hover:bg-white/15",
                false,
            );
            let (cnt_cls, _) =
                ensure_tailwind_class("text-xs font-mono text-muted-foreground", false);

            let wrap = el_col();
            let slide_host = el_col();
            let (sh_cls, _) = ensure_tailwind_class("flex w-full flex-col", true);
            let nav_bar = el_row();
            let prev_btn = el_row();
            let prev_ico = el_icon("chevron-left");
            let counter = el_text(format!("{} / {total}", init_idx + 1));
            let next_btn = el_row();
            let next_ico = el_icon("chevron-right");
            let (icls, _) = ensure_tailwind_class("size-4", false);

            let items_owned = items.clone();
            let as_owned = r#as.clone();
            let content_owned = content.clone();
            let sel_act = on_select_action.clone();
            let imap = input_map.clone();
            let handler_nav = on_action.clone();

            let dispatch_slide = Rc::new(move |new_idx: usize| {
                idx_sig.set(new_idx);
                if let Some(act) = &sel_act {
                    if let Some(item) = items_owned.get(new_idx) {
                        let empty = HashMap::new();
                        let root_s = EvalScope::Root(&empty);
                        let item_s = EvalScope::Bind {
                            key: as_owned.as_str(),
                            val: item,
                            index: Some(new_idx),
                            parent: &root_s,
                        };
                        let payload: HashMap<String, Value> = imap
                            .as_ref()
                            .map(|m| {
                                m.iter()
                                    .map(|(k, v)| (k.clone(), interpolate_value_scope(&item_s, v)))
                                    .collect()
                            })
                            .unwrap_or_default();
                        handler_nav(act.clone(), payload);
                    }
                }
            });

            let dp_prev = dispatch_slide.clone();
            let dp_next = dispatch_slide.clone();
            with_ui(|ui| {
                if let Some(c) = wrap_cls {
                    ui.add_class(wrap, c);
                }
                if let Some(c) = sh_cls {
                    ui.add_class(slide_host, c);
                }
                if let Some(c) = bar_cls {
                    ui.add_class(nav_bar, c);
                }
                if let Some(c) = nav_cls {
                    ui.add_class(prev_btn, c);
                    ui.add_class(next_btn, c);
                }
                if let Some(c) = icls {
                    ui.add_class(prev_ico, c);
                    ui.add_class(next_ico, c);
                }
                if let Some(c) = cnt_cls {
                    ui.add_class(counter, c);
                }
                ui.set_on_press(prev_btn, move || {
                    let cur = idx_sig.get();
                    let next = if cur == 0 { total - 1 } else { cur - 1 };
                    dp_prev(next);
                });
                ui.set_on_press(next_btn, move || {
                    let cur = idx_sig.get();
                    let next = (cur + 1) % total;
                    dp_next(next);
                });
                ui.append_child(prev_btn, prev_ico);
                ui.append_child(next_btn, next_ico);
                ui.append_child(wrap, slide_host);
                if total > 1 {
                    ui.append_child(nav_bar, prev_btn);
                    ui.append_child(nav_bar, counter);
                    ui.append_child(nav_bar, next_btn);
                    ui.append_child(wrap, nav_bar);
                }
                ui.append_child(parent, wrap);
            });

            let items_render = items.clone();
            let as_render = r#as.clone();
            let handler_render = on_action.clone();
            let mut snap_inputs = HashMap::new();
            let mut cur_s = Some(scope);
            while let Some(s) = cur_s {
                match s {
                    EvalScope::Root(m) => {
                        for (k, v) in *m {
                            snap_inputs.entry(k.clone()).or_insert_with(|| v.clone());
                        }
                        cur_s = None;
                    }
                    EvalScope::Bind {
                        key, val, parent, ..
                    } => {
                        snap_inputs
                            .entry((*key).to_string())
                            .or_insert_with(|| (*val).clone());
                        cur_s = Some(parent);
                    }
                }
            }
            create_effect(move || {
                let active = idx_sig.get().min(items_render.len().saturating_sub(1));
                with_ui(|ui| {
                    ui.clear_children(slide_host);
                    ui.set_text(counter, format!("{} / {total}", active + 1));
                });
                if let Some(item) = items_render.get(active) {
                    let rs = EvalScope::Root(&snap_inputs);
                    let cs = EvalScope::Bind {
                        key: as_render.as_str(),
                        val: item,
                        index: Some(active),
                        parent: &rs,
                    };
                    let cctx = MountCtx {
                        parent_is_col: true,
                        ..MountCtx::default()
                    };
                    for ch in &content_owned {
                        mount_display(slide_host, ch, &cs, &handler_render, cctx);
                    }
                }
            });
        }
        DisplayType::Chart {
            r#type,
            chart_data_key,
            config,
            x,
            y,
            ..
        } => {
            crate::games::mount_chart(parent, *r#type, chart_data_key, config, x, y, scope);
        }
        DisplayType::Video {
            src, poster_src, ..
        } => {
            let vid_url = interpolate_scope(scope, src);
            let poster = poster_src
                .as_deref()
                .map(|p| interpolate_scope(scope, p))
                .unwrap_or_default();
            if !poster.is_empty() || !vid_url.is_empty() {
                let wrap = forma_core::el_stack();
                let (wcls, _) = ensure_tailwind_class(
                    "w-full h-56 rounded-xl bg-black overflow-hidden items-center justify-center",
                    true,
                );
                let poster_node = if !poster.is_empty() {
                    let (icls, _) = ensure_tailwind_class("w-full h-full object-cover", true);
                    Some((el_image(poster), icls))
                } else {
                    None
                };
                let play_nodes = if !vid_url.is_empty() {
                    let play_pill = el_row();
                    let (pcls, _) = ensure_tailwind_class(
                        "size-12 rounded-full bg-black/70 border border-white/25 items-center justify-center",
                        true,
                    );
                    let ico = el_icon("play");
                    let (ic, _) = ensure_tailwind_class("size-5 text-white", false);
                    Some((play_pill, pcls, ico, ic))
                } else {
                    None
                };
                let act = on_action.clone();
                let click_url = vid_url.clone();
                with_ui(|ui| {
                    if let Some(c) = wcls {
                        ui.add_class(wrap, c);
                    }
                    if let Some((img, icls)) = poster_node {
                        if let Some(c) = icls {
                            ui.add_class(img, c);
                        }
                        ui.append_child(wrap, img);
                    }
                    if let Some((play_pill, pcls, ico, ic)) = play_nodes {
                        if let Some(c) = pcls {
                            ui.add_class(play_pill, c);
                        }
                        if let Some(c) = ic {
                            ui.add_class(ico, c);
                        }
                        ui.append_child(play_pill, ico);
                        ui.append_child(wrap, play_pill);
                        ui.set_on_press(wrap, move || {
                            act(
                                "__link".into(),
                                std::collections::HashMap::from([(
                                    "href".into(),
                                    serde_json::Value::String(click_url.clone()),
                                )]),
                            );
                        });
                    }
                    ui.append_child(parent, wrap);
                });
            }
        }
        DisplayType::AudioClip {
            src,
            seconds,
            marks,
        } => {
            let resolved_src = interpolate_scope(scope, src);
            let limit: f64 = interpolate_scope(scope, seconds)
                .parse::<f64>()
                .unwrap_or(4.0)
                .max(0.5);
            let span: f64 = marks
                .iter()
                .copied()
                .fold(limit.max(1.0), f64::max);

            let playing = create_signal(false);
            let position = create_signal(0.0_f64);

            on_cleanup(|| {
                crate::audio::stop_clip();
            });

            let (wrap_cls, _) = ensure_tailwind_class("flex w-full flex-col gap-2", true);
            let (track_cls, _) = ensure_tailwind_class(
                "flex h-3 w-full overflow-hidden rounded-full bg-white/10",
                true,
            );
            let (unlocked_cls, _) = ensure_tailwind_class("h-full bg-white/25", false);
            let (fill_cls, _) = ensure_tailwind_class("h-full bg-primary", false);
            let (ctrl_cls, _) = ensure_tailwind_class("flex items-center gap-3", false);
            let (btn_cls, _) = ensure_tailwind_class(
                "flex size-12 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground hover:bg-primary/90",
                false,
            );
            let (icls, _) = ensure_tailwind_class("size-5", false);
            let (time_cls, _) =
                ensure_tailwind_class("font-mono text-sm text-zinc-300", false);

            let wrap = el_col();
            let track = forma_core::el_stack();
            let unlocked = el_col();
            let fill = el_col();
            let ctrl = el_row();
            let btn = el_row();
            let btn_ico = el_icon("play");
            let fmt_sec = |s: f64| format!("0:{:02}", (s.max(0.0).floor() as u64) % 60);
            let timer_txt = el_text(format!("{} / {}", fmt_sec(0.0), fmt_sec(limit.min(span))));
            let unlocked_pct = ((limit.min(span) / span) * 100.0).clamp(0.0, 100.0) as f32;
            // Pre-allocate stage divider tick mark nodes OUTSIDE `with_ui`!
            let tick_parts = if !marks.is_empty() {
                let tick_row = el_row();
                let (tr_cls, _) = ensure_tailwind_class("flex h-full w-full", true);
                let (tk_cls, _) = ensure_tailwind_class("h-full w-px bg-black/50", false);
                let mut prev_pct = 0.0f32;
                let mut items: Vec<(Option<NodeId>, f32, Option<NodeId>)> = Vec::new();
                for &mk in marks {
                    let p = ((mk / span) * 100.0).clamp(0.0, 100.0) as f32;
                    let seg = (p - prev_pct).max(0.0);
                    prev_pct = p;
                    let sp = if seg > 0.1 { Some(el_col()) } else { None };
                    let tk = if p < 99.5 { Some(el_col()) } else { None };
                    items.push((sp, seg, tk));
                }
                Some((tick_row, tr_cls, tk_cls, items))
            } else {
                None
            };

            let url_for_play = resolved_src.clone();
            with_ui(|ui| {
                if let Some(c) = wrap_cls {
                    ui.add_class(wrap, c);
                }
                if let Some(c) = track_cls {
                    ui.add_class(track, c);
                }
                if let Some(c) = unlocked_cls {
                    ui.add_class(unlocked, c);
                }
                ui.set_w_pct(unlocked, unlocked_pct);
                if let Some(c) = fill_cls {
                    ui.add_class(fill, c);
                }
                ui.set_w_pct(fill, 0.0);
                if let Some(c) = ctrl_cls {
                    ui.add_class(ctrl, c);
                }
                if let Some(c) = btn_cls {
                    ui.add_class(btn, c);
                }
                if let Some(c) = icls {
                    ui.add_class(btn_ico, c);
                }
                if let Some(c) = time_cls {
                    ui.add_class(timer_txt, c);
                }
                ui.set_on_press(btn, move || {
                    if playing.get() {
                        crate::audio::stop_clip();
                        playing.set(false);
                        position.set(0.0);
                    } else {
                        playing.set(true);
                        position.set(0.0);
                        crate::audio::play_clip(
                            url_for_play.clone(),
                            limit,
                            move |pos| position.set(pos),
                            move || {
                                playing.set(false);
                                position.set(0.0);
                            },
                        );
                    }
                });
                ui.append_child(track, unlocked);
                ui.append_child(track, fill);
                if let Some((tick_row, tr_cls, tk_cls, items)) = tick_parts {
                    if let Some(c) = tr_cls {
                        ui.add_class(tick_row, c);
                    }
                    for (sp, seg, tk) in items {
                        if let Some(s) = sp {
                            ui.set_w_pct(s, seg);
                            ui.append_child(tick_row, s);
                        }
                        if let Some(t) = tk {
                            if let Some(c) = tk_cls {
                                ui.add_class(t, c);
                            }
                            ui.append_child(tick_row, t);
                        }
                    }
                    ui.append_child(track, tick_row);
                }
                ui.append_child(btn, btn_ico);
                ui.append_child(ctrl, btn);
                ui.append_child(ctrl, timer_txt);
                ui.append_child(wrap, track);
                ui.append_child(wrap, ctrl);
                ui.append_child(parent, wrap);
            });

            create_effect(move || {
                let is_on = playing.get();
                let pos = position.get();
                let pct = ((pos / span) * 100.0).clamp(0.0, 100.0) as f32;
                let lbl = format!(
                    "0:{:02} / 0:{:02}",
                    (pos.max(0.0).floor() as u64) % 60,
                    (limit.min(span).max(0.0).floor() as u64) % 60
                );
                with_ui(|ui| {
                    ui.set_w_pct(fill, pct);
                    ui.set_text(timer_txt, lbl);
                    ui.set_text(btn_ico, if is_on { "square" } else { "play" }.to_string());
                });
            });
        }
        DisplayType::DotsBoard { board, action } => {
            crate::games::mount_dots_board(parent, board, action, scope, on_action);
        }
        DisplayType::WordWheel { puzzle, action } => {
            crate::games::mount_word_wheel(parent, puzzle, action, scope, on_action);
        }
        DisplayType::SnakeRun { level, action } => {
            crate::games::mount_snake_run(parent, level, action, scope, on_action);
        }
        DisplayType::RailyardBoard {
            board,
            action,
            save_action,
        } => {
            crate::games::mount_railyard_board(parent, board, action, save_action, scope, on_action);
        }

        // ── Classic & shared displays ──
        DisplayType::Condition { condition, content } => {
            if evaluate_condition_scope(condition, scope) {
                for child in content {
                    mount_display(parent, child, scope, on_action, ctx);
                }
            }
        }
        DisplayType::Div { content } => {
            let is_shrink = resolved_class
                .split_whitespace()
                .any(|t| matches!(t, "shrink-0" | "inline-flex" | "w-fit" | "w-auto"));
            let has_w = resolved_class
                .split_whitespace()
                .any(|t| t.starts_with("w-") || t.starts_with("size-"));
            let (cls, hint) = ensure_tailwind_class(
                &resolved_class,
                !is_shrink && !has_w && !resolved_class.contains("flex-row"),
            );
            if hint.is_hidden {
                return;
            }
            let target = prepare_col_slot(parent, ctx, hint);
            let is_col = if hint.is_scroll {
                true
            } else if hint.is_grid && hint.grid_cols.unwrap_or(1) > 1 {
                false
            } else if hint.is_flex && !hint.is_col {
                false
            } else {
                true
            };
            let node = if hint.is_scroll {
                el_scroll()
            } else if !is_col {
                el_row()
            } else {
                el_col()
            };
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(node, c);
                }
                ui.append_child(target, node);
            });
            let child_ctx_base = MountCtx {
                uppercase: ctx.uppercase || hint.uppercase,
                parent_is_col: is_col,
                in_inline_row: false,
                in_between_row: false,
                text_align: hint.text_align.or(ctx.text_align),
                clip_top_radius: 0.0,
                inherit_text_color: ctx.inherit_text_color,
            };
            let top_r = if is_col && hint.clip_top_radius > 1.0 {
                (hint.clip_top_radius - 1.0).max(0.0)
            } else {
                0.0
            };
            for (ci, child) in content.iter().enumerate() {
                let mut cctx = child_ctx_base;
                if ci == 0 && top_r > 0.0 {
                    cctx.clip_top_radius = top_r;
                }
                mount_display(node, child, scope, on_action, cctx);
            }
            finish_col_slot(target, parent, ctx, hint);
        }
        DisplayType::Card { content, layout } => {
            let default_cls = if resolved_class.is_empty() {
                "rounded-xl border border-white/10 bg-card p-4"
            } else {
                &resolved_class
            };
            let (cls, hint) = ensure_tailwind_class(default_cls, true);
            if hint.is_hidden {
                return;
            }
            let target = prepare_col_slot(parent, ctx, hint);
            let is_row =
                matches!(layout, CardLayout::Horizontal) || (hint.is_flex && !hint.is_col);
            let node = if is_row { el_row() } else { el_col() };
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(node, c);
                }
                ui.append_child(target, node);
            });
            let child_ctx = MountCtx {
                uppercase: ctx.uppercase || hint.uppercase,
                parent_is_col: !is_row,
                in_inline_row: false,
                in_between_row: false,
                text_align: hint.text_align.or(ctx.text_align),
                clip_top_radius: 0.0,
                inherit_text_color: ctx.inherit_text_color,
            };
            for child in content {
                mount_display(node, child, scope, on_action, child_ctx);
            }
            finish_col_slot(target, parent, ctx, hint);
        }
        DisplayType::Text { text } => {
            let mut resolved_class = interpolate_scope(scope, &display.class);
            if ctx.clip_top_radius > 0.0
                && resolved_class.contains("bg-")
                && !resolved_class.contains("rounded-")
            {
                resolved_class.push_str(&format!(" rounded-t-[{}px]", ctx.clip_top_radius.round() as i32));
            }
            let (cls, hint) = ensure_tailwind_class(&resolved_class, false);
            if hint.is_hidden {
                return;
            }
            let target = prepare_col_slot(parent, ctx, hint);
            let mut label = interpolate_scope(scope, text);
            if ctx.uppercase || hint.uppercase {
                label = label.to_uppercase();
            } else if hint.capitalize {
                label = label
                    .split_whitespace()
                    .map(|w| {
                        let mut c = w.chars();
                        match c.next() {
                            None => String::new(),
                            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
            }

            let has_explicit_w = resolved_class
                .split_whitespace()
                .any(|t| t.starts_with("w-") || t == "flex-1" || t == "flex-grow");
            let eff_align = hint.text_align.or(if ctx.parent_is_col {
                ctx.text_align
            } else {
                None
            });
            let needs_box = eff_align.is_some() || hint.self_center || hint.is_flex;

            if needs_box {
                let mut wrap_cls = resolved_class.clone();
                if let Some(just) = eff_align {
                    match just {
                        forma_core::Justify::Center => {
                            wrap_cls.push_str(" flex justify-center items-center")
                        }
                        forma_core::Justify::End => {
                            wrap_cls.push_str(" flex justify-end items-center")
                        }
                        forma_core::Justify::Start => {
                            wrap_cls.push_str(" flex justify-start items-center")
                        }
                        _ => {}
                    }
                }
                let force_fill_box = ctx.parent_is_col && !has_explicit_w && !hint.is_flex;
                let (wcls, _) = ensure_tailwind_class(&wrap_cls, force_fill_box);
                let wrap = if hint.is_flex { el_row() } else { el_col() };
                let node = el_text(label);
                let wrap_text_node = !hint.no_wrap && (force_fill_box || has_explicit_w || eff_align.is_some());
                with_ui(|ui| {
                    if let Some(c) = wcls {
                        ui.add_class(wrap, c);
                    }
                    if hint.self_center {
                        ui.add_class(wrap, "wf::__self_center");
                    }
                    if wrap_text_node {
                        match eff_align {
                            Some(forma_core::Justify::Center) => ui.add_class(node, "wf::__text_center"),
                            Some(forma_core::Justify::End) => ui.add_class(node, "wf::__text_end"),
                            _ => ui.add_class(node, "wf::__text_wrap"),
                        }
                    }
                    ui.append_child(wrap, node);
                    ui.append_child(target, wrap);
                });
            } else {
                let should_wrap = ctx.parent_is_col && !has_explicit_w && !hint.no_wrap;
                let node = el_text(label);
                with_ui(|ui| {
                    if let Some(c) = cls {
                        ui.add_class(node, c);
                    }
                    if should_wrap {
                        ui.add_class(node, "wf::__text_wrap");
                    }
                    ui.append_child(target, node);
                });
            }
            if ctx.parent_is_col && hint.margin_bottom > 0.0 {
                emit_spacer_v(parent, hint.margin_bottom);
            }
        }
        DisplayType::Badge {
            variant,
            text,
            tone,
            icon,
        } => {
            let label = interpolate_scope(scope, text);
            if label.is_empty() {
                return;
            }
            let rtone = look::resolve_tone(tone, scope);
            let base_cls = if !tone.is_empty() && rtone != "Default" {
                look::badge_tone_cls(&rtone)
            } else {
                match variant.as_str() {
                    "primary" | "default" => {
                        "rounded-full bg-primary px-2.5 py-0.5 text-xs font-semibold text-primary-foreground"
                    }
                    "outline" => {
                        "rounded-full border border-white/15 px-2.5 py-0.5 text-xs font-medium text-zinc-300"
                    }
                    _ => "rounded-full bg-white/10 px-2.5 py-0.5 text-xs font-medium text-zinc-200",
                }
            };
            let full = if resolved_class.is_empty() {
                format!("inline-flex items-center gap-1 {base_cls}")
            } else {
                format!("inline-flex items-center gap-1 {base_cls} {resolved_class}")
            };
            let (cls, hint) = ensure_tailwind_class(&full, false);
            if hint.is_hidden {
                return;
            }
            let ico_name = icon
                .as_deref()
                .map(|i| interpolate_scope(scope, i))
                .filter(|s| !s.is_empty());
            if let Some(inm) = ico_name {
                let wrap = el_row();
                let ic = el_icon(inm);
                let (icls, _) = ensure_tailwind_class("size-3 shrink-0", false);
                let node = el_text(label);
                with_ui(|ui| {
                    if let Some(c) = cls {
                        ui.add_class(wrap, c);
                    }
                    if let Some(c) = icls {
                        ui.add_class(ic, c);
                    }
                    ui.append_child(wrap, ic);
                    ui.append_child(wrap, node);
                    ui.append_child(parent, wrap);
                });
            } else {
                let node = el_text(label);
                with_ui(|ui| {
                    if let Some(c) = cls {
                        ui.add_class(node, c);
                    }
                    ui.append_child(parent, node);
                });
            }
        }
        DisplayType::Icon {
            lib,
            name,
            url,
            size,
            tone,
            ..
        } => {
            let resolved_name = name
                .as_deref()
                .map(|n| interpolate_scope(scope, n))
                .unwrap_or_default();
            let mut resolved_class = interpolate_scope(scope, &display.class);
            if resolved_class.is_empty() {
                let rtone = look::resolve_tone(tone, scope);
                let tcls = if rtone != "Default" {
                    look::tone_text(&rtone, "Strong")
                } else {
                    ""
                };
                resolved_class = format!("{} {tcls}", look::icon_size_cls(*size));
            }
            if ctx.clip_top_radius > 0.0
                && resolved_class.contains("bg-")
                && !resolved_class.contains("rounded-")
            {
                resolved_class.push_str(&format!(" rounded-t-[{}px]", ctx.clip_top_radius.round() as i32));
            }
            let (cls, hint) = ensure_tailwind_class(&resolved_class, false);
            if hint.is_hidden {
                return;
            }
            let node = match lib {
                IconLibrary::Lucide | IconLibrary::Other => el_icon(resolved_name),
                IconLibrary::Url => {
                    el_image(url.as_deref().map(|u| interpolate_scope(scope, u)).unwrap_or_default())
                }
                IconLibrary::Emoji => el_text(resolved_name),
            };
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(node, c);
                }
                ui.append_child(parent, node);
            });
        }
        DisplayType::Image { src, .. } => {
            let mut resolved_class = interpolate_scope(scope, &display.class);
            if ctx.clip_top_radius > 0.0
                && resolved_class.contains("bg-")
                && !resolved_class.contains("rounded-")
            {
                resolved_class.push_str(&format!(" rounded-t-[{}px]", ctx.clip_top_radius.round() as i32));
            }
            let (cls, hint) = ensure_tailwind_class(&resolved_class, false);
            if hint.is_hidden {
                return;
            }
            let url = interpolate_scope(scope, src);
            if url.trim().is_empty() {
                return;
            }
            let node = el_image(url);
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(node, c);
                }
                ui.append_child(parent, node);
            });
        }
        DisplayType::UserAvatar { key } => {
            let seed = scope
                .get_nested(key)
                .map(value_to_display_string)
                .unwrap_or_else(|| "tawks".into());
            let src = if seed.starts_with("http") || seed.starts_with("avatar://") {
                seed
            } else {
                format!("avatar://{seed}")
            };
            let full = if resolved_class.is_empty() {
                "size-7 rounded-lg".to_string()
            } else {
                format!("rounded-lg {resolved_class}")
            };
            let (cls, _) = ensure_tailwind_class(&full, false);
            let node = el_image(src);
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(node, c);
                }
                ui.append_child(parent, node);
            });
        }
        DisplayType::Button {
            content,
            input_map,
            action_id,
            variant,
            r#type: btn_type,
            ..
        } => {
            let var_str = variant.as_deref().unwrap_or("ghost");
            let fallback = match var_str {
                "default" => "flex items-center justify-center gap-1.5 rounded-md bg-primary px-3 py-1.5 text-sm font-medium text-primary-foreground",
                "secondary" => "flex items-center justify-center gap-1.5 rounded-md bg-white/10 px-3 py-1.5 text-sm text-zinc-200 hover:bg-white/15",
                "outline" => "flex items-center justify-center gap-1.5 rounded-md border border-white/15 px-3 py-1.5 text-sm text-zinc-200 hover:bg-white/10",
                _ => "flex items-center justify-center gap-1.5 rounded-md px-2.5 py-1.5 text-sm text-zinc-300 hover:bg-white/10",
            };
            let full = if resolved_class.is_empty() {
                fallback.to_string()
            } else {
                format!("flex items-center justify-center {resolved_class}")
            };
            let (cls, hint) = ensure_tailwind_class(&full, false);
            if hint.is_hidden {
                return;
            }
            let target = prepare_col_slot(parent, ctx, hint);
            let node = if hint.is_col { el_col() } else { el_row() };

            let form_ctx = if matches!(btn_type, ButtonType::Submit) {
                current_form()
            } else {
                None
            };
            let mut action_id_owned = action_id
                .as_deref()
                .map(|a| interpolate_scope(scope, a))
                .unwrap_or_default();
            if action_id_owned.is_empty() {
                if let Some(fctx) = &form_ctx {
                    action_id_owned = fctx.server_action_id.clone();
                }
            }
            let payload: HashMap<String, Value> = input_map
                .as_ref()
                .map(|m| {
                    m.iter()
                        .map(|(k, v)| (k.clone(), interpolate_value_scope(scope, v)))
                        .collect()
                })
                .unwrap_or_default();
            let handler = on_action.clone();

            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(node, c);
                }
                if !action_id_owned.is_empty() {
                    let values_opt = form_ctx.map(|f| f.values);
                    ui.set_on_press(node, move || {
                        let mut merged = payload.clone();
                        if let Some(vref) = &values_opt {
                            for (k, v) in vref.borrow().iter() {
                                merged.insert(k.clone(), v.clone());
                            }
                        }
                        handler(action_id_owned.clone(), merged);
                    });
                }
                ui.append_child(target, node);
            });

            let child_ctx = MountCtx {
                uppercase: ctx.uppercase || hint.uppercase,
                parent_is_col: hint.is_col,
                in_inline_row: false,
                in_between_row: false,
                text_align: hint.text_align,
                clip_top_radius: 0.0,
                inherit_text_color: ctx.inherit_text_color,
            };
            for child in content {
                mount_display(node, child, scope, on_action, child_ctx);
            }
        }
        DisplayType::List {
            items_key,
            r#as,
            content,
        } => {
            let pre_hint = compile_tailwind(&resolved_class).layout;
            let grid_cols = if pre_hint.is_grid {
                let raw_cols = pre_hint.grid_cols.unwrap_or(1).clamp(1, 8);
                if forma_core::is_mobile_viewport() {
                    match raw_cols {
                        0 | 1 | 2 | 3 => 1,
                        4 | 5 => 2,
                        6 => 3,
                        _ => 4,
                    }
                } else {
                    raw_cols
                }
            } else {
                1
            };
            if pre_hint.is_grid && grid_cols > 1 {
                // Multi-column Tailwind grid List (e.g. `grid grid-cols-3 gap-4`):
                // split into explicit equal-width `flex-1 min-w-0` rows so columns align vertically!
                let gap_tok = resolved_class
                    .split_whitespace()
                    .filter(|t| {
                        let u = t.rsplit(':').next().unwrap_or(t);
                        u.starts_with("gap-")
                    })
                    .last()
                    .and_then(|t| t.rsplit(':').next())
                    .unwrap_or("gap-4");
                let (col_cls, hint) = ensure_tailwind_class(
                    &format!("flex w-full flex-col {gap_tok}"),
                    true,
                );
                if hint.is_hidden {
                    return;
                }
                let (row_cls, _) = ensure_tailwind_class(
                    &format!("flex w-full flex-row items-stretch {gap_tok}"),
                    true,
                );
                let (cell_cls, _) =
                    ensure_tailwind_class("flex flex-1 min-w-0 flex-col", true);
                let target = prepare_col_slot(parent, ctx, hint);
                let outer = el_col();
                with_ui(|ui| {
                    if let Some(c) = col_cls {
                        ui.add_class(outer, c);
                    }
                    ui.append_child(target, outer);
                });
                let child_ctx = MountCtx {
                    uppercase: ctx.uppercase || hint.uppercase,
                    parent_is_col: true,
                    in_inline_row: false,
                    in_between_row: false,
                    text_align: hint.text_align.or(ctx.text_align),
                    clip_top_radius: 0.0,
                    inherit_text_color: ctx.inherit_text_color,
                };
                if let Some(Value::Array(items)) = scope.get_nested(items_key) {
                    let c_usize = (grid_cols as usize).max(1);
                    for (row_idx, chunk) in items.chunks(c_usize).enumerate() {
                        let r = el_row();
                        with_ui(|ui| {
                            if let Some(c) = row_cls {
                                ui.add_class(r, c);
                            }
                            ui.append_child(outer, r);
                        });
                        for (col_idx, item) in chunk.iter().enumerate() {
                            let cell = el_col();
                            with_ui(|ui| {
                                if let Some(c) = cell_cls {
                                    ui.add_class(cell, c);
                                }
                                ui.append_child(r, cell);
                            });
                            let child_scope = EvalScope::Bind {
                                key: r#as.as_str(),
                                val: item,
                                index: Some(row_idx * c_usize + col_idx),
                                parent: scope,
                            };
                            for child in content {
                                mount_display(cell, child, &child_scope, on_action, child_ctx);
                            }
                        }
                        for _ in chunk.len()..c_usize {
                            let spacer = el_col();
                            with_ui(|ui| {
                                if let Some(c) = cell_cls {
                                    ui.add_class(spacer, c);
                                }
                                ui.append_child(r, spacer);
                            });
                        }
                    }
                }
                if ctx.parent_is_col && hint.margin_bottom > 0.0 {
                    emit_spacer_v(parent, hint.margin_bottom);
                }
                return;
            }
            let is_col = if pre_hint.is_flex && !pre_hint.is_col {
                false
            } else {
                true
            };
            let (cls, hint) = ensure_tailwind_class(&resolved_class, is_col);
            if hint.is_hidden {
                return;
            }
            let target = prepare_col_slot(parent, ctx, hint);
            let container = if is_col { el_col() } else { el_row() };
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(container, c);
                }
                ui.append_child(target, container);
            });
            let child_ctx = MountCtx {
                uppercase: ctx.uppercase || hint.uppercase,
                parent_is_col: is_col,
                in_inline_row: false,
                in_between_row: false,
                text_align: hint.text_align.or(ctx.text_align),
                clip_top_radius: 0.0,
                inherit_text_color: ctx.inherit_text_color,
            };
            if let Some(Value::Array(items)) = scope.get_nested(items_key) {
                for (idx, item) in items.iter().enumerate() {
                    // ZERO-COPY lexical scope binding (no HashMap cloning!)
                    let child_scope = EvalScope::Bind {
                        key: r#as.as_str(),
                        val: item,
                        index: Some(idx),
                        parent: scope,
                    };
                    for child in content {
                        mount_display(container, child, &child_scope, on_action, child_ctx);
                    }
                }
            }
            if ctx.parent_is_col && hint.margin_bottom > 0.0 {
                emit_spacer_v(parent, hint.margin_bottom);
            }
        }
        DisplayType::Table {
            items_key,
            r#as,
            headers,
            row,
            section_key,
            section,
            cards,
            row_state,
            row_accent,
            row_link,
            ..
        } => {
            if let Some(tc) = cards {
                mount_table_cards(
                    parent,
                    tc,
                    items_key,
                    r#as,
                    section_key.as_deref(),
                    section,
                    scope,
                    on_action,
                );
                return;
            }
            let table_cls = if resolved_class.is_empty() {
                "flex w-full flex-col rounded-xl border border-white/10 overflow-hidden".to_string()
            } else if !resolved_class.contains("border") {
                format!("{resolved_class} rounded-xl border border-white/10 overflow-hidden")
            } else {
                resolved_class.clone()
            };
            let (cls, hint) = ensure_tailwind_class(&table_cls, true);
            if hint.is_hidden {
                return;
            }
            let target = prepare_col_slot(parent, ctx, hint);
            let table = el_col();
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(table, c);
                }
                ui.append_child(target, table);
            });
            // Compute content-aware column classes from BOTH headers and actual row values
            // so empty-header label columns ("Goals against per game") get `flex-1` instead of `w-7`,
            // compact columns ("Team" = logo + "NJD") don't steal space from "Name" ("New Jersey Devils"),
            // and numeric columns ("League rank" / "10th of 32") never overflow or overlap neighbors!
            let items_slice: &[Value] = match scope.get_nested(items_key) {
                Some(Value::Array(arr)) => arr.as_slice(),
                _ => &[],
            };
            let mut col_widths_px: Vec<f32> = headers
                .iter()
                .map(|h| {
                    let chars = h.label.trim().chars().count() as f32;
                    if chars == 0.0 {
                        0.0
                    } else {
                        chars * 7.8 + 10.0
                    }
                })
                .collect();
            for (idx, item) in items_slice.iter().take(60).enumerate() {
                let child_scope = EvalScope::Bind {
                    key: r#as.as_str(),
                    val: item,
                    index: Some(idx),
                    parent: scope,
                };
                for (i, cell) in row.iter().enumerate() {
                    if i < col_widths_px.len() {
                        let extra_img = if headers.get(i).and_then(|h| h.image.as_ref()).is_some() {
                            26.0
                        } else {
                            0.0
                        };
                        let w = estimate_display_width_px(cell, &child_scope) + extra_img;
                        if w > col_widths_px[i] {
                            col_widths_px[i] = w;
                        }
                    }
                }
            }
            let col_class_strings = compute_table_col_classes(headers, &col_widths_px);
            let col_classes: Vec<Option<&'static str>> = col_class_strings
                .iter()
                .map(|cls_str| ensure_tailwind_class(cls_str, false).0)
                .collect();
            let col_gap = if headers.len() >= 8 { "gap-2" } else { "gap-3" };

            if !headers.is_empty() {
                let hrow_cls_str = format!(
                    "flex w-full items-center {col_gap} border-b border-white/10 bg-white/[0.03] px-3 py-2 text-[11px] font-semibold uppercase tracking-wider text-zinc-400"
                );
                let (hcls, hhint) = ensure_tailwind_class(&hrow_cls_str, true);
                let hrow = el_row();
                with_ui(|ui| {
                    if let Some(c) = hcls {
                        ui.add_class(hrow, c);
                    }
                    ui.append_child(table, hrow);
                });
                for (i, h) in headers.iter().enumerate() {
                    let ccls = col_classes.get(i).copied().flatten();
                    let wrap = el_row();
                    let cell = el_text(h.label.to_uppercase());
                    with_ui(|ui| {
                        if let Some(c) = ccls {
                            ui.add_class(wrap, c);
                        }
                        ui.append_child(wrap, cell);
                        ui.append_child(hrow, wrap);
                    });
                }
                if let Some(col) = hhint.border_bottom_color {
                    let hr_cls = ensure_divider_class(col);
                    let hr = el_col();
                    with_ui(|ui| {
                        ui.add_class(hr, hr_cls);
                        ui.append_child(table, hr);
                    });
                }
            }
            if !items_slice.is_empty() {
                let rrow_cls_str = format!(
                    "flex w-full items-center {col_gap} border-b border-white/[0.06] px-3 py-2 text-sm text-zinc-200"
                );
                let (rcls, rhint) = ensure_tailwind_class(&rrow_cls_str, true);
                let row_hr = rhint.border_bottom_color.map(ensure_divider_class);
                let items = items_slice;

                let total_rows = items.len();
                for (idx, item) in items.iter().enumerate() {
                    let child_scope = EvalScope::Bind {
                        key: r#as.as_str(),
                        val: item,
                        index: Some(idx),
                        parent: scope,
                    };
                    if let Some(sk) = section_key {
                        let sv = interpolate_scope(&child_scope, sk);
                        if !sv.is_empty() && !section.is_empty() {
                            let snode = el_col();
                            let (scls, _) = ensure_tailwind_class("w-full pt-3 pb-1 px-3", true);
                            with_ui(|ui| {
                                if let Some(c) = scls {
                                    ui.add_class(snode, c);
                                }
                                ui.append_child(table, snode);
                            });
                            for sch in section {
                                mount_display(snode, sch, &child_scope, on_action, MountCtx::default());
                            }
                            continue;
                        }
                    }
                    let rnode = el_row();
                    let resolved_row_href = row_link
                        .as_deref()
                        .map(|tpl| interpolate_scope(&child_scope, tpl))
                        .filter(|u| !u.is_empty() && !u.contains('{'));
                    let row_accent_hex = row_accent
                        .as_deref()
                        .map(|a| interpolate_scope(&child_scope, a))
                        .map(|s| s.trim().to_string())
                        .filter(|s| s.starts_with('#') && (s.len() == 4 || s.len() == 7));
                    let row_st = row_state
                        .as_deref()
                        .map(|s| look::resolve_state(s, &child_scope))
                        .unwrap_or_else(|| "Default".into());
                    let effective_rcls = if row_accent_hex.is_some() || row_st != "Default" {
                        let accent_cls = if let Some(ref hx) = row_accent_hex {
                            format!("bg-[{hx}]/16 border-l-[3px] border-l-[{hx}]")
                        } else {
                            String::new()
                        };
                        let st_cls = if row_st != "Default" {
                            look::row_state_cls(&row_st)
                        } else {
                            ""
                        };
                        let custom_str = format!(
                            "flex w-full items-center {col_gap} border-b border-white/[0.06] px-3 py-2 text-sm text-zinc-200 {st_cls} {accent_cls}"
                        );
                        ensure_tailwind_class(&custom_str, true).0
                    } else {
                        rcls
                    };
                    let handler_row = on_action.clone();
                    with_ui(|ui| {
                        if let Some(c) = effective_rcls {
                            ui.add_class(rnode, c);
                        }
                        if let Some(href_val) = resolved_row_href {
                            ui.set_on_press(rnode, move || {
                                let mut m = HashMap::new();
                                m.insert("href".into(), Value::String(href_val.clone()));
                                handler_row("__link".into(), m);
                            });
                        }
                        ui.append_child(table, rnode);
                    });
                    for (i, cell) in row.iter().enumerate() {
                        if let Some(&ccls) = col_classes.get(i) {
                            let wrap = el_row();
                            let img_pair = headers
                                .get(i)
                                .and_then(|h| h.image.as_deref())
                                .map(|tpl| interpolate_scope(&child_scope, tpl))
                                .filter(|u| !u.is_empty() && !u.contains('{'))
                                .map(|url| {
                                    let (icls, _) = ensure_tailwind_class(
                                        "size-6 shrink-0 object-contain mr-1.5",
                                        false,
                                    );
                                    (icls, el_image(url))
                                });
                            with_ui(|ui| {
                                if let Some(c) = ccls {
                                    ui.add_class(wrap, c);
                                }
                                if let Some((icls, img)) = img_pair {
                                    if let Some(c) = icls {
                                        ui.add_class(img, c);
                                    }
                                    ui.append_child(wrap, img);
                                }
                                ui.append_child(rnode, wrap);
                            });
                            mount_display(wrap, cell, &child_scope, on_action, MountCtx::default());
                        } else {
                            mount_display(rnode, cell, &child_scope, on_action, MountCtx::default());
                        }
                    }
                    if idx + 1 < total_rows {
                        if let Some(hr_cls) = row_hr {
                            let hr = el_col();
                            with_ui(|ui| {
                                ui.add_class(hr, hr_cls);
                                ui.append_child(table, hr);
                            });
                        }
                    }
                }
            }
        }
        DisplayType::Progress {
            progress_percentage_key,
            percentage_class,
            tone,
        } => {
            let pct = scope
                .get_nested(progress_percentage_key)
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as f32;
            let track_cls = if resolved_class.is_empty() {
                "h-2 w-full overflow-hidden rounded-full bg-white/10"
            } else {
                &resolved_class
            };
            let fill_cls = if !percentage_class.is_empty() {
                format!("transition-[width] duration-300 {percentage_class}")
            } else if !tone.is_empty() {
                let rtone = look::resolve_tone(tone, scope);
                format!(
                    "h-full rounded-full transition-[width] duration-300 {}",
                    look::tone_solid(&rtone, "Primary")
                )
            } else {
                "h-full rounded-full bg-primary transition-[width] duration-300".into()
            };
            let (tc, _) = ensure_tailwind_class(track_cls, true);
            let (fc, _) = ensure_tailwind_class(&fill_cls, false);
            let track = el_col();
            let fill = el_col();
            with_ui(|ui| {
                if let Some(c) = tc {
                    ui.add_class(track, c);
                }
                if let Some(c) = fc {
                    ui.add_class(fill, c);
                }
                ui.set_w_pct(fill, pct);
                ui.append_child(track, fill);
                ui.append_child(parent, track);
            });
        }
        DisplayType::Link {
            href,
            content,
            style,
            thumb,
        } => {
            let mut resolved_class = interpolate_scope(scope, &display.class);
            if resolved_class.is_empty() {
                resolved_class = look::link_cls(*style).to_string();
            }
            if ctx.clip_top_radius > 0.0
                && resolved_class.contains("bg-")
                && !resolved_class.contains("rounded-")
            {
                resolved_class.push_str(&format!(" rounded-t-[{}px]", ctx.clip_top_radius.round() as i32));
            }
            let thumb_url = thumb
                .as_deref()
                .map(|t| interpolate_scope(scope, t))
                .filter(|u| !u.is_empty() && !u.contains('{'));
            let has_block_child = content.iter().any(|c| {
                matches!(
                    c.r#type,
                    DisplayType::Media { .. }
                        | DisplayType::Image { .. }
                        | DisplayType::Stack { .. }
                        | DisplayType::Card { .. }
                        | DisplayType::Grid { .. }
                )
            });
            let force_fill = matches!(style, LinkStyle::Card | LinkStyle::Entry)
                || thumb_url.is_some()
                || (ctx.parent_is_col && !ctx.in_inline_row && has_block_child);
            let (cls, hint) = ensure_tailwind_class(&resolved_class, force_fill);
            if hint.is_hidden {
                return;
            }
            let target = prepare_col_slot(parent, ctx, hint);
            let is_row = thumb_url.is_some()
                || matches!(style, LinkStyle::Primary | LinkStyle::Secondary)
                || (hint.is_flex && !hint.is_col);
            let node = if is_row { el_row() } else { el_col() };
            let resolved_href = interpolate_scope(scope, href);
            let handler = on_action.clone();
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(node, c);
                }
                if !resolved_href.is_empty() {
                    let href_owned = resolved_href.clone();
                    ui.set_on_press(node, move || {
                        let mut map = HashMap::new();
                        map.insert("href".into(), Value::String(href_owned.clone()));
                        handler("__link".into(), map);
                    });
                }
                ui.append_child(target, node);
            });
            if let Some(turl) = thumb_url {
                let (bcls, _) = ensure_tailwind_class("flex min-w-0 flex-1 flex-col gap-2", true);
                let body_col = el_col();
                let (tcls, _) = ensure_tailwind_class(
                    "ml-3 size-24 shrink-0 rounded-xl bg-foreground/5 object-cover overflow-hidden",
                    false,
                );
                let img = el_image(turl);
                with_ui(|ui| {
                    if let Some(c) = bcls {
                        ui.add_class(body_col, c);
                    }
                    if let Some(c) = tcls {
                        ui.add_class(img, c);
                    }
                    ui.append_child(node, body_col);
                    ui.append_child(node, img);
                });
                let cctx = MountCtx {
                    parent_is_col: true,
                    ..MountCtx::default()
                };
                for child in content {
                    mount_display(body_col, child, scope, on_action, cctx);
                }
            } else {
                let child_ctx = MountCtx {
                    uppercase: ctx.uppercase || hint.uppercase,
                    parent_is_col: !is_row,
                    in_inline_row: false,
                    in_between_row: false,
                    text_align: hint.text_align.or(ctx.text_align),
                    clip_top_radius: 0.0,
                    inherit_text_color: match style {
                        LinkStyle::Primary => Some("text-primary-foreground font-semibold"),
                        LinkStyle::Secondary => Some("text-foreground font-semibold"),
                        LinkStyle::Inline => Some("text-primary"),
                        _ => ctx.inherit_text_color,
                    },
                };
                for child in content {
                    mount_display(node, child, scope, on_action, child_ctx);
                }
            }
        }
        DisplayType::Input { id, input } => {
            if let Some(select) = input.get("type").and_then(|t| t.get("Select")) {
                mount_select_input(parent, id, input, select, scope, on_action, ctx);
                return;
            }
            if let Some(cb) = input.get("type").and_then(|t| t.get("Checkbox")) {
                let lbl = cb
                    .get("label")
                    .and_then(|v| v.as_str())
                    .map(|s| interpolate_scope(scope, s))
                    .unwrap_or_else(|| id.clone());
                mount_bool_input(parent, id, input, &lbl, false, scope, on_action);
                return;
            }
            if input.get("type").and_then(|t| t.as_str()) == Some("Switch")
                || input.get("type").and_then(|t| t.get("Switch")).is_some()
            {
                let lbl = input
                    .get("label")
                    .and_then(|v| v.as_str())
                    .map(|s| interpolate_scope(scope, s))
                    .unwrap_or_default();
                mount_bool_input(parent, id, input, &lbl, true, scope, on_action);
                return;
            }
            if let Some(sfl) = input
                .get("type")
                .and_then(|t| t.get("SelectFromList").or_else(|| t.get("MultiSelectFromList")))
            {
                let multi = input
                    .get("type")
                    .and_then(|t| t.get("MultiSelectFromList"))
                    .is_some();
                mount_select_from_list(parent, id, input, sfl, multi, scope, on_action);
                return;
            }

            let is_textarea = input.get("type").and_then(|t| t.get("TextArea")).is_some();
            let base_input_cls = if is_textarea {
                "min-h-[84px] w-full rounded-md border border-white/15 bg-zinc-900/90 p-3 text-sm text-zinc-200"
            } else {
                "h-9 w-full rounded-md border border-white/15 bg-zinc-900/90 px-3 py-1 text-sm text-zinc-200"
            };
            let merged_input_cls = if resolved_class.is_empty() {
                base_input_cls.to_string()
            } else {
                format!("{base_input_cls} {resolved_class}")
            };
            let (cls, _) = ensure_tailwind_class(&merged_input_cls, true);
            let node = el_input();
            let initial = scope
                .get_nested(id)
                .map(value_to_display_string)
                .or_else(|| input.get("default_value").map(value_to_display_string))
                .unwrap_or_default();
            let fctx = current_form();
            if let Some(f) = &fctx {
                f.values
                    .borrow_mut()
                    .insert(id.clone(), Value::String(initial.clone()));
            }
            let id_change = id.clone();
            let fctx_change = fctx.clone();
            let id_submit = id.clone();
            let fctx_submit = fctx.clone();
            let on_action_sub = on_action.clone();
            let placeholder = input
                .get("placeholder")
                .and_then(|v| v.as_str())
                .or_else(|| {
                    input
                        .get("type")
                        .and_then(|t| {
                            t.get("Text")
                                .or_else(|| t.get("TextArea"))
                                .or_else(|| t.get("Number"))
                                .or_else(|| t.get("Date"))
                        })
                        .and_then(|obj| obj.get("placeholder"))
                        .and_then(|v| v.as_str())
                })
                .map(|s| interpolate_scope(scope, s));

            let val_sig = create_signal(initial.clone());
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(node, c);
                }
                ui.bind_input(node, val_sig);
                if let Some(ph) = placeholder {
                    ui.set_placeholder(node, ph);
                }
                ui.set_on_submit(node, move || {
                    if let Some(f) = &fctx_submit {
                        f.values
                            .borrow_mut()
                            .insert(id_submit.clone(), Value::String(val_sig.get_untracked()));
                        if !f.server_action_id.is_empty() {
                            let payload = f.values.borrow().clone();
                            on_action_sub(f.server_action_id.clone(), payload);
                        }
                    }
                });
                ui.append_child(parent, node);
            });
            create_effect(move || {
                let v = val_sig.get();
                if let Some(f) = &fctx_change {
                    f.values
                        .borrow_mut()
                        .insert(id_change.clone(), Value::String(v));
                }
            });
        }
        DisplayType::ScoreTicker { value_key, icon } => {
            let (cls, _) = ensure_tailwind_class(&resolved_class, false);
            let row = el_row();
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(row, c);
                }
                ui.append_child(parent, row);
            });
            mount_display(row, icon, scope, on_action, MountCtx::default());
            let val = scope
                .get_nested(value_key)
                .map(value_to_display_string)
                .unwrap_or_else(|| "0".into());
            let txt = el_text(val);
            with_ui(|ui| ui.append_child(row, txt));
        }
        DisplayType::Time {
            key, role, tone, ..
        } => {
            let raw = if key.contains('{') {
                interpolate_scope(scope, key)
            } else {
                scope
                    .get_nested(key)
                    .map(value_to_display_string)
                    .unwrap_or_default()
            };
            let formatted = format_time_display(&raw);
            let mut resolved_class = interpolate_scope(scope, &display.class);
            if resolved_class.is_empty() {
                let rtone = look::resolve_tone(tone, scope);
                resolved_class = look::text_cls(*role, &rtone, &TextStyle::default());
            }
            if ctx.clip_top_radius > 0.0
                && resolved_class.contains("bg-")
                && !resolved_class.contains("rounded-")
            {
                resolved_class.push_str(&format!(" rounded-t-[{}px]", ctx.clip_top_radius.round() as i32));
            }
            let (cls, hint) = ensure_tailwind_class(&resolved_class, false);
            if hint.is_hidden {
                return;
            }
            let node = el_text(formatted);
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(node, c);
                }
                ui.append_child(parent, node);
            });
        }
        DisplayType::Wysiwyg { content_key } => {
            let text = scope
                .get_nested(content_key)
                .map(extract_wysiwyg_text)
                .unwrap_or_default();
            if text.is_empty() {
                return;
            }
            let mut resolved_class = interpolate_scope(scope, &display.class);
            if ctx.clip_top_radius > 0.0
                && resolved_class.contains("bg-")
                && !resolved_class.contains("rounded-")
            {
                resolved_class.push_str(&format!(" rounded-t-[{}px]", ctx.clip_top_radius.round() as i32));
            }
            let (cls, hint) = ensure_tailwind_class(&resolved_class, false);
            if hint.is_hidden {
                return;
            }
            let target = prepare_col_slot(parent, ctx, hint);
            let node = el_text(text);
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(node, c);
                }
                ui.add_class(node, "wf::__text_wrap");
                ui.append_child(target, node);
            });
        }
        DisplayType::ShareResult {
            label,
            value,
            celebrate,
        } => {
            // Hidden while the response `value` is missing or null (matches `open/web/workflow-ui`)
            let share_val = match scope.get_nested(value) {
                None | Some(Value::Null) => return,
                Some(Value::String(s)) if s.is_empty() => return,
                Some(v) => v.clone(),
            };
            if *celebrate && should_celebrate_share_result(&share_val) {
                forma_core::trigger_confetti();
            }
            let text = if label.is_empty() {
                "Share result".to_string()
            } else {
                interpolate_scope(scope, label)
            };
            let share_clip = if let Some(obj) = share_val.as_object() {
                let title = obj.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let body = obj.get("text").and_then(|v| v.as_str()).unwrap_or("");
                let path = obj.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let url = if path.starts_with("http") {
                    path.to_string()
                } else if !path.is_empty() {
                    format!("https://tawks.app{path}")
                } else {
                    String::new()
                };
                [title, body, &url]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                value_to_display_string(&share_val)
            };
            let (cls, _) = ensure_tailwind_class(
                "inline-flex items-center gap-2 rounded-lg border border-white/10 bg-white/5 px-3 py-1.5 text-xs font-semibold text-zinc-200 hover:bg-white/10",
                false,
            );
            let btn = el_row();
            let ico = el_icon("share-2");
            let (icls, _) = ensure_tailwind_class("size-3.5 text-primary", false);
            let txt = el_text(text);
            let val_key = value.clone();
            let handler = on_action.clone();
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(btn, c);
                }
                if let Some(c) = icls {
                    ui.add_class(ico, c);
                }
                ui.set_on_press(btn, move || {
                    if !share_clip.is_empty() {
                        forma_core::write_clipboard(&share_clip);
                    }
                    with_ui(|ui| ui.set_text(txt, "Copied!".into()));
                    let mut m = HashMap::new();
                    m.insert("key".into(), Value::String(val_key.clone()));
                    handler("__share".into(), m);
                });
                ui.append_child(btn, ico);
                ui.append_child(btn, txt);
                ui.append_child(parent, btn);
            });
        }
        DisplayType::MadeArcade => {
            if !try_mount_custom_display(parent, CustomDisplayKind::MadeArcade, on_action) {
                let node = el_text("Minigames arcade loading...");
                with_ui(|ui| ui.append_child(parent, node));
            }
        }
        DisplayType::MadeCanvas => {
            if !try_mount_custom_display(parent, CustomDisplayKind::MadeCanvas, on_action) {
                let node = el_text("Minigame canvas loading...");
                with_ui(|ui| ui.append_child(parent, node));
            }
        }
        DisplayType::PartyCanvas => {
            if !try_mount_custom_display(parent, CustomDisplayKind::PartyCanvas, on_action) {
                let node = el_text("Party game canvas loading...");
                with_ui(|ui| ui.append_child(parent, node));
            }
        }
        DisplayType::RemotePlayCanvas => {
            if !try_mount_custom_display(parent, CustomDisplayKind::RemotePlayCanvas, on_action) {
                let node = el_text("Remote Play loading...");
                with_ui(|ui| ui.append_child(parent, node));
            }
        }
        DisplayType::LobbyPredictions => {
            if !try_mount_custom_display(parent, CustomDisplayKind::LobbyPredictions, on_action) {
                let node = el_text("Predictions loading...");
                with_ui(|ui| ui.append_child(parent, node));
            }
        }
        DisplayType::TracklinesCanvas => {
            if !try_mount_custom_display(parent, CustomDisplayKind::TracklinesCanvas, on_action) {
                let node = el_text("Rails canvas loading...");
                with_ui(|ui| ui.append_child(parent, node));
            }
        }
        DisplayType::BattlefieldCanvas => {
            if !try_mount_custom_display(parent, CustomDisplayKind::BattlefieldCanvas, on_action) {
                let node = el_text("Battlefield canvas loading...");
                with_ui(|ui| ui.append_child(parent, node));
            }
        }
        DisplayType::Activity { state, action } => {
            if !try_mount_custom_display(
                parent,
                CustomDisplayKind::Activity {
                    state: state.clone(),
                    action: action.clone(),
                },
                on_action,
            ) {
                let (cls, _) = ensure_tailwind_class(
                    "flex w-full items-center justify-between rounded-xl border border-white/10 bg-white/[0.03] px-4 py-3 text-sm text-zinc-300",
                    true,
                );
                let card = el_row();
                let txt = el_text(format!("Native Activity surface ({state} · action={action})"));
                with_ui(|ui| {
                    if let Some(c) = cls {
                        ui.add_class(card, c);
                    }
                    ui.append_child(card, txt);
                    ui.append_child(parent, card);
                });
            }
        }
        DisplayType::PlayerCard { key } => {
            let data = scope
                .get_nested(key)
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            if !try_mount_custom_display(
                parent,
                CustomDisplayKind::PlayerCard { data: data.clone() },
                on_action,
            ) {
                let dname = data
                    .get("display_name")
                    .or_else(|| data.get("username"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Player")
                    .to_string();
                let uname = data
                    .get("username")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let rank_lbl = data
                    .get("rank_label")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let bio = data.get("bio").and_then(|v| v.as_str()).unwrap_or("");
                let (card_cls, _) = ensure_tailwind_class(
                    "flex flex-col w-full gap-2 rounded-2xl border border-white/10 bg-zinc-950 p-4",
                    true,
                );
                let (title_cls, _) = ensure_tailwind_class("text-lg font-bold text-white", false);
                let (meta_cls, _) = ensure_tailwind_class("text-xs text-zinc-400", false);
                let (body_cls, _) = ensure_tailwind_class("text-sm text-zinc-300", false);
                let card = el_col();
                let header = el_row();
                let title_node = el_text(dname);
                let uname_node = (!uname.is_empty()).then(|| el_text(format!(" @{uname}")));
                let rank_node = (!rank_lbl.is_empty()).then(|| el_text(format!(" · {rank_lbl}")));
                let bio_node = (!bio.is_empty()).then(|| el_text(bio));
                with_ui(|ui| {
                    if let Some(c) = card_cls {
                        ui.add_class(card, c);
                    }
                    if let Some(c) = title_cls {
                        ui.add_class(title_node, c);
                    }
                    ui.append_child(header, title_node);
                    if let Some(u) = uname_node {
                        if let Some(c) = meta_cls {
                            ui.add_class(u, c);
                        }
                        ui.append_child(header, u);
                    }
                    if let Some(r) = rank_node {
                        if let Some(c) = meta_cls {
                            ui.add_class(r, c);
                        }
                        ui.append_child(header, r);
                    }
                    ui.append_child(card, header);
                    if let Some(b) = bio_node {
                        if let Some(c) = body_cls {
                            ui.add_class(b, c);
                        }
                        ui.append_child(card, b);
                    }
                    ui.append_child(parent, card);
                });
            }
        }
        DisplayType::CosmeticPreview { key } => {
            let data = scope
                .get_nested(key)
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}));
            if !try_mount_custom_display(
                parent,
                CustomDisplayKind::CosmeticPreview { data: data.clone() },
                on_action,
            ) {
                let title = data
                    .get("title")
                    .or_else(|| data.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Showcase")
                    .to_string();
                let subtitle = data
                    .get("subtitle")
                    .or_else(|| data.get("description"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let rarity = data
                    .get("rarity")
                    .or_else(|| data.get("tier"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let (card_cls, _) = ensure_tailwind_class(
                    "flex flex-col w-full gap-1.5 rounded-xl border border-white/10 bg-zinc-950 p-4",
                    true,
                );
                let (title_cls, _) = ensure_tailwind_class("text-base font-bold text-white", false);
                let (meta_cls, _) = ensure_tailwind_class("text-xs text-zinc-400", false);
                let card = el_col();
                let t = el_text(if rarity.is_empty() {
                    title
                } else {
                    format!("{title} ({rarity})")
                });
                let sub_node = (!subtitle.is_empty()).then(|| el_text(subtitle));
                with_ui(|ui| {
                    if let Some(c) = card_cls {
                        ui.add_class(card, c);
                    }
                    if let Some(c) = title_cls {
                        ui.add_class(t, c);
                    }
                    ui.append_child(card, t);
                    if let Some(s) = sub_node {
                        if let Some(c) = meta_cls {
                            ui.add_class(s, c);
                        }
                        ui.append_child(card, s);
                    }
                    ui.append_child(parent, card);
                });
            }
        }
        DisplayType::NhlStreams => {
            let (cls, _) = ensure_tailwind_class(
                "flex w-full items-center justify-between gap-3 rounded-xl border border-white/10 bg-white/[0.03] px-4 py-3",
                true,
            );
            let (tcls, _) = ensure_tailwind_class("text-sm font-semibold text-white", false);
            let (scls, _) = ensure_tailwind_class("text-xs text-zinc-400", false);
            let row = el_row();
            let col = el_col();
            let title = el_text("NHL Live Streams");
            let sub = el_text("Open Lobby TV or Watch Party to stream live NHL games with the room.");
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(row, c);
                }
                if let Some(c) = tcls {
                    ui.add_class(title, c);
                }
                if let Some(c) = scls {
                    ui.add_class(sub, c);
                }
                ui.append_child(col, title);
                ui.append_child(col, sub);
                ui.append_child(row, col);
                ui.append_child(parent, row);
            });
        }
        DisplayType::Tile { workflow } => {
            let key = format!("__attached::{workflow}");
            if let Some(attached_val) = scope.get_nested(&key) {
                if let Ok(child_res) = serde_json::from_value::<WorkflowResource>(attached_val.clone()) {
                    let tile_box = el_col();
                    let (cls, _) = ensure_tailwind_class("flex w-full flex-col gap-2", true);
                    with_ui(|ui| {
                        if let Some(c) = cls {
                            ui.add_class(tile_box, c);
                        }
                        ui.append_child(parent, tile_box);
                    });
                    let child_scope = EvalScope::Root(&child_res.inputs);
                    let child_ctx = MountCtx {
                        parent_is_col: true,
                        ..MountCtx::default()
                    };
                    for vis in &child_res.visuals {
                        match &vis.display {
                            VisualDisplay::Page { content, .. }
                            | VisualDisplay::Block { content, .. }
                            | VisualDisplay::Tile { content, .. }
                            | VisualDisplay::Sticky { content, .. }
                            | VisualDisplay::Notification { content, .. }
                            | VisualDisplay::Modal { content, .. } => {
                                for d in content {
                                    mount_display(tile_box, d, &child_scope, on_action, child_ctx);
                                }
                            }
                            VisualDisplay::Display(d) => {
                                mount_display(tile_box, d, &child_scope, on_action, child_ctx);
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        DisplayType::Popover {
            trigger,
            content,
            opened_server_action_id,
            width,
            ..
        } => {
            let open_sig = forma_core::create_signal(false);
            let wrap = el_col();
            let trig_box = el_row();
            let pop_slot = el_col();
            let fill_pop = matches!(width, UiSize::Fill)
                || trigger.iter().any(|t| matches!(t.r#type, DisplayType::Input { .. }));
            let (wcls, _) = ensure_tailwind_class(
                if fill_pop {
                    "flex flex-1 w-full min-w-0 flex-col gap-2"
                } else {
                    "flex flex-col gap-2"
                },
                fill_pop,
            );
            let (tcls, _) = ensure_tailwind_class(
                if fill_pop {
                    "flex w-full min-w-0 items-center"
                } else {
                    "flex items-center"
                },
                fill_pop,
            );
            let (pcls, _) = ensure_tailwind_class(
                "flex w-full flex-col gap-2 rounded-xl border border-white/12 bg-zinc-900 p-3",
                true,
            );
            with_ui(|ui| {
                if let Some(c) = wcls {
                    ui.add_class(wrap, c);
                }
                if let Some(c) = tcls {
                    ui.add_class(trig_box, c);
                }
                let open_act = opened_server_action_id.clone();
                let handler = on_action.clone();
                ui.set_on_press(trig_box, move || {
                    let next = !open_sig.get_untracked();
                    open_sig.set(next);
                    if next {
                        if let Some(aid) = &open_act {
                            if !aid.is_empty() {
                                handler(aid.clone(), HashMap::new());
                            }
                        }
                    }
                });
                ui.append_child(wrap, trig_box);
                ui.append_child(wrap, pop_slot);
                ui.append_child(parent, wrap);
            });
            for td in trigger {
                mount_display(trig_box, td, scope, on_action, ctx);
            }
            let content_owned = content.clone();
            let mut snap_inputs = HashMap::new();
            scope.collect_all(&mut snap_inputs);
            let handler_eff = on_action.clone();
            forma_core::create_effect(move || {
                let is_open = open_sig.get();
                let mut pop_box_opt = None;
                with_ui(|ui| {
                    ui.clear_children(pop_slot);
                    if is_open {
                        let pb = ui.mk_col();
                        if let Some(c) = pcls {
                            ui.add_class(pb, c);
                        }
                        ui.append_child(pop_slot, pb);
                        pop_box_opt = Some(pb);
                    }
                });
                if let Some(pop_box) = pop_box_opt {
                    let pop_scope = EvalScope::Root(&snap_inputs);
                    let pop_ctx = MountCtx {
                        parent_is_col: true,
                        ..MountCtx::default()
                    };
                    for vis in &content_owned {
                        match &vis.display {
                            VisualDisplay::Page { content, .. }
                            | VisualDisplay::Block { content, .. }
                            | VisualDisplay::Tile { content, .. }
                            | VisualDisplay::Sticky { content, .. }
                            | VisualDisplay::Notification { content, .. }
                            | VisualDisplay::Modal { content, .. } => {
                                for d in content {
                                    mount_display(pop_box, d, &pop_scope, &handler_eff, pop_ctx);
                                }
                            }
                            VisualDisplay::Display(d) => {
                                mount_display(pop_box, d, &pop_scope, &handler_eff, pop_ctx);
                            }
                            _ => {}
                        }
                    }
                }
            });
        }
        DisplayType::Tooltip { view_display, .. } => {
            for child in view_display {
                mount_display(parent, child, scope, on_action, ctx);
            }
        }
        DisplayType::TooltipButton {
            content,
            input_map,
            action_id,
            variant,
            ..
        } => {
            let fallback = match variant.as_str() {
                "default" | "primary" => "flex items-center justify-center gap-1.5 rounded-md bg-primary px-3 py-1.5 text-sm font-medium text-primary-foreground",
                "secondary" => "flex items-center justify-center gap-1.5 rounded-md bg-white/10 px-3 py-1.5 text-sm text-zinc-200 hover:bg-white/15",
                "outline" => "flex items-center justify-center gap-1.5 rounded-md border border-white/15 px-3 py-1.5 text-sm text-zinc-200 hover:bg-white/10",
                _ => "flex items-center justify-center gap-1.5 rounded-md px-2.5 py-1.5 text-sm text-zinc-300 hover:bg-white/10",
            };
            let full = if resolved_class.is_empty() {
                fallback.to_string()
            } else {
                format!("flex items-center justify-center {resolved_class}")
            };
            let (cls, _) = ensure_tailwind_class(&full, false);
            let btn = el_row();
            let act_id = interpolate_scope(scope, action_id);
            let mut payload = HashMap::new();
            if let Some(map) = input_map {
                for (k, v) in map {
                    payload.insert(k.clone(), Value::String(interpolate_scope(scope, v)));
                }
            }
            let handler = on_action.clone();
            with_ui(|ui| {
                if let Some(c) = cls {
                    ui.add_class(btn, c);
                }
                if !act_id.is_empty() {
                    ui.set_on_press(btn, move || {
                        handler(act_id.clone(), payload.clone());
                    });
                }
                ui.append_child(parent, btn);
            });
            for child in content {
                mount_display(btn, child, scope, on_action, ctx);
            }
        }
        DisplayType::Calendar {
            items_key,
            legend_key,
            ..
        } => {
            fn cal_highlight_bg(v: Option<&Value>, has_img: bool) -> String {
                if let Some(s) = v.and_then(|x| x.as_str()) {
                    let t = s.trim();
                    if t.starts_with('#') && (t.len() == 4 || t.len() == 7 || t.len() == 9) {
                        return format!("bg-[{t}]/28");
                    }
                }
                if v.and_then(|x| x.as_bool()).unwrap_or(false) {
                    "bg-primary/15".to_string()
                } else if has_img {
                    "bg-foreground/[0.06]".to_string()
                } else {
                    "bg-foreground/[0.02]".to_string()
                }
            }
            fn cal_tone_cls(tone: Option<&str>) -> &'static str {
                match tone.unwrap_or("").to_ascii_lowercase().as_str() {
                    "accent" | "primary" => "text-primary",
                    "positive" | "green" | "success" => "text-emerald-400",
                    "negative" | "red" | "danger" => "text-red-400",
                    "warning" | "amber" => "text-amber-400",
                    "foreground" | "white" => "text-foreground",
                    _ => "text-muted-foreground",
                }
            }

            let days: Vec<Value> = match scope.get_nested(items_key) {
                Some(Value::Array(arr)) => arr.clone(),
                _ => Vec::new(),
            };
            let legend: Vec<Value> = if !legend_key.is_empty() {
                match scope.get_nested(legend_key) {
                    Some(Value::Array(arr)) => arr.clone(),
                    _ => Vec::new(),
                }
            } else {
                Vec::new()
            };

            let (wrap_cls, _) = ensure_tailwind_class("flex w-full min-w-0 flex-col gap-1.5", true);
            let (hdr_row_cls, _) = ensure_tailwind_class("flex w-full gap-1.5 pb-1", true);
            let (wd_cls, _) = ensure_tailwind_class(
                "flex-1 text-center text-[10px] font-semibold tracking-wider text-muted-foreground uppercase",
                false,
            );
            let (week_row_cls, _) = ensure_tailwind_class("flex w-full gap-1.5 items-stretch", true);
            let (spacer_cls, _) = ensure_tailwind_class("flex-1 min-w-0", true);
            let (cell_head_cls, _) = ensure_tailwind_class("flex w-full items-center justify-between gap-1", true);
            let (day_num_cls, _) = ensure_tailwind_class(
                "flex size-6 items-center justify-center rounded-full text-xs text-muted-foreground",
                false,
            );
            let (day_today_cls, _) = ensure_tailwind_class(
                "flex size-6 items-center justify-center rounded-full bg-primary text-xs font-bold text-primary-foreground",
                false,
            );
            let (day_num_txt_cls, _) = ensure_tailwind_class("text-xs text-muted-foreground", false);
            let (day_today_txt_cls, _) = ensure_tailwind_class("text-xs font-bold text-primary-foreground", false);
            let (lbl_cls, _) = ensure_tailwind_class(
                "text-[10px] font-semibold tracking-wide text-muted-foreground uppercase",
                false,
            );
            let (img_wrap_cls, _) = ensure_tailwind_class("flex w-full flex-1 items-center justify-center", true);
            let (img_cls, _) = ensure_tailwind_class("size-9 object-contain", false);
            let (leg_row_cls, _) = ensure_tailwind_class("flex w-full flex-wrap items-center gap-4 pt-3", true);
            let (leg_item_cls, _) = ensure_tailwind_class("flex items-center gap-1.5", false);
            let (leg_name_cls, _) = ensure_tailwind_class("text-xs text-muted-foreground", false);
            let (leg_dot_cls, _) = ensure_tailwind_class("size-2.5 rounded-full bg-primary", false);

            let wrap = el_col();
            let hdr_row = el_row();
            with_ui(|ui| {
                if let Some(c) = wrap_cls {
                    ui.add_class(wrap, c);
                }
                if let Some(c) = hdr_row_cls {
                    ui.add_class(hdr_row, c);
                }
                for wd in ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"] {
                    let t = ui.mk_text(wd);
                    if let Some(c) = wd_cls {
                        ui.add_class(t, c);
                    }
                    ui.append_child(hdr_row, t);
                }
                ui.append_child(wrap, hdr_row);
            });

            // Render 7-column week rows matching `calendar.svelte`
            for week in days.chunks(7) {
                let row = el_row();
                with_ui(|ui| {
                    if let Some(c) = week_row_cls {
                        ui.add_class(row, c);
                    }
                });
                for it in week {
                    let day_str = it
                        .get("day")
                        .or_else(|| it.get("date"))
                        .map(value_to_display_string)
                        .unwrap_or_default();
                    let outside = it.get("outside").and_then(|v| v.as_bool()).unwrap_or(false);
                    let today = it.get("today").and_then(|v| v.as_bool()).unwrap_or(false);
                    let href = it
                        .get("href")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let img_url = it
                        .get("image")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let label = it
                        .get("label")
                        .or_else(|| it.get("title"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_uppercase();
                    let detail = it
                        .get("detail")
                        .or_else(|| it.get("subtitle"))
                        .or_else(|| it.get("result"))
                        .or_else(|| it.get("time"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let tone = it.get("tone").and_then(|v| v.as_str());
                    let bg_tok = cal_highlight_bg(it.get("highlight"), !img_url.is_empty());
                    let edge_tok = if today { "border-primary/70" } else { "border-foreground/5" };
                    let op_tok = if outside { " opacity-35" } else { "" };
                    let hover_tok = if !href.is_empty() { " hover:border-foreground/20" } else { "" };
                    let cell_tw = format!(
                        "flex flex-1 min-h-24 min-w-0 flex-col items-stretch justify-between gap-1 rounded-lg border p-1.5 {edge_tok} {bg_tok}{op_tok}{hover_tok}"
                    );
                    let (cell_cls, _) = ensure_tailwind_class(&cell_tw, true);
                    let detail_tw = format!(
                        "w-full text-center text-xs font-semibold leading-tight {}",
                        cal_tone_cls(tone)
                    );
                    let (detail_cls, _) = ensure_tailwind_class(&detail_tw, false);

                    let cell = el_col();
                    let chead = el_row();
                    let num_pill = el_row();
                    let num_txt = el_text(day_str);
                    let img_node = if !img_url.is_empty() {
                        Some((el_row(), el_image(img_url)))
                    } else {
                        None
                    };
                    let act = on_action.clone();
                    with_ui(|ui| {
                        if let Some(c) = cell_cls {
                            ui.add_class(cell, c);
                        }
                        if let Some(c) = cell_head_cls {
                            ui.add_class(chead, c);
                        }
                        if let Some(c) = if today { day_today_cls } else { day_num_cls } {
                            ui.add_class(num_pill, c);
                        }
                        if let Some(c) = if today { day_today_txt_cls } else { day_num_txt_cls } {
                            ui.add_class(num_txt, c);
                        }
                        ui.append_child(num_pill, num_txt);
                        ui.append_child(chead, num_pill);
                        if !label.is_empty() {
                            let ltxt = ui.mk_text(label);
                            if let Some(c) = lbl_cls {
                                ui.add_class(ltxt, c);
                            }
                            ui.append_child(chead, ltxt);
                        }
                        ui.append_child(cell, chead);

                        if let Some((iwrap, img)) = img_node {
                            if let Some(c) = img_wrap_cls {
                                ui.add_class(iwrap, c);
                            }
                            if let Some(c) = img_cls {
                                ui.add_class(img, c);
                            }
                            ui.append_child(iwrap, img);
                            ui.append_child(cell, iwrap);
                        }
                        if !detail.is_empty() {
                            let dtxt = ui.mk_text(detail);
                            if let Some(c) = detail_cls {
                                ui.add_class(dtxt, c);
                            }
                            ui.append_child(cell, dtxt);
                        }
                        if !href.is_empty() {
                            ui.set_on_press(cell, move || {
                                act(
                                    "__link".into(),
                                    std::collections::HashMap::from([(
                                        "href".into(),
                                        Value::String(href.clone()),
                                    )]),
                                );
                            });
                        }
                        ui.append_child(row, cell);
                    });
                }
                for _ in week.len()..7 {
                    let sp = el_col();
                    with_ui(|ui| {
                        if let Some(c) = spacer_cls {
                            ui.add_class(sp, c);
                        }
                        ui.append_child(row, sp);
                    });
                }
                with_ui(|ui| ui.append_child(wrap, row));
            }

            // Render legend chips below the calendar grid (`calendar.svelte:91-113`)
            if !legend.is_empty() {
                let lrow = el_row();
                with_ui(|ui| {
                    if let Some(c) = leg_row_cls {
                        ui.add_class(lrow, c);
                    }
                });
                for key in &legend {
                    let name = key
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let detail = key
                        .get("detail")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let label = key
                        .get("label")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_uppercase();
                    let today = key.get("today").and_then(|v| v.as_bool()).unwrap_or(false);
                    let tone = key.get("tone").and_then(|v| v.as_str());
                    let bg_tok = cal_highlight_bg(key.get("highlight"), false);
                    let edge_tok = if today { "border-primary/70" } else { "border-foreground/5" };
                    let swatch_tw = format!(
                        "flex h-5 min-w-6 items-center justify-center rounded border px-1 {edge_tok} {bg_tok}"
                    );
                    let (swatch_cls, _) = ensure_tailwind_class(&swatch_tw, false);
                    let det_tw = format!(
                        "min-w-6 text-center text-xs font-semibold {}",
                        cal_tone_cls(tone)
                    );
                    let (det_cls, _) = ensure_tailwind_class(&det_tw, false);

                    let item = el_row();
                    with_ui(|ui| {
                        if let Some(c) = leg_item_cls {
                            ui.add_class(item, c);
                        }
                        if !detail.is_empty() {
                            let d = ui.mk_text(detail);
                            if let Some(c) = det_cls {
                                ui.add_class(d, c);
                            }
                            ui.append_child(item, d);
                        } else {
                            let sw = ui.mk_row();
                            if let Some(c) = swatch_cls {
                                ui.add_class(sw, c);
                            }
                            if today {
                                let dot = ui.mk_col();
                                if let Some(c) = leg_dot_cls {
                                    ui.add_class(dot, c);
                                }
                                ui.append_child(sw, dot);
                            } else if !label.is_empty() {
                                let lt = ui.mk_text(label);
                                if let Some(c) = lbl_cls {
                                    ui.add_class(lt, c);
                                }
                                ui.append_child(sw, lt);
                            }
                            ui.append_child(item, sw);
                        }
                        if !name.is_empty() {
                            let nt = ui.mk_text(name);
                            if let Some(c) = leg_name_cls {
                                ui.add_class(nt, c);
                            }
                            ui.append_child(item, nt);
                        }
                        ui.append_child(lrow, item);
                    });
                }
                with_ui(|ui| ui.append_child(wrap, lrow));
            }

            with_ui(|ui| ui.append_child(parent, wrap));
        }
        DisplayType::Searchable {
            target_key,
            r#as,
            placeholder,
            list_content,
            ..
        } => {
            let q_sig = forma_core::create_signal(String::new());
            let wrap = el_col();
            let input_node = el_input();
            let list_node = el_col();
            let (wcls, _) = ensure_tailwind_class("flex w-full flex-col gap-2", true);
            let (icls, _) = ensure_tailwind_class(
                "w-full rounded-lg border border-white/12 bg-white/[0.04] px-3 py-2 text-sm text-white",
                true,
            );
            with_ui(|ui| {
                if let Some(c) = wcls {
                    ui.add_class(wrap, c);
                    ui.add_class(list_node, c);
                }
                if let Some(c) = icls {
                    ui.add_class(input_node, c);
                }
                ui.set_placeholder(
                    input_node,
                    placeholder.clone().unwrap_or_else(|| "Search...".into()),
                );
                ui.bind_input(input_node, q_sig);
                ui.append_child(wrap, input_node);
                ui.append_child(wrap, list_node);
                ui.append_child(parent, wrap);
            });
            let items: Vec<Value> = scope
                .get_nested(target_key)
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let as_name = r#as.clone();
            let tpl = list_content.clone();
            let mut base_inputs = HashMap::new();
            scope.collect_all(&mut base_inputs);
            let handler_eff = on_action.clone();
            forma_core::create_effect(move || {
                let needle = q_sig.get().trim().to_ascii_lowercase();
                with_ui(|ui| ui.clear_children(list_node));
                let root_scope = EvalScope::Root(&base_inputs);
                let cctx = MountCtx {
                    parent_is_col: true,
                    ..MountCtx::default()
                };
                for (idx, it) in items.iter().enumerate() {
                    if !needle.is_empty() && !it.to_string().to_ascii_lowercase().contains(&needle) {
                        continue;
                    }
                    let item_scope = EvalScope::Bind {
                        key: as_name.as_str(),
                        val: it,
                        index: Some(idx),
                        parent: &root_scope,
                    };
                    for child in &tpl {
                        mount_display(list_node, child, &item_scope, &handler_eff, cctx);
                    }
                }
            });
        }
        DisplayType::SelectCards { card_id_keys }
        | DisplayType::RevealCards {
            reveal_card_keys: card_id_keys,
        } => {
            let row = el_row();
            let (rcls, _) = ensure_tailwind_class("flex w-full flex-wrap gap-2", true);
            let (ccls, _) = ensure_tailwind_class(
                "rounded-xl border border-white/12 bg-white/[0.04] px-3 py-2 text-sm text-white",
                false,
            );
            with_ui(|ui| {
                if let Some(c) = rcls {
                    ui.add_class(row, c);
                }
                for key in card_id_keys {
                    let lbl = scope
                        .get_nested(key)
                        .map(value_to_display_string)
                        .unwrap_or_else(|| key.clone());
                    let pill = ui.mk_text(lbl);
                    if let Some(c) = ccls {
                        ui.add_class(pill, c);
                    }
                    ui.append_child(row, pill);
                }
                ui.append_child(parent, row);
            });
        }
        DisplayType::GameInvite | DisplayType::MultimediaLobby | DisplayType::CommandPalette { .. } => {}
        DisplayType::ServerActionLoader | DisplayType::Loader => {
            mount_fun_loader(parent, None, "");
        }
        DisplayType::CustomUnsupported => {}
    }
}

fn looks_like_internal_id(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("wf-")
        || lower.starts_with("wf_")
        || lower.contains("wf-")
        || lower.contains("wf_")
    {
        return true;
    }
    // Strip optional "Loading " / "..." wrapper and check if inner token is a raw UUID or snake_case slug
    let inner = t
        .strip_prefix("Loading ")
        .or_else(|| t.strip_prefix("loading "))
        .unwrap_or(t)
        .trim_end_matches('.')
        .trim();
    if inner.len() >= 28 && inner.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return true;
    }
    if inner.contains('_') && !inner.contains(' ') {
        return true;
    }
    false
}

/// Fun, lively GPU-animated loading stage used by workflows & activities:
/// pulsing neon beacon halo + bouncing emblem + 3 staggered wave dots + clean human label (never raw IDs!).
fn mount_fun_loader(parent: NodeId, icon: Option<&str>, raw_label: &str) {
    let (wrap_cls, _) = ensure_tailwind_class(
        "flex w-full flex-col items-center justify-center gap-4 py-20",
        true,
    );
    let (stage_cls, _) = ensure_tailwind_class("size-16 items-center justify-center", false);
    let (halo_cls, _) = ensure_tailwind_class(
        "size-14 rounded-2xl bg-primary/15 border border-primary/30 animate-ping",
        false,
    );
    let (badge_cls, _) = ensure_tailwind_class(
        "size-14 rounded-2xl bg-zinc-900 border border-primary/40 flex items-center justify-center animate-wiggle",
        false,
    );
    let (ico_cls, _) = ensure_tailwind_class("size-7 text-primary animate-bounce", false);
    let (dots_cls, _) = ensure_tailwind_class("flex items-center justify-center gap-2", false);
    let (dot0_cls, _) = ensure_tailwind_class("size-2 rounded-full bg-primary animate-bounce", false);
    let (dot1_cls, _) = ensure_tailwind_class("size-2 rounded-full bg-primary/80 animate-bounce-1", false);
    let (dot2_cls, _) = ensure_tailwind_class("size-2 rounded-full bg-primary/60 animate-bounce-2", false);
    let (txt_cls, _) = ensure_tailwind_class("text-xs font-medium text-zinc-400 animate-pulse", false);

    let wrap = el_col();
    let stage = forma_core::el_stack();
    let halo = el_col();
    let badge = el_col();
    let ico = el_icon(icon.filter(|s| !s.is_empty()).unwrap_or("ghost"));
    let dots = el_row();
    let d0 = el_col();
    let d1 = el_col();
    let d2 = el_col();

    let clean_label = if raw_label.trim().is_empty() || looks_like_internal_id(raw_label) {
        String::new()
    } else {
        raw_label.trim().to_string()
    };

    let txt_node = if clean_label.is_empty() {
        None
    } else {
        Some(el_text(clean_label))
    };

    with_ui(|ui| {
        if let Some(c) = wrap_cls { ui.add_class(wrap, c); }
        if let Some(c) = stage_cls { ui.add_class(stage, c); }
        if let Some(c) = halo_cls { ui.add_class(halo, c); }
        if let Some(c) = badge_cls { ui.add_class(badge, c); }
        if let Some(c) = ico_cls { ui.add_class(ico, c); }
        if let Some(c) = dots_cls { ui.add_class(dots, c); }
        if let Some(c) = dot0_cls { ui.add_class(d0, c); }
        if let Some(c) = dot1_cls { ui.add_class(d1, c); }
        if let Some(c) = dot2_cls { ui.add_class(d2, c); }

        ui.append_child(badge, ico);
        ui.append_child(stage, halo);
        ui.append_child(stage, badge);
        ui.append_child(dots, d0);
        ui.append_child(dots, d1);
        ui.append_child(dots, d2);
        ui.append_child(wrap, stage);
        ui.append_child(wrap, dots);
        if let Some(txt) = txt_node {
            if let Some(c) = txt_cls { ui.add_class(txt, c); }
            ui.append_child(wrap, txt);
        }
        ui.append_child(parent, wrap);
    });
}

fn bind_act(
    ui: &mut forma_core::UiTree,
    node: NodeId,
    act: &Act,
    scope: &EvalScope<'_>,
    on_action: &WorkflowActionHandler,
) {
    if let Some(dis) = &act.disabled {
        if evaluate_condition_scope(dis, scope) {
            return;
        }
    }
    let action_id = interpolate_scope(scope, &act.action);
    if action_id.is_empty() {
        return;
    }
    let payload: HashMap<String, Value> = act
        .inputs
        .as_ref()
        .map(|m| {
            m.iter()
                .map(|(k, v)| (k.clone(), interpolate_value_scope(scope, v)))
                .collect()
        })
        .unwrap_or_default();
    let handler = on_action.clone();
    ui.set_on_press(node, move || {
        handler(action_id.clone(), payload.clone());
    });
}

fn mount_table_cards(
    parent: NodeId,
    cards: &TableCards,
    items_key: &str,
    as_name: &str,
    section_key: Option<&str>,
    section: &[WorkflowDisplay],
    scope: &EvalScope<'_>,
    on_action: &WorkflowActionHandler,
) {
    let Some(Value::Array(items)) = scope.get_nested(items_key) else {
        return;
    };
    if cards.look == CardsLook::Cards {
        // Exact `table-cards.svelte` + `look.ts:47-80` responsive card grid:
        // 2 cols on mobile, 3 cols on 1280px desktop (`@md`), 4 cols on wide (`@2xl`).
        let (vw, _) = forma_core::viewport_size();
        let cols: usize = if forma_core::is_mobile_viewport() {
            2
        } else if vw >= 1480.0 {
            4
        } else {
            3
        };
        let (outer_cls, _) = ensure_tailwind_class("flex w-full flex-col gap-3", true);
        let (row_cls, _) = ensure_tailwind_class("flex w-full flex-row items-stretch gap-3", true);
        let (card_cls, _) = ensure_tailwind_class(
            "flex flex-1 min-w-0 flex-col items-center gap-3 rounded-xl border border-foreground/10 bg-foreground/[0.03] px-3 pt-5 pb-4 text-center",
            true,
        );
        let (spacer_cls, _) = ensure_tailwind_class("flex flex-1 min-w-0 flex-col", true);
        let container = el_col();
        with_ui(|ui| {
            if let Some(c) = outer_cls {
                ui.add_class(container, c);
            }
            ui.append_child(parent, container);
        });

        let mut cur_row: Option<NodeId> = None;
        let mut cur_count: usize = 0;
        let flush_row = |cur_row: &mut Option<NodeId>, cur_count: &mut usize| {
            if let Some(r) = cur_row.take() {
                while *cur_count < cols {
                    let sp = el_col();
                    with_ui(|ui| {
                        if let Some(c) = spacer_cls {
                            ui.add_class(sp, c);
                        }
                        ui.append_child(r, sp);
                    });
                    *cur_count += 1;
                }
            }
            *cur_count = 0;
        };

        for (idx, item) in items.iter().enumerate() {
            let cscope = EvalScope::Bind {
                key: as_name,
                val: item,
                index: Some(idx),
                parent: scope,
            };
            if let Some(sk) = section_key {
                let sv = interpolate_scope(&cscope, sk);
                if !sv.is_empty() && !section.is_empty() {
                    flush_row(&mut cur_row, &mut cur_count);
                    let sec_wrap = el_col();
                    let (sw_cls, _) = ensure_tailwind_class("w-full pt-2", true);
                    with_ui(|ui| {
                        if let Some(c) = sw_cls {
                            ui.add_class(sec_wrap, c);
                        }
                        ui.append_child(container, sec_wrap);
                    });
                    for sch in section {
                        mount_display(sec_wrap, sch, &cscope, on_action, MountCtx::default());
                    }
                    continue;
                }
            }
            if cur_row.is_none() || cur_count >= cols {
                let r = el_row();
                with_ui(|ui| {
                    if let Some(c) = row_cls {
                        ui.add_class(r, c);
                    }
                    ui.append_child(container, r);
                });
                cur_row = Some(r);
                cur_count = 0;
            }
            let r_parent = cur_row.unwrap();
            cur_count += 1;

            let cnode = el_col();
            with_ui(|ui| {
                if let Some(c) = card_cls {
                    ui.add_class(cnode, c);
                }
                if let Some(lnk) = &cards.link {
                    let h = interpolate_scope(&cscope, lnk);
                    if !h.is_empty() {
                        let handler = on_action.clone();
                        ui.set_on_press(cnode, move || {
                            let mut m = HashMap::new();
                            m.insert("href".into(), Value::String(h.clone()));
                            handler("__link".into(), m);
                        });
                    }
                }
                ui.append_child(r_parent, cnode);
            });

            let title = interpolate_scope(&cscope, &cards.title);
            if let Some(ph) = &cards.photo {
                let src = interpolate_scope(&cscope, ph);
                let url = if src.starts_with("http") {
                    src
                } else {
                    format!("avatar://{title}")
                };
                let (pcls, _) = ensure_tailwind_class(
                    "size-20 shrink-0 rounded-full object-cover overflow-hidden bg-foreground/[0.06]",
                    false,
                );
                let img = el_image(url);
                with_ui(|ui| {
                    if let Some(c) = pcls {
                        ui.add_class(img, c);
                    }
                    ui.append_child(cnode, img);
                });
            }

            let (wcls, _) = ensure_tailwind_class("flex w-full min-w-0 flex-col items-center gap-0.5", true);
            let words = el_col();
            let (tcls, _) = ensure_tailwind_class("text-sm font-semibold text-foreground text-center", false);
            let tn = el_text(title);
            with_ui(|ui| {
                if let Some(c) = wcls {
                    ui.add_class(words, c);
                }
                if let Some(c) = tcls {
                    ui.add_class(tn, c);
                }
                ui.append_child(words, tn);
                ui.append_child(cnode, words);
            });

            let logo_url = cards
                .image
                .as_ref()
                .map(|l| interpolate_scope(&cscope, l))
                .filter(|u| u.starts_with("http"));
            let sub_text = cards
                .subtitle
                .as_ref()
                .map(|sub| interpolate_scope(&cscope, sub))
                .filter(|s| !s.is_empty());
            if logo_url.is_some() || sub_text.is_some() {
                let (sr_cls, _) = ensure_tailwind_class("flex items-center justify-center gap-1.5", false);
                let srow = el_row();
                let logo_pair = logo_url.map(|u| {
                    let (lcls, _) = ensure_tailwind_class("size-4 shrink-0 object-contain", false);
                    (lcls, el_image(u))
                });
                let sub_pair = sub_text.map(|s| {
                    let (scls, _) = ensure_tailwind_class("text-xs text-muted-foreground", false);
                    (scls, el_text(s))
                });
                with_ui(|ui| {
                    if let Some(c) = sr_cls {
                        ui.add_class(srow, c);
                    }
                    if let Some((lcls, limg)) = logo_pair {
                        if let Some(c) = lcls {
                            ui.add_class(limg, c);
                        }
                        ui.append_child(srow, limg);
                    }
                    if let Some((scls, sn)) = sub_pair {
                        if let Some(c) = scls {
                            ui.add_class(sn, c);
                        }
                        ui.append_child(srow, sn);
                    }
                    ui.append_child(words, srow);
                });
            }

            if !cards.stats.is_empty() {
                let (sc_cls, _) = ensure_tailwind_class("flex items-start justify-center gap-4", false);
                let srow = el_row();
                with_ui(|ui| {
                    if let Some(c) = sc_cls {
                        ui.add_class(srow, c);
                    }
                    ui.append_child(cnode, srow);
                });
                for st in &cards.stats {
                    let col = el_col();
                    let (ccls, _) = ensure_tailwind_class("flex flex-col items-center", false);
                    let (vcls, _) = ensure_tailwind_class("text-xl font-bold text-foreground", false);
                    let (lcls, _) = ensure_tailwind_class(
                        "text-[10px] font-semibold tracking-wider text-muted-foreground uppercase",
                        false,
                    );
                    let vn = el_text(interpolate_scope(&cscope, &st.value));
                    let ln = el_text(interpolate_scope(&cscope, &st.label).to_uppercase());
                    with_ui(|ui| {
                        if let Some(c) = ccls {
                            ui.add_class(col, c);
                        }
                        if let Some(c) = vcls {
                            ui.add_class(vn, c);
                        }
                        if let Some(c) = lcls {
                            ui.add_class(ln, c);
                        }
                        ui.append_child(col, vn);
                        ui.append_child(col, ln);
                        ui.append_child(srow, col);
                    });
                }
            }
        }
        flush_row(&mut cur_row, &mut cur_count);
        return;
    }
    let (list_cls, _) = ensure_tailwind_class("flex w-full flex-col gap-2", true);
    let container = el_col();
    with_ui(|ui| {
        if let Some(c) = list_cls {
            ui.add_class(container, c);
        }
        ui.append_child(parent, container);
    });
    let (row_cls, _) = ensure_tailwind_class(
        "flex w-full min-w-0 items-center gap-3 rounded-xl border border-foreground/10 bg-foreground/[0.03] px-3 py-2.5",
        true,
    );
    for (idx, item) in items.iter().enumerate() {
        let cscope = EvalScope::Bind {
            key: as_name,
            val: item,
            index: Some(idx),
            parent: scope,
        };
        if let Some(sk) = section_key {
            let sv = interpolate_scope(&cscope, sk);
            if !sv.is_empty() && !section.is_empty() {
                for sch in section {
                    mount_display(container, sch, &cscope, on_action, MountCtx::default());
                }
                continue;
            }
        }
        let rnode = el_row();
        with_ui(|ui| {
            if let Some(c) = row_cls {
                ui.add_class(rnode, c);
            }
            if let Some(lnk) = &cards.link {
                let h = interpolate_scope(&cscope, lnk);
                if !h.is_empty() {
                    let handler = on_action.clone();
                    ui.set_on_press(rnode, move || {
                        let mut m = HashMap::new();
                        m.insert("href".into(), Value::String(h.clone()));
                        handler("__link".into(), m);
                    });
                }
            }
            ui.append_child(container, rnode);
        });
        if let Some(rk) = &cards.rank {
            let s = interpolate_scope(&cscope, rk);
            if !s.is_empty() {
                let (kcls, _) = ensure_tailwind_class(
                    "w-6 shrink-0 text-center text-xs font-semibold text-muted-foreground",
                    false,
                );
                let kn = el_text(s);
                with_ui(|ui| {
                    if let Some(c) = kcls {
                        ui.add_class(kn, c);
                    }
                    ui.append_child(rnode, kn);
                });
            }
        }
        let title = interpolate_scope(&cscope, &cards.title);
        if let Some(ph) = &cards.photo {
            let src = interpolate_scope(&cscope, ph);
            let url = if src.starts_with("http") {
                src
            } else {
                format!("avatar://{title}")
            };
            let (pcls, _) = ensure_tailwind_class(
                "size-10 shrink-0 rounded-lg object-cover overflow-hidden bg-foreground/[0.06]",
                false,
            );
            let img = el_image(url);
            with_ui(|ui| {
                if let Some(c) = pcls {
                    ui.add_class(img, c);
                }
                ui.append_child(rnode, img);
            });
        }
        let (wcls, _) = ensure_tailwind_class("flex min-w-0 flex-1 flex-col gap-0.5", true);
        let words = el_col();
        let (tcls, _) = ensure_tailwind_class("text-sm font-semibold text-foreground", false);
        let tn = el_text(title);
        let sub_pair = cards.subtitle.as_ref().and_then(|sub| {
            let s = interpolate_scope(&cscope, sub);
            if s.is_empty() {
                None
            } else {
                let (scls, _) = ensure_tailwind_class("text-xs text-muted-foreground", false);
                Some((scls, el_text(s)))
            }
        });
        with_ui(|ui| {
            if let Some(c) = wcls {
                ui.add_class(words, c);
            }
            if let Some(c) = tcls {
                ui.add_class(tn, c);
            }
            ui.append_child(words, tn);
            if let Some((scls, sn)) = sub_pair {
                if let Some(c) = scls {
                    ui.add_class(sn, c);
                }
                ui.append_child(words, sn);
            }
            ui.append_child(rnode, words);
        });
        if !cards.stats.is_empty() {
            let (sc_cls, _) = ensure_tailwind_class("flex shrink-0 items-center gap-4", false);
            let srow = el_row();
            with_ui(|ui| {
                if let Some(c) = sc_cls {
                    ui.add_class(srow, c);
                }
                ui.append_child(rnode, srow);
            });
            for st in &cards.stats {
                let col = el_col();
                let (ccls, _) = ensure_tailwind_class("flex flex-col items-end", false);
                let (vcls, _) = ensure_tailwind_class("text-sm font-bold text-foreground", false);
                let (lcls, _) = ensure_tailwind_class(
                    "text-[10px] font-semibold tracking-wider text-muted-foreground uppercase",
                    false,
                );
                let vn = el_text(interpolate_scope(&cscope, &st.value));
                let ln = el_text(interpolate_scope(&cscope, &st.label).to_uppercase());
                with_ui(|ui| {
                    if let Some(c) = ccls {
                        ui.add_class(col, c);
                    }
                    if let Some(c) = vcls {
                        ui.add_class(vn, c);
                    }
                    if let Some(c) = lcls {
                        ui.add_class(ln, c);
                    }
                    ui.append_child(col, vn);
                    ui.append_child(col, ln);
                    ui.append_child(srow, col);
                });
            }
        }
    }
}

fn estimate_display_width_px(display: &WorkflowDisplay, scope: &EvalScope<'_>) -> f32 {
    match &display.r#type {
        DisplayType::Typography { text, .. } => {
            interpolate_scope(scope, text).trim().chars().count() as f32 * 8.4
        }
        DisplayType::Text { text, .. } => {
            interpolate_scope(scope, text).trim().chars().count() as f32 * 8.4
        }
        DisplayType::Badge { text, .. } => {
            interpolate_scope(scope, text).trim().chars().count() as f32 * 7.6 + 18.0
        }
        DisplayType::Image { .. } | DisplayType::UserAvatar { .. } => 24.0,
        DisplayType::Media { size, .. } => match size {
            UiSize::ExtraSmall => 18.0,
            UiSize::Small => 24.0,
            UiSize::Medium => 36.0,
            UiSize::Large => 48.0,
            UiSize::ExtraLarge | UiSize::Fill => 64.0,
        },
        DisplayType::Person { name, meta, .. } => {
            let n = interpolate_scope(scope, name).trim().chars().count();
            let m = meta
                .as_deref()
                .map(|s| interpolate_scope(scope, s).trim().chars().count())
                .unwrap_or(0);
            32.0 + n.max(m) as f32 * 8.4
        }
        DisplayType::Icon { .. } => 18.0,
        DisplayType::Stat { value, label, .. } => {
            let v = interpolate_scope(scope, value).trim().chars().count();
            let l = interpolate_scope(scope, label).trim().chars().count();
            v.max(l) as f32 * 8.4
        }
        DisplayType::Row {
            lead,
            title,
            meta,
            trail,
            ..
        } => {
            let lw: f32 = lead
                .iter()
                .map(|c| estimate_display_width_px(c, scope))
                .sum();
            let tw: f32 = trail
                .iter()
                .map(|c| estimate_display_width_px(c, scope))
                .sum();
            let tlen = interpolate_scope(scope, title).trim().chars().count();
            let mlen = meta
                .as_deref()
                .map(|s| interpolate_scope(scope, s).trim().chars().count())
                .unwrap_or(0);
            lw + tw + tlen.max(mlen) as f32 * 8.4 + 12.0
        }
        DisplayType::Link { content, .. } | DisplayType::Div { content, .. } => {
            let gaps = content.len().saturating_sub(1) as f32 * 6.0;
            content
                .iter()
                .map(|c| estimate_display_width_px(c, scope))
                .sum::<f32>()
                + gaps
        }
        DisplayType::Stack {
            direction, content, ..
        } => match direction {
            FlexDirection::Row => {
                let gaps = content.len().saturating_sub(1) as f32 * 6.0;
                content
                    .iter()
                    .map(|c| estimate_display_width_px(c, scope))
                    .sum::<f32>()
                    + gaps
            }
            FlexDirection::Col => content
                .iter()
                .map(|c| estimate_display_width_px(c, scope))
                .fold(0.0, f32::max),
        },
        _ => 0.0,
    }
}

fn is_known_stat_header(lbl: &str) -> bool {
    matches!(
        lbl,
        "gp" | "w"
            | "l"
            | "ot"
            | "otl"
            | "pts"
            | "diff"
            | "gf"
            | "ga"
            | "l10"
            | "strk"
            | "g"
            | "a"
            | "p"
            | "+/-"
            | "sv%"
            | "gaa"
            | "so"
            | "pct"
            | "pos"
            | "line"
            | "pim"
            | "sog"
            | "toi"
    )
}

fn compute_table_col_classes(headers: &[TableHeader], col_widths_px: &[f32]) -> Vec<String> {
    let total = headers.len();
    let mut flex_flags = vec![false; total];
    let mut widths: Vec<String> = Vec::with_capacity(total);

    for (idx, h) in headers.iter().enumerate() {
        let lbl = h.label.trim().to_ascii_lowercase();
        let est_px = col_widths_px
            .get(idx)
            .copied()
            .unwrap_or_else(|| h.label.trim().chars().count() as f32 * 8.0);
        let has_img = h.image.is_some();
        let explicit_rank = lbl == "#" || lbl == "rk" || lbl == "rank";
        let empty_tiny_rank = lbl.is_empty() && !has_img && est_px <= 44.0;
        let is_stat = h.numeric || is_known_stat_header(&lbl);

        if let Some(w) = &h.width {
            widths.push(format!("w-[{w}] shrink-0"));
        } else if explicit_rank || empty_tiny_rank {
            widths.push("w-6 shrink-0".into());
        } else if is_stat {
            let needed_px = (est_px + 8.0).clamp(26.0, 180.0).ceil() as u32;
            widths.push(format!("w-[{needed_px}px] shrink-0"));
        } else {
            flex_flags[idx] = true;
            widths.push("flex-1 min-w-0 overflow-hidden".into());
        }
    }

    // If multiple columns are flexible (e.g. NHL Standings has compact "Team" = `[logo] NJD` ~60px
    // alongside wide "Name" = `"New Jersey Devils"` ~160px), size the compact ones to their content
    // so the wide label column gets all remaining width cleanly.
    let flex_indices: Vec<usize> = flex_flags
        .iter()
        .enumerate()
        .filter_map(|(i, &f)| f.then_some(i))
        .collect();
    if flex_indices.len() >= 2 {
        let max_flex_px = flex_indices
            .iter()
            .map(|&i| col_widths_px.get(i).copied().unwrap_or(0.0))
            .fold(0.0_f32, f32::max);
        for &i in &flex_indices {
            let w_px = col_widths_px.get(i).copied().unwrap_or(0.0);
            if w_px <= 88.0 && max_flex_px > w_px + 24.0 {
                let needed_px = (w_px + 14.0).clamp(48.0, 104.0).ceil() as u32;
                flex_flags[i] = false;
                widths[i] = format!("w-[{needed_px}px] shrink-0");
            }
        }
    }

    // Ensure at least one column expands (`flex-1`) so tables always fill 100% width cleanly.
    if !flex_flags.iter().any(|&f| f) && total > 0 {
        let pick = headers
            .iter()
            .position(|h| h.width.is_none() && !h.numeric)
            .unwrap_or(0);
        flex_flags[pick] = true;
        widths[pick] = "flex-1 min-w-0 overflow-hidden".into();
    }

    headers
        .iter()
        .enumerate()
        .map(|(idx, h)| {
            let lbl = h.label.trim().to_ascii_lowercase();
            let is_stat = h.numeric || is_known_stat_header(&lbl);
            let mut parts = vec![
                "flex".to_string(),
                "items-center".to_string(),
                "gap-1.5".to_string(),
            ];
            match h.align.as_deref() {
                Some("right") => parts.push("justify-end".into()),
                Some("center") => parts.push("justify-center".into()),
                _ if is_stat => parts.push("justify-end".into()),
                _ => {}
            }
            parts.push(widths[idx].clone());
            parts.join(" ")
        })
        .collect()
}

fn mount_bool_input(
    parent: NodeId,
    id: &str,
    input: &Value,
    label: &str,
    is_switch: bool,
    scope: &EvalScope<'_>,
    on_action: &WorkflowActionHandler,
) {
    let initial = scope
        .get_nested(id)
        .and_then(|v| v.as_bool())
        .or_else(|| input.get("default_value").and_then(|v| v.as_bool()))
        .unwrap_or(false);
    let checked = create_signal(initial);
    let fctx = current_form();
    if let Some(f) = &fctx {
        f.values
            .borrow_mut()
            .insert(id.to_string(), Value::Bool(initial));
    }

    let on_change = input
        .get("on_change_action")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let mut on_change_extra: HashMap<String, Value> = HashMap::new();
    if let Some(extra_obj) = input
        .get("on_change_action")
        .and_then(|v| v.as_array())
        .and_then(|a| a.get(1))
        .and_then(|v| v.as_object())
    {
        for (k, v) in extra_obj {
            let val = match v {
                Value::String(s) => Value::String(interpolate_scope(scope, s)),
                other => other.clone(),
            };
            on_change_extra.insert(k.clone(), val);
        }
    }

    let (row_cls, _) = ensure_tailwind_class(
        "inline-flex items-center gap-2.5 py-1 text-sm text-foreground",
        false,
    );
    let (box_off, _) = ensure_tailwind_class(
        if is_switch {
            "flex h-5 w-9 items-center justify-start rounded-full border border-white/15 bg-zinc-800 px-0.5 transition-all duration-150 active:scale-95"
        } else {
            "flex size-5 items-center justify-center rounded-md border border-white/25 bg-black/40 transition-all duration-150 active:scale-95"
        },
        false,
    );
    let (box_on, _) = ensure_tailwind_class(
        if is_switch {
            "flex h-5 w-9 items-center justify-end rounded-full bg-primary px-0.5 transition-all duration-150 active:scale-95"
        } else {
            "flex size-5 items-center justify-center rounded-md bg-primary text-primary-foreground transition-all duration-150 active:scale-95"
        },
        false,
    );
    let (knob_cls, _) = ensure_tailwind_class("size-3.5 rounded-full bg-white transition-all duration-150", false);
    let (knob_on_cls, _) = ensure_tailwind_class("size-3.5 rounded-full bg-zinc-950 transition-all duration-150", false);
    let (chk_cls, _) = ensure_tailwind_class("size-3.5 text-primary-foreground transition-all duration-150", false);

    let row = el_row();
    let indicator = el_row();
    let inner = if is_switch {
        el_col()
    } else {
        el_icon("check")
    };
    let id_owned = id.to_string();
    let handler = on_action.clone();

    let label_node_opt = if !label.is_empty() {
        Some(el_text(label.to_string()))
    } else {
        None
    };

    with_ui(|ui| {
        if let Some(c) = row_cls {
            ui.add_class(row, c);
        }
        if let Some(c) = if is_switch { knob_cls } else { chk_cls } {
            ui.add_class(inner, c);
        }
        ui.set_on_press(row, move || {
            let next = !checked.get();
            checked.set(next);
            if let Some(f) = &fctx {
                f.values
                    .borrow_mut()
                    .insert(id_owned.clone(), Value::Bool(next));
            }
            if let Some(act) = &on_change {
                let mut m = on_change_extra.clone();
                m.insert(id_owned.clone(), Value::Bool(next));
                handler(act.clone(), m);
            }
        });
        if is_switch {
            ui.append_child(indicator, inner);
        }
        ui.append_child(row, indicator);
        if let Some(t) = label_node_opt {
            ui.append_child(row, t);
        }
        ui.append_child(parent, row);
    });

    create_effect(move || {
        let on = checked.get();
        with_ui(|ui| {
            if let Some(c) = box_off {
                ui.toggle_class(indicator, c, !on);
            }
            if let Some(c) = box_on {
                ui.toggle_class(indicator, c, on);
            }
            if is_switch {
                // Keep the SAME `inner` node mounted so its GPU `AnimState.rel_x` slides smoothly left <-> right!
                if let Some(c) = knob_cls {
                    ui.toggle_class(inner, c, !on);
                }
                if let Some(c) = knob_on_cls {
                    ui.toggle_class(inner, c, on);
                }
            } else {
                ui.detach_children(indicator);
                if on {
                    ui.append_child(indicator, inner);
                }
            }
        });
    });
}

fn mount_select_from_list(
    parent: NodeId,
    id: &str,
    input: &Value,
    cfg: &Value,
    multi: bool,
    scope: &EvalScope<'_>,
    on_action: &WorkflowActionHandler,
) {
    let items_key = cfg.get("items_key").and_then(|v| v.as_str()).unwrap_or("");
    let as_name = cfg.get("as").and_then(|v| v.as_str()).unwrap_or("item");
    let val_tpl = cfg.get("value").and_then(|v| v.as_str()).unwrap_or("");
    let Some(Value::Array(items)) = scope.get_nested(items_key) else {
        return;
    };
    let initial: Vec<String> = match scope.get_nested(id) {
        Some(Value::Array(arr)) => arr.iter().map(value_to_display_string).collect(),
        Some(v) => {
            let s = value_to_display_string(v);
            if s.is_empty() {
                vec![]
            } else {
                vec![s]
            }
        }
        None => vec![],
    };
    let fctx = current_form();
    if let Some(f) = &fctx {
        let init_val = if multi {
            Value::Array(initial.iter().cloned().map(Value::String).collect())
        } else {
            Value::String(initial.first().cloned().unwrap_or_default())
        };
        f.values.borrow_mut().insert(id.to_string(), init_val);
    }
    let selected_sig = create_signal(initial);
    let on_change_arr = input.get("on_change_action").and_then(|v| v.as_array());
    let on_change = on_change_arr
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let on_change_extra: HashMap<String, Value> = on_change_arr
        .and_then(|a| a.get(1))
        .and_then(|v| v.as_object())
        .map(|obj| {
            obj.iter()
                .map(|(k, v)| {
                    let resolved = match v {
                        Value::String(s) => Value::String(interpolate_scope(scope, s)),
                        other => other.clone(),
                    };
                    (k.clone(), resolved)
                })
                .collect()
        })
        .unwrap_or_default();

    let (wrap_cls, _) = ensure_tailwind_class("flex w-full flex-wrap gap-2", true);
    let (pill_off, _) = ensure_tailwind_class(
        "inline-flex items-center gap-2 rounded-xl border border-white/15 bg-white/[0.03] px-3 py-2 text-xs font-medium text-foreground hover:bg-white/[0.08]",
        false,
    );
    let (pill_on, _) = ensure_tailwind_class(
        "inline-flex items-center gap-2 rounded-xl border border-primary bg-primary/15 px-3 py-2 text-xs font-semibold text-primary",
        false,
    );
    let wrap = el_row();
    with_ui(|ui| {
        if let Some(c) = wrap_cls {
            ui.add_class(wrap, c);
        }
        ui.append_child(parent, wrap);
    });

    let mut nodes: Vec<(String, NodeId)> = Vec::new();
    for (idx, item) in items.iter().enumerate() {
        let cs = EvalScope::Bind {
            key: as_name,
            val: item,
            index: Some(idx),
            parent: scope,
        };
        let v = if val_tpl.is_empty() {
            value_to_display_string(item)
        } else {
            interpolate_scope(&cs, val_tpl)
        };
        let label = item
            .get("label")
            .or_else(|| item.get("name"))
            .or_else(|| item.get("title"))
            .map(value_to_display_string)
            .unwrap_or_else(|| v.clone());
        let btn = el_row();
        let txt = el_text(label);
        let v_click = v.clone();
        let id_owned = id.to_string();
        let fctx_c = fctx.clone();
        let act_c = on_change.clone();
        let extra_c = on_change_extra.clone();
        let handler = on_action.clone();
        with_ui(|ui| {
            ui.set_on_press(btn, move || {
                let mut cur = selected_sig.get();
                if multi {
                    if let Some(pos) = cur.iter().position(|x| x == &v_click) {
                        cur.remove(pos);
                    } else {
                        cur.push(v_click.clone());
                    }
                } else {
                    cur = vec![v_click.clone()];
                }
                let val_json = if multi {
                    Value::Array(cur.iter().cloned().map(Value::String).collect())
                } else {
                    Value::String(v_click.clone())
                };
                selected_sig.set(cur);
                if let Some(f) = &fctx_c {
                    f.values.borrow_mut().insert(id_owned.clone(), val_json.clone());
                }
                if let Some(act) = &act_c {
                    let mut m = extra_c.clone();
                    m.insert(id_owned.clone(), val_json);
                    handler(act.clone(), m);
                }
            });
            ui.append_child(btn, txt);
            ui.append_child(wrap, btn);
        });
        nodes.push((v, btn));
    }

    create_effect(move || {
        let cur = selected_sig.get();
        with_ui(|ui| {
            for (v, nid) in &nodes {
                let on = cur.contains(v);
                if let Some(c) = pill_off {
                    ui.toggle_class(*nid, c, !on);
                }
                if let Some(c) = pill_on {
                    ui.toggle_class(*nid, c, on);
                }
            }
        });
    });
}

fn mount_select_input(
    parent: NodeId,
    id: &str,
    input: &Value,
    select: &Value,
    scope: &EvalScope<'_>,
    on_action: &WorkflowActionHandler,
    ctx: MountCtx,
) {
    let items_key = select
        .get("items_key")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let as_name = select.get("as").and_then(|v| v.as_str()).unwrap_or("item");
    let val_tpl = select.get("value").and_then(|v| v.as_str()).unwrap_or("");
    let lbl_tpl = select.get("option_label").and_then(|v| v.as_str());

    let cur_val = scope
        .get_nested(id)
        .map(value_to_display_string)
        .unwrap_or_else(|| {
            input
                .get("default_value")
                .map(value_to_display_string)
                .unwrap_or_else(|| "all".into())
        });

    let mut options: Vec<(String, String)> = select
        .get("options")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .map(|o| {
                    let v = o
                        .get("value")
                        .map(value_to_display_string)
                        .unwrap_or_default();
                    let l = o
                        .get("label")
                        .map(value_to_display_string)
                        .unwrap_or_else(|| v.clone());
                    (v, l)
                })
                .collect()
        })
        .unwrap_or_default();

    if options.is_empty() && !items_key.is_empty() {
        if let Some(Value::Array(arr)) = scope.get_nested(items_key) {
            options = arr
                .iter()
                .enumerate()
                .map(|(idx, o)| {
                    let cs = EvalScope::Bind {
                        key: as_name,
                        val: o,
                        index: Some(idx),
                        parent: scope,
                    };
                    let v = if !val_tpl.is_empty() {
                        interpolate_scope(&cs, val_tpl)
                    } else {
                        o.get("value")
                            .map(value_to_display_string)
                            .unwrap_or_default()
                    };
                    let l = if let Some(lt) = lbl_tpl {
                        interpolate_scope(&cs, lt)
                    } else {
                        o.get("label")
                            .map(value_to_display_string)
                            .unwrap_or_else(|| v.clone())
                    };
                    (v, l)
                })
                .collect();
        }
    }

    let selected_sig = create_signal(cur_val.clone());
    let open_sig = create_signal(false);
    let fctx = current_form();
    if let Some(f) = &fctx {
        f.values
            .borrow_mut()
            .insert(id.to_string(), Value::String(cur_val.clone()));
    }

    let placeholder = select
        .get("placeholder")
        .and_then(|v| v.as_str())
        .map(|s| interpolate_scope(scope, s))
        .unwrap_or_else(|| "Select...".to_string());

    let field_label = select
        .get("label")
        .or_else(|| input.get("label"))
        .and_then(|v| v.as_str())
        .map(|s| interpolate_scope(scope, s))
        .unwrap_or_default();

    let inline_picker = !ctx.parent_is_col || ctx.in_inline_row;
    let select_cls = if !inline_picker {
        "flex h-9 w-full items-center justify-between gap-2 rounded-md border border-input bg-background px-3 py-1.5 text-sm text-foreground hover:bg-foreground/[0.06]"
    } else {
        "inline-flex shrink-0 items-center justify-between gap-2 rounded-lg border border-foreground/10 bg-foreground/[0.03] px-3 py-1.5 text-sm font-medium text-foreground hover:border-foreground/25 hover:bg-foreground/[0.06]"
    };
    let (cls, _) = ensure_tailwind_class(select_cls, !inline_picker);
    let pill = el_row();
    let label_node = el_text(
        options
            .iter()
            .find(|(v, _)| v == &cur_val)
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| {
                if cur_val.is_empty() {
                    placeholder.clone()
                } else {
                    cur_val.clone()
                }
            }),
    );
    let chev = el_icon("chevron-down");
    let (icls, _) = ensure_tailwind_class("size-3.5 text-zinc-400", false);

    let on_change_arr = input.get("on_change_action").and_then(|v| v.as_array());
    let on_change = on_change_arr
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let on_change_extra: HashMap<String, Value> = on_change_arr
        .and_then(|a| a.get(1))
        .and_then(|v| v.as_object())
        .map(|obj| {
            obj.iter()
                .map(|(k, v)| {
                    let resolved = match v {
                        Value::String(s) => Value::String(interpolate_scope(scope, s)),
                        other => other.clone(),
                    };
                    (k.clone(), resolved)
                })
                .collect()
        })
        .unwrap_or_default();
    let id_owned = id.to_string();
    let handler = on_action.clone();
    let options_rc = Rc::new(options);

    // Match `select.svelte:73-78`: wrap `<Label>` above `<Select.Trigger>` inside `look.field` (`flex min-w-0 flex-col gap-1`)
    let field_wrap = if !inline_picker && !field_label.is_empty() {
        let wrap = el_col();
        let fl = el_text(field_label);
        let (w_cls, _) = ensure_tailwind_class("flex w-full min-w-0 flex-col gap-1", true);
        let (fl_cls, _) = ensure_tailwind_class("text-xs font-medium text-foreground", false);
        with_ui(|ui| {
            if let Some(c) = w_cls {
                ui.add_class(wrap, c);
            }
            if let Some(c) = fl_cls {
                ui.add_class(fl, c);
            }
            ui.append_child(wrap, fl);
        });
        Some(wrap)
    } else {
        None
    };

    with_ui(|ui| {
        if let Some(c) = cls {
            ui.add_class(pill, c);
        }
        if let Some(c) = icls {
            ui.add_class(chev, c);
        }
        ui.set_on_press(pill, move || {
            open_sig.set(!open_sig.get());
        });
        ui.append_child(pill, label_node);
        ui.append_child(pill, chev);
        if let Some(wrap) = field_wrap {
            ui.append_child(wrap, pill);
            ui.append_child(parent, wrap);
        } else {
            ui.append_child(parent, pill);
        }
    });

    let opts_lbl = options_rc.clone();
    let ph_lbl = placeholder.clone();
    create_effect(move || {
        let val = selected_sig.get();
        let lbl = opts_lbl
            .iter()
            .find(|(v, _)| v == &val)
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| if val.is_empty() { ph_lbl.clone() } else { val });
        with_ui(|ui| ui.set_text(label_node, lbl));
    });

    let opts_pop = options_rc.clone();
    mount_if(
        pill,
        move || open_sig.get(),
        move |slot| {
            let pop = el_popover();
            let anchor_w = with_ui(|ui| ui.nodes.get(pill).map(|n| n.rect.w.round() as u32).unwrap_or(0));
            let menu_tw = if anchor_w >= 160 {
                format!(
                    "flex w-[{anchor_w}px] max-h-[260px] flex-col gap-0.5 rounded-lg border border-white/15 bg-[#0b0b0d] p-1"
                )
            } else {
                "flex min-w-[200px] max-h-[260px] flex-col gap-0.5 rounded-lg border border-white/15 bg-[#0b0b0d] p-1".to_string()
            };
            let (menu_cls, _) = ensure_tailwind_class(&menu_tw, false);
            let (opt_cls, _) = ensure_tailwind_class(
                "flex w-full items-center gap-2 rounded-md px-2.5 py-2 text-sm text-zinc-100 hover:bg-white/[0.08]",
                true,
            );
            let (opt_active, _) = ensure_tailwind_class(
                "flex w-full items-center gap-2 rounded-md bg-white/[0.08] px-2.5 py-2 text-sm text-white",
                true,
            );
            let (chk_slot_cls, _) = ensure_tailwind_class("flex size-4 shrink-0 items-center justify-center", false);
            let (chk_cls, _) = ensure_tailwind_class("size-3.5 text-zinc-100 shrink-0", false);

            let list = el_scroll();
            let active_val = selected_sig.get();
            let built_items: Vec<(NodeId, NodeId, NodeId, Option<NodeId>, bool, String)> = opts_pop
                .iter()
                .map(|(val, lbl)| {
                    let is_sel = val == &active_val;
                    let item = el_row();
                    let chk_slot = el_row();
                    let t = el_text(lbl.clone());
                    let chk = if is_sel { Some(el_icon("check")) } else { None };
                    (item, chk_slot, t, chk, is_sel, val.clone())
                })
                .collect();
            with_ui(|ui| {
                ui.set_popover_side(pop, "bottom");
                ui.set_on_dismiss(pop, move || open_sig.set(false));
                if let Some(c) = menu_cls {
                    ui.add_class(list, c);
                }
                for (item, chk_slot, t, chk_opt, is_sel, v_owned) in built_items {
                    if let Some(c) = if is_sel { opt_active } else { opt_cls } {
                        ui.add_class(item, c);
                    }
                    if let Some(c) = chk_slot_cls {
                        ui.add_class(chk_slot, c);
                    }
                    if let Some(chk) = chk_opt {
                        if let Some(c) = chk_cls {
                            ui.add_class(chk, c);
                        }
                        ui.append_child(chk_slot, chk);
                    }
                    ui.append_child(item, chk_slot);
                    ui.append_child(item, t);
                    let id_c = id_owned.clone();
                    let fctx_c = fctx.clone();
                    let act_c = on_change.clone();
                    let extra_c = on_change_extra.clone();
                    let h_c = handler.clone();
                    ui.set_on_press(item, move || {
                        selected_sig.set(v_owned.clone());
                        open_sig.set(false);
                        if let Some(f) = &fctx_c {
                            f.values
                                .borrow_mut()
                                .insert(id_c.clone(), Value::String(v_owned.clone()));
                        }
                        if let Some(act) = &act_c {
                            let mut map = extra_c.clone();
                            map.insert(id_c.clone(), Value::String(v_owned.clone()));
                            h_c(act.clone(), map);
                        }
                    });
                    ui.append_child(list, item);
                }
                ui.append_child(pop, list);
                ui.append_child(slot, pop);
            });
        },
        None,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use forma_core::{compute_layout, reset_runtime, reset_ui, ApproxTextMeasurer, NodeKind};
    use serde_json::json;

    #[test]
    fn workflow_renders_real_postgres_standings_schema_and_conditions() {
        reset_runtime();
        reset_ui();

        let raw_def = json!({
            "id": "nhl_standings_workflow",
            "name": "NHL Standings",
            "nodes": {
                "standings_results_node": {
                    "title": "Current NHL Standings",
                    "layout": null,
                    "visuals": [{
                        "id": "standings_dashboard",
                        "display": {
                            "Block": {
                                "class": "mx-auto flex w-full max-w-3xl flex-col gap-2 p-4 md:p-6",
                                "content": [
                                    { "type": { "Text": { "text": "League Standings" } }, "class": "text-2xl font-bold text-white" },
                                    { "type": { "Text": { "text": "Mobile Only" } }, "class": "md:hidden text-xs" },
                                    { "type": { "Text": { "text": "Desktop Only" } }, "class": "hidden md:block text-xs" },
                                    {
                                        "type": {
                                            "Condition": {
                                                "condition": { "ResponseExists": "empty_str" },
                                                "content": [
                                                    { "type": { "Text": { "text": "Should Not Show" } }, "class": "" }
                                                ]
                                            }
                                        },
                                        "class": ""
                                    },
                                    {
                                        "type": {
                                            "Div": {
                                                "content": [
                                                    { "type": { "Text": { "text": "Inset Label" } }, "class": "mx-4 border-t border-white/5 pt-2 text-xs" }
                                                ]
                                            }
                                        },
                                        "class": "rounded-2xl border border-white/10 flex flex-col"
                                    },
                                    {
                                        "type": {
                                            "List": {
                                                "as": "r",
                                                "items_key": "standings_rows",
                                                "content": [
                                                    {
                                                        "type": {
                                                            "Condition": {
                                                                "condition": { "ResponseEquals": { "field": "r.kind", "value": "team" } },
                                                                "content": [
                                                                    { "type": { "Text": { "text": "{r.team_name}" } }, "class": "text-sm font-bold text-white" }
                                                                ]
                                                            }
                                                        },
                                                        "class": ""
                                                    }
                                                ]
                                            }
                                        },
                                        "class": "flex flex-col"
                                    }
                                ]
                            }
                        }
                    }]
                }
            },
            "responses": {}
        });

        let def: WorkflowDefinition = serde_json::from_value(raw_def).expect("real def parses");
        let mut live = HashMap::new();
        live.insert("empty_str".into(), json!(""));
        live.insert(
            "standings_rows".into(),
            json!([
                { "kind": "conference", "label": "Eastern" },
                { "kind": "team", "team_name": "New Jersey Devils" }
            ]),
        );
        let wf = def.into_resource("inst-1", "wf-nhl_standings_workflow-hockey", "standings_results_node", &live);

        let handler: WorkflowActionHandler = Rc::new(|_, _| {});
        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        mount_workflow(root, &wf, &handler);
        with_ui(|ui| compute_layout(ui, 800.0, 600.0, &ApproxTextMeasurer));

        let texts: Vec<String> = with_ui(|ui| {
            ui.nodes
                .values()
                .filter_map(|n| match &n.kind {
                    NodeKind::Text(s) => Some(s.clone()),
                    _ => None,
                })
                .collect()
        });
        assert!(texts.iter().any(|t| t == "League Standings"));
        assert!(texts.iter().any(|t| t == "New Jersey Devils"));
        assert!(texts.iter().any(|t| t == "Desktop Only"));
        assert!(!texts.iter().any(|t| t == "Mobile Only"));
        assert!(!texts.iter().any(|t| t == "Should Not Show"));

        // Verify `mx-4` inset actually indents `Inset Label` by 16px from its card's left edge!
        with_ui(|ui| {
            let label = ui
                .nodes
                .values()
                .find(|n| matches!(&n.kind, NodeKind::Text(s) if s == "Inset Label"))
                .expect("Inset Label missing");
            let card_id = ui.nodes[label.parent.unwrap()].parent.unwrap();
            let card = &ui.nodes[card_id];
            assert!(
                label.rect.x - card.rect.x >= 15.0,
                "mx-4 must inset by 16px: label.x={}, card.x={}",
                label.rect.x,
                card.rect.x
            );
        });
    }

    #[test]
    fn workflow_renders_list_conditions_interpolation_and_dispatches_actions() {
        reset_runtime();
        reset_ui();

        let mut inputs = HashMap::new();
        inputs.insert("sort".into(), json!("hot"));
        inputs.insert(
            "stories".into(),
            json!([
                { "id": "s1", "title": "COP31 Climate Talks", "sources": 18 },
                { "id": "s2", "title": "Rust GPU UI", "sources": 4 }
            ]),
        );

        let wf = WorkflowResource {
            instance_id: "wf-1".into(),
            workflow_id: "all-news".into(),
            user_id: "u1".into(),
            status: "running".into(),
            waiting: false,
            updated_at: String::new(),
            inputs,
            host_title: None,
            visuals: vec![WorkflowVisual {
                id: "main".into(),
                display: VisualDisplay::Display(WorkflowDisplay::div(
                    "flex flex-col gap-4 p-6",
                    vec![
                        WorkflowDisplay::text("text-2xl font-bold text-white", "All news"),
                        WorkflowDisplay::button(
                            "rounded-full bg-primary px-3 py-1 text-xs font-bold text-primary-foreground",
                            "set_sort",
                            Some(HashMap::from([("sort".into(), json!("latest"))])),
                            vec![WorkflowDisplay::text("", "Switch to Latest")],
                        ),
                        WorkflowDisplay::list(
                            "flex flex-col gap-3",
                            "stories",
                            "story",
                            vec![WorkflowDisplay::card(
                                "rounded-xl bg-white/[0.03] p-4",
                                vec![
                                    WorkflowDisplay::text("text-base font-bold text-white", "{story.title}"),
                                    WorkflowDisplay::text("text-xs text-zinc-400", "{story.sources} sources"),
                                ],
                            )],
                        ),
                    ],
                )),
            }],
        };

        let last_action: Rc<RefCell<Option<(String, HashMap<String, Value>)>>> =
            Rc::new(RefCell::new(None));
        let last_clone = last_action.clone();
        let handler: WorkflowActionHandler = Rc::new(move |act, map| {
            *last_clone.borrow_mut() = Some((act, map));
        });

        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        mount_workflow(root, &wf, &handler);
        with_ui(|ui| compute_layout(ui, 800.0, 600.0, &ApproxTextMeasurer));

        let texts: Vec<String> = with_ui(|ui| {
            ui.nodes
                .values()
                .filter_map(|n| match &n.kind {
                    NodeKind::Text(s) => Some(s.clone()),
                    _ => None,
                })
                .collect()
        });
        assert!(texts.iter().any(|t| t == "COP31 Climate Talks"));
        assert!(texts.iter().any(|t| t == "18 sources"));

        let btn_cb = with_ui(|ui| {
            ui.nodes
                .values()
                .find(|n| n.on_press.is_some())
                .and_then(|n| n.on_press.clone())
        })
        .expect("workflow button missing");
        btn_cb();

        let fired = last_action.borrow().clone().expect("action should fire");
        assert_eq!(fired.0, "set_sort");
        assert_eq!(fired.1.get("sort"), Some(&json!("latest")));
    }

    #[test]
    fn workflow_interactive_select_dialog_form_chart_carousel_and_games() {
        reset_runtime();
        reset_ui();

        let mut inputs = HashMap::new();
        inputs.insert(
            "topics".into(),
            json!([
                { "value": "all", "label": "All topics" },
                { "value": "tech", "label": "Tech" }
            ]),
        );
        inputs.insert(
            "stats".into(),
            json!([
                { "day": "Mon", "pts": 12 },
                { "day": "Tue", "pts": 28 },
                { "day": "Wed", "pts": 19 }
            ]),
        );
        inputs.insert(
            "slides".into(),
            json!([{ "title": "Slide One" }, { "title": "Slide Two" }]),
        );

        let wf = WorkflowResource {
            instance_id: "wf-controls".into(),
            workflow_id: "controls".into(),
            user_id: "dazed".into(),
            status: "active".into(),
            waiting: false,
            updated_at: String::new(),
            inputs,
            host_title: None,
            visuals: vec![WorkflowVisual {
                id: "main".into(),
                display: VisualDisplay::Display(WorkflowDisplay {
                    class: String::new(),
                    mark: None,
                    r#type: DisplayType::Form {
                        server_action_id: "save_form".into(),
                        content: vec![
                            WorkflowDisplay {
                                class: String::new(),
                                mark: None,
                                r#type: DisplayType::Input {
                                    id: "topic".into(),
                                    input: json!({
                                        "type": { "Select": { "items_key": "topics" } },
                                        "default_value": "all",
                                        "on_change_action": ["pick_topic"]
                                    }),
                                },
                            },
                            WorkflowDisplay {
                                class: String::new(),
                                mark: None,
                                r#type: DisplayType::Input {
                                    id: "notify".into(),
                                    input: json!({
                                        "type": { "Checkbox": { "label": "Enable alerts" } }
                                    }),
                                },
                            },
                            WorkflowDisplay {
                                class: String::new(),
                                mark: None,
                                r#type: DisplayType::Action {
                                    label: "Save".into(),
                                    icon: None,
                                    look: ActionLook::Primary,
                                    act: Act {
                                        action: "save_form".into(),
                                        inputs: None,
                                        disabled: None,
                                    },
                                    full_width: false,
                                    submit: true,
                                    scroll_to: None,
                                },
                            },
                            WorkflowDisplay {
                                class: String::new(),
                                mark: None,
                                r#type: DisplayType::Dialog {
                                    label: "Open Info".into(),
                                    icon: None,
                                    look: ActionLook::Primary,
                                    title: "Details".into(),
                                    description: Some("Modal description".into()),
                                    content: vec![WorkflowDisplay::text("", "Inside Modal")],
                                },
                            },
                            WorkflowDisplay {
                                class: String::new(),
                                mark: None,
                                r#type: DisplayType::Chart {
                                    r#type: ChartType::Bar,
                                    chart_data_key: "stats".into(),
                                    config: ChartConfig::default(),
                                    x: "day".into(),
                                    y: "pts".into(),
                                    axis: None,
                                },
                            },
                            WorkflowDisplay {
                                class: String::new(),
                                mark: None,
                                r#type: DisplayType::Carousel {
                                    items_key: "slides".into(),
                                    r#as: "s".into(),
                                    content: vec![WorkflowDisplay::text("", "{s.title}")],
                                    on_select_action: None,
                                    input_map: None,
                                    active_key: None,
                                },
                            },
                            WorkflowDisplay {
                                class: String::new(),
                                mark: None,
                                r#type: DisplayType::SnakeRun {
                                    level: "lvl".into(),
                                    action: "submit_run".into(),
                                },
                            },
                        ],
                    },
                }),
            }],
        };

        let last: Rc<RefCell<Option<(String, HashMap<String, Value>)>>> =
            Rc::new(RefCell::new(None));
        let last_c = last.clone();
        let handler: WorkflowActionHandler = Rc::new(move |a, m| {
            *last_c.borrow_mut() = Some((a, m));
        });

        let root = el_col();
        with_ui(|ui| ui.root = Some(root));
        mount_workflow(root, &wf, &handler);
        with_ui(|ui| compute_layout(ui, 900.0, 700.0, &ApproxTextMeasurer));

        // 1) Open Dialog modal and verify "Inside Modal" mounts in Overlay
        let open_dlg = with_ui(|ui| {
            let tid = ui
                .nodes
                .values()
                .find(|n| matches!(&n.kind, NodeKind::Text(s) if s == "Open Info"))
                .map(|n| n.parent.unwrap())
                .unwrap();
            ui.nodes[tid].on_press.clone().unwrap()
        });
        open_dlg();
        let has_modal_text = with_ui(|ui| {
            ui.nodes
                .values()
                .any(|n| matches!(&n.kind, NodeKind::Text(s) if s == "Inside Modal"))
        });
        assert!(has_modal_text, "Dialog overlay should render content");

        // 2) Toggle Checkbox ("Enable alerts") and Submit Form -> verify form payload includes notify=true!
        let toggle_cb = with_ui(|ui| {
            let tid = ui
                .nodes
                .values()
                .find(|n| matches!(&n.kind, NodeKind::Text(s) if s == "Enable alerts"))
                .map(|n| n.parent.unwrap())
                .unwrap();
            ui.nodes[tid].on_press.clone().unwrap()
        });
        toggle_cb();

        let submit_cb = with_ui(|ui| {
            let tid = ui
                .nodes
                .values()
                .find(|n| matches!(&n.kind, NodeKind::Text(s) if s == "Save"))
                .map(|n| n.parent.unwrap())
                .unwrap();
            ui.nodes[tid].on_press.clone().unwrap()
        });
        submit_cb();
        let submitted = last.borrow().clone().expect("form submit fired");
        assert_eq!(submitted.0, "save_form");
        assert_eq!(submitted.1.get("notify"), Some(&json!(true)));
        assert_eq!(submitted.1.get("topic"), Some(&json!("all")));

        // 3) Verify Chart + SnakeRun registered real GPU Canvas nodes
        let canvas_count = with_ui(|ui| {
            ui.nodes
                .values()
                .filter(|n| matches!(n.kind, NodeKind::Canvas { .. }))
                .count()
        });
        assert_eq!(canvas_count, 2, "Chart + SnakeRun should mount 2 GPU Canvas nodes");
    }

    #[test]
    fn player_card_and_cosmetic_preview_deserialize_and_render() {
        let res: WorkflowResource = serde_json::from_value(json!({
            "instance_id": "showcase-1",
            "workflow_id": "wf-showcase-",
            "inputs": {
                "profile_card": {
                    "display_name": "Tim",
                    "username": "tim",
                    "rank_label": "Rank #1",
                    "bio": "Hello world"
                },
                "items": [
                    {
                        "title": "First Blood",
                        "subtitle": "Win your first game",
                        "rarity": "gold"
                    }
                ]
            },
            "visuals": [
                {
                    "id": "v1",
                    "display": {
                        "Block": {
                            "content": [
                                { "type": { "PlayerCard": { "key": "profile_card" } } },
                                {
                                    "type": {
                                        "Items": {
                                            "items_key": "items",
                                            "as": "it",
                                            "layout": { "Stack": { "gap": "Tight" } },
                                            "content": [
                                                { "type": { "CosmeticPreview": { "key": "it" } } }
                                            ]
                                        }
                                    }
                                }
                            ]
                        }
                    }
                }
            ]
        }))
        .expect("PlayerCard & CosmeticPreview should deserialize");

        assert_eq!(count_unsupported_displays(&res), 0);
        let handler: WorkflowActionHandler = Rc::new(|_, _| {});
        let root = el_col();
        with_ui(|ui| {
            ui.set_w_px(root, 960.0);
            ui.set_h_px(root, 800.0);
            ui.root = Some(root);
        });
        mount_workflow(root, &res, &handler);
        let texts: Vec<String> = with_ui(|ui| {
            ui.nodes
                .values()
                .filter_map(|n| match &n.kind {
                    NodeKind::Text(s) => Some(s.clone()),
                    _ => None,
                })
                .collect()
        });
        assert!(texts.iter().any(|t| t == "Tim"), "expected PlayerCard name in {texts:?}");
        assert!(
            texts.iter().any(|t| t.contains("First Blood")),
            "expected CosmeticPreview title in {texts:?}"
        );
    }

    #[test]
    fn video_grid_list_and_media_produce_equal_width_aligned_columns() {
        reset_runtime();
        let res: WorkflowResource = serde_json::from_str(r#"{
            "instance_id": "inst-videos",
            "workflow_id": "wf-hockey-videos",
            "inputs": {
                "videos": [
                    { "title": "This Man Has SAVED The New Jersey Devils", "thumb": "https://img.test/1.jpg", "url": "/v/1" },
                    { "title": "The Rangers are so goddamn MISERABLE", "thumb": "https://img.test/2.jpg", "url": "/v/2" },
                    { "title": "Short", "thumb": "https://img.test/3.jpg", "url": "/v/3" },
                    { "title": "Our Teams Still SUCK! - Full Podcast Episode", "thumb": "https://img.test/4.jpg", "url": "/v/4" },
                    { "title": "Hi", "thumb": "https://img.test/5.jpg", "url": "/v/5" }
                ]
            },
            "visuals": [
                {
                    "id": "v1",
                    "display": {
                        "Page": {
                            "width": "Full",
                            "content": [
                                {
                                    "type": {
                                        "Grid": {
                                            "columns": 3,
                                            "gap": "Normal",
                                            "content": [
                                                {
                                                    "type": {
                                                        "List": {
                                                            "items_key": "videos",
                                                            "as": "v",
                                                            "content": [
                                                                {
                                                                    "type": {
                                                                        "Link": {
                                                                            "href": "{v.url}",
                                                                            "style": "Plain",
                                                                            "content": [
                                                                                {
                                                                                    "type": {
                                                                                        "Media": {
                                                                                            "src": "{v.thumb}",
                                                                                            "aspect": "Video",
                                                                                            "size": "Fill",
                                                                                            "shape": "Rounded",
                                                                                            "fit": "Cover"
                                                                                        }
                                                                                    }
                                                                                },
                                                                                {
                                                                                    "type": {
                                                                                        "Typography": {
                                                                                            "text": "{v.title}",
                                                                                            "role": "Subheading"
                                                                                        }
                                                                                    }
                                                                                }
                                                                            ]
                                                                        }
                                                                    }
                                                                }
                                                            ]
                                                        }
                                                    }
                                                }
                                            ]
                                        }
                                    }
                                }
                            ]
                        }
                    }
                }
            ]
        }"#)
        .expect("video grid resource should deserialize");

        assert_eq!(count_unsupported_displays(&res), 0);
        let handler: WorkflowActionHandler = Rc::new(|_, _| {});
        let root = el_col();
        with_ui(|ui| {
            ui.set_w_px(root, 960.0);
            ui.set_h_px(root, 800.0);
            ui.root = Some(root);
        });
        mount_workflow(root, &res, &handler);
        with_ui(|ui| compute_layout(ui, 960.0, 800.0, &ApproxTextMeasurer));

        let mut imgs: Vec<(String, f32, f32, forma_core::Overflow)> = with_ui(|ui| {
            ui.nodes
                .values()
                .filter_map(|n| match &n.kind {
                    NodeKind::Image(src) => Some((src.clone(), n.rect.x, n.rect.w, n.style.overflow)),
                    _ => None,
                })
                .collect()
        });
        imgs.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(imgs.len(), 5, "expected 5 video thumbnails, got {imgs:?}");
        let w0 = imgs[0].2;
        assert!(w0 > 240.0, "expected full 1/3 column thumbnail width > 240px, got {w0}");
        for (src, _x, w, ov) in &imgs {
            assert!(
                (*w - w0).abs() < 1.5,
                "all video thumbnails must have identical width (row 1 col 1 = {w0}, {src} = {w})"
            );
            assert_eq!(
                *ov,
                forma_core::Overflow::Clip,
                "object-cover thumbnail {src} must clip for full-bleed cover"
            );
        }
        // Row 2 col 1 (4.jpg) must align with Row 1 col 1 (1.jpg); Row 2 col 2 (5.jpg) with Row 1 col 2 (2.jpg)
        assert!(
            (imgs[3].1 - imgs[0].1).abs() < 1.5,
            "row 2 col 1 x={} must align with row 1 col 1 x={}",
            imgs[3].1,
            imgs[0].1
        );
        assert!(
            (imgs[4].1 - imgs[1].1).abs() < 1.5,
            "row 2 col 2 x={} must align with row 1 col 2 x={}",
            imgs[4].1,
            imgs[1].1
        );
    }

    #[test]
    fn all_workflow_model_display_types_deserialize_with_zero_unsupported() {
        reset_runtime();
        let res: WorkflowResource = serde_json::from_value(serde_json::json!({
            "instance_id": "inst-all",
            "workflow_id": "wf-all",
            "inputs": {
                "__attached::wf-child": {
                    "instance_id": "inst-child",
                    "workflow_id": "wf-child",
                    "inputs": {},
                    "visuals": [{
                        "id": "cv1",
                        "display": { "Tile": { "content": [{ "type": { "Typography": { "text": "Attached Tile Content" } } }] } }
                    }]
                },
                "cal": [{ "date": "Dec 12", "title": "NJD vs NYR", "subtitle": "7:00 PM" }],
                "teams": [{ "name": "Devils" }, { "name": "Rangers" }],
                "card1": "Ace of Spades"
            },
            "visuals": [{
                "id": "v1",
                "display": {
                    "Page": {
                        "width": "Wide",
                        "content": [
                            { "type": "NhlStreams" },
                            { "type": { "Tile": { "workflow": "wf-child" } } },
                            { "type": { "Popover": {
                                "trigger": [{ "type": { "Typography": { "text": "Open Pop" } } }],
                                "content": [{ "id": "pv", "display": { "Block": { "content": [{ "type": { "Typography": { "text": "Inside Pop" } } }] } } }]
                            } } },
                            { "type": { "Tooltip": {
                                "tooltip_html": "Info",
                                "view_display": [{ "type": { "Typography": { "text": "Tip Target" } } }]
                            } } },
                            { "type": { "TooltipButton": {
                                "content": [{ "type": { "Typography": { "text": "TipBtn" } } }],
                                "action_id": "do_tip"
                            } } },
                            { "type": { "Calendar": { "items_key": "cal" } } },
                            { "type": { "Searchable": {
                                "target_key": "teams",
                                "as": "t",
                                "placeholder": "Find team",
                                "list_content": [{ "type": { "Typography": { "text": "{t.name}" } } }]
                            } } },
                            { "type": { "SelectCards": { "card_id_keys": ["card1"] } } },
                            { "type": { "RevealCards": { "reveal_card_keys": ["card1"] } } },
                            { "type": "GameInvite" },
                            { "type": "MultimediaLobby" },
                            { "type": { "CommandPalette": { "key": "cmd" } } }
                        ]
                    }
                }
            }]
        }))
        .expect("all 12 workflow-model DisplayType variants must deserialize");

        assert_eq!(count_unsupported_displays(&res), 0);
        let handler: WorkflowActionHandler = Rc::new(|_, _| {});
        let root = el_col();
        with_ui(|ui| {
            ui.set_w_px(root, 960.0);
            ui.set_h_px(root, 800.0);
            ui.root = Some(root);
        });
        mount_workflow(root, &res, &handler);
        with_ui(|ui| compute_layout(ui, 1024.0, 800.0, &ApproxTextMeasurer));
        let texts: Vec<String> = with_ui(|ui| {
            ui.nodes
                .values()
                .filter_map(|n| match &n.kind {
                    NodeKind::Text(s) => Some(s.clone()),
                    _ => None,
                })
                .collect()
        });
        for expected in ["NHL Live Streams", "Attached Tile Content", "Tip Target", "TipBtn", "SUN", "SAT", "Dec 12", "Devils", "Ace of Spades"] {
            assert!(
                texts.iter().any(|t| t == expected),
                "expected '{expected}' in rendered workflow texts: {texts:?}"
            );
        }
    }

    #[test]
    fn calendar_renders_7_column_grid_integer_days_logos_and_legend_without_raw_json() {
        reset_runtime();
        reset_ui();
        let res: WorkflowResource = serde_json::from_value(json!({
            "instance_id": "wf-cal-nhl",
            "workflow_id": "wf-nhl_team_hub-hockey",
            "inputs": {
                "calendar_days": [
                    { "day": 30, "outside": true },
                    { "day": 1, "label": "vs", "highlight": "#CE1126", "image": "https://assets.nhle.com/logos/nhl/svg/NYR_dark.svg", "detail": "W 4-2", "tone": "Accent", "href": "/niche/hockey/game/1" },
                    { "day": 2 },
                    { "day": 3, "label": "@", "image": "https://assets.nhle.com/logos/nhl/svg/BOS_dark.svg", "detail": "L 1-3", "tone": "Muted" },
                    { "day": 4 },
                    { "day": 5, "today": true, "label": "vs", "highlight": "#CE1126", "detail": "7:00 PM" },
                    { "day": 6 }
                ],
                "calendar_legend": [
                    { "highlight": "#CE1126", "label": "vs", "name": "Home" },
                    { "label": "@", "name": "Away" },
                    { "name": "Today", "today": true },
                    { "detail": "W", "name": "Win", "tone": "Accent" }
                ]
            },
            "visuals": [{
                "display": {
                    "Page": {
                        "content": [{
                            "type": {
                                "Calendar": {
                                    "items_key": "calendar_days",
                                    "legend_key": "calendar_legend"
                                }
                            }
                        }]
                    }
                }
            }]
        }))
        .expect("calendar workflow must deserialize");

        let clicked: Rc<std::cell::RefCell<Option<String>>> = Rc::new(std::cell::RefCell::new(None));
        let clicked_cb = clicked.clone();
        let handler: WorkflowActionHandler = Rc::new(move |act, payload| {
            if act == "__link" {
                *clicked_cb.borrow_mut() = payload.get("href").and_then(|v| v.as_str()).map(|s| s.to_string());
            }
        });
        let root = el_col();
        with_ui(|ui| {
            ui.set_w_px(root, 960.0);
            ui.set_h_px(root, 800.0);
            ui.root = Some(root);
        });
        mount_workflow(root, &res, &handler);
        with_ui(|ui| compute_layout(ui, 1024.0, 800.0, &ApproxTextMeasurer));

        let texts: Vec<String> = with_ui(|ui| {
            ui.nodes
                .values()
                .filter_map(|n| match &n.kind {
                    NodeKind::Text(s) => Some(s.clone()),
                    _ => None,
                })
                .collect()
        });
        assert!(
            !texts.iter().any(|t| t.starts_with("[{")),
            "Calendar legend must never dump raw JSON: {texts:?}"
        );
        for expected in ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT", "1", "5", "VS", "@", "W 4-2", "7:00 PM", "Home", "Away", "Today", "Win"] {
            assert!(
                texts.iter().any(|t| t == expected),
                "expected '{expected}' in rendered calendar texts: {texts:?}"
            );
        }
        // Verify 7 equal-width columns (SUN..SAT x positions strictly increasing)
        let wd_xs: Vec<f32> = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"]
            .iter()
            .map(|wd| {
                with_ui(|ui| {
                    ui.nodes
                        .values()
                        .find(|n| matches!(&n.kind, NodeKind::Text(s) if s == wd))
                        .map(|n| n.rect.x)
                        .expect("weekday missing")
                })
            })
            .collect();
        for pair in wd_xs.windows(2) {
            assert!(pair[1] > pair[0] + 60.0, "weekdays must lay out horizontally in 7 columns: {wd_xs:?}");
        }
        // Verify clicking day cell with href dispatches __link
        let day_cb = with_ui(|ui| {
            let tid = ui
                .nodes
                .iter()
                .find_map(|(id, n)| matches!(&n.kind, NodeKind::Text(s) if s == "W 4-2").then_some(id))
                .expect("W 4-2 cell text missing");
            let mut cur = ui.nodes[tid].parent;
            while let Some(pid) = cur {
                if let Some(cb) = ui.nodes[pid].on_press.clone() {
                    return Some(cb);
                }
                cur = ui.nodes[pid].parent;
            }
            None
        })
        .expect("Calendar day cell with href must be clickable");
        day_cb();
        assert_eq!(clicked.borrow().as_deref(), Some("/niche/hockey/game/1"));
    }

    #[test]
    fn select_extra_inputs_video_click_and_modal_dismiss() {
        reset_runtime();
        reset_ui();
        let res: WorkflowResource = serde_json::from_value(json!({
            "instance_id": "wf-btn-audit",
            "definition_id": "wf-btn-audit",
            "state": "active",
            "waiting": false,
            "inputs": {
                "tag": "playoffs",
                "team": "njd",
                "opts": [{ "id": "njd", "label": "Devils" }, { "id": "nyr", "label": "Rangers" }]
            },
            "visuals": [
                {
                    "display": {
                        "Page": {
                            "content": [
                                { "type": { "Video": {
                                    "src": "https://example.com/clip.mp4",
                                    "poster_src": "https://example.com/poster.jpg"
                                } } },
                                { "type": { "Input": {
                                    "id": "team",
                                    "input": {
                                        "on_change_action": ["pick_team", { "scope": "{tag}" }],
                                        "type": { "SelectFromList": { "items_key": "opts", "as": "o", "value": "{o.id}" } }
                                    }
                                } } }
                            ]
                        }
                    }
                },
                {
                    "display": {
                        "Modal": {
                            "title": "Audit Modal",
                            "content": [
                                { "type": { "Typography": { "text": "Audit Modal Content" } } }
                            ]
                        }
                    }
                }
            ]
        }))
        .expect("workflow must deserialize");

        let log: Rc<std::cell::RefCell<Vec<(String, HashMap<String, Value>)>>> =
            Rc::new(std::cell::RefCell::new(Vec::new()));
        let log_cb = log.clone();
        let handler: WorkflowActionHandler = Rc::new(move |act, payload| {
            log_cb.borrow_mut().push((act, payload));
        });
        let root = el_col();
        with_ui(|ui| {
            ui.set_w_px(root, 960.0);
            ui.set_h_px(root, 800.0);
            ui.root = Some(root);
        });
        mount_workflow(root, &res, &handler);
        with_ui(|ui| compute_layout(ui, 1024.0, 800.0, &ApproxTextMeasurer));

        // 1. Clicking Video must dispatch `__link` with `{ "href": "https://example.com/clip.mp4" }`
        let vid_cb = with_ui(|ui| {
            ui.nodes
                .values()
                .find(|n| matches!(n.kind, NodeKind::Stack) && n.on_press.is_some())
                .and_then(|n| n.on_press.clone())
        })
        .expect("DisplayType::Video must be clickable");
        vid_cb();

        // 2. Clicking SelectFromList option must merge `on_change_action[1]` extra args (`scope: "playoffs"`)
        let opt_cb = with_ui(|ui| {
            let txt_id = ui
                .nodes
                .iter()
                .find_map(|(id, n)| matches!(&n.kind, NodeKind::Text(s) if s == "Rangers").then_some(id))
                .expect("Rangers option missing");
            let p = ui.nodes[txt_id].parent.expect("option parent missing");
            ui.nodes[p].on_press.clone()
        })
        .expect("SelectFromList option must be clickable");
        opt_cb();

        // 3. VisualDisplay::Modal must have a working `on_dismiss` handler
        let dismiss_cb = with_ui(|ui| {
            ui.nodes.values().find_map(|n| match &n.kind {
                NodeKind::Overlay { on_dismiss: Some(cb) } => Some(cb.clone()),
                _ => None,
            })
        })
        .expect("VisualDisplay::Modal overlay must wire on_dismiss");
        dismiss_cb();
        let still_has_modal_txt = with_ui(|ui| {
            ui.nodes
                .values()
                .any(|n| matches!(&n.kind, NodeKind::Text(s) if s == "Audit Modal Content"))
        });
        assert!(!still_has_modal_txt, "Dismissing VisualDisplay::Modal must clear modal content");

        let events = log.borrow();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].0, "__link");
        assert_eq!(events[0].1.get("href").and_then(|v| v.as_str()), Some("https://example.com/clip.mp4"));
        assert_eq!(events[1].0, "pick_team");
        assert_eq!(events[1].1.get("team").and_then(|v| v.as_str()), Some("nyr"));
        assert_eq!(events[1].1.get("scope").and_then(|v| v.as_str()), Some("playoffs"));
    }

    #[test]
    fn table_content_aware_columns_never_overlap_empty_header_labels_or_numeric_ranks() {
        reset_runtime();
        reset_ui();
        let res: WorkflowResource = serde_json::from_str(r#"{
            "instance_id": "wf-table-overlap-test",
            "definition_id": "wf-table-overlap-test",
            "state": "active",
            "waiting": false,
            "inputs": {
                "th_numbers": [
                    { "label": "Goals per game", "value": "4.15", "rank_of": "1st of 32" },
                    { "label": "Goals against per game", "value": "2.85", "rank_of": "10th of 32" },
                    { "label": "Power play", "value": "22.3%", "rank_of": "14th of 32" },
                    { "label": "Shots against per game", "value": "25.8", "rank_of": "10th of 32" }
                ],
                "standings": [
                    { "rank": "1", "logo": "https://example.com/njd.png", "abbrev": "NJD", "team": "New Jersey Devils", "gp": "33", "w": "25", "l": "8", "otl": "0", "pts": "50", "diff": "+32", "l10": "10-0-0", "streak": "W10" }
                ]
            },
            "visuals": [
                {
                    "display": {
                        "Page": {
                            "content": [
                                {
                                    "type": {
                                        "Table": {
                                            "items_key": "th_numbers",
                                            "as": "r",
                                            "headers": [
                                                { "label": "", "key": "label", "numeric": false },
                                                { "label": "Team", "key": "value", "numeric": true },
                                                { "label": "League rank", "key": "rank_of", "numeric": true }
                                            ],
                                            "row": [
                                                { "type": { "Typography": { "text": "{r.label}", "role": "Body" } } },
                                                { "type": { "Typography": { "text": "{r.value}", "role": "Subheading" } } },
                                                { "type": { "Typography": { "text": "{r.rank_of}", "role": "Body" } } }
                                            ]
                                        }
                                    }
                                },
                                {
                                    "type": {
                                        "Table": {
                                            "items_key": "standings",
                                            "as": "r",
                                            "headers": [
                                                { "label": "", "key": "rank", "width": "2rem", "numeric": true },
                                                { "label": "Team", "key": "abbrev", "numeric": false },
                                                { "label": "Name", "key": "team", "numeric": false },
                                                { "label": "GP", "key": "gp", "numeric": true },
                                                { "label": "W", "key": "w", "numeric": true },
                                                { "label": "L", "key": "l", "numeric": true },
                                                { "label": "OT", "key": "otl", "numeric": true },
                                                { "label": "PTS", "key": "pts", "numeric": true },
                                                { "label": "Diff", "key": "diff", "numeric": true },
                                                { "label": "L10", "key": "l10", "numeric": true },
                                                { "label": "Strk", "key": "streak", "numeric": true }
                                            ],
                                            "row": [
                                                { "type": { "Typography": { "text": "{r.rank}", "role": "Body" } } },
                                                { "type": { "Stack": { "direction": "Row", "gap": "Tight", "content": [
                                                    { "type": { "Media": { "src": "{r.logo}", "alt": "{r.abbrev}", "size": "Small" } } },
                                                    { "type": { "Typography": { "text": "{r.abbrev}", "role": "Subheading" } } }
                                                ] } } },
                                                { "type": { "Typography": { "text": "{r.team}", "role": "Body" } } },
                                                { "type": { "Typography": { "text": "{r.gp}", "role": "Body" } } },
                                                { "type": { "Typography": { "text": "{r.w}", "role": "Body" } } },
                                                { "type": { "Typography": { "text": "{r.l}", "role": "Body" } } },
                                                { "type": { "Typography": { "text": "{r.otl}", "role": "Body" } } },
                                                { "type": { "Typography": { "text": "{r.pts}", "role": "Subheading" } } },
                                                { "type": { "Typography": { "text": "{r.diff}", "role": "Body" } } },
                                                { "type": { "Typography": { "text": "{r.l10}", "role": "Body" } } },
                                                { "type": { "Typography": { "text": "{r.streak}", "role": "Body" } } }
                                            ]
                                        }
                                    }
                                }
                            ]
                        }
                    }
                }
            ]
        }"#)
        .expect("workflow must deserialize");

        let handler: WorkflowActionHandler = Rc::new(|_, _| {});
        let root = el_col();
        with_ui(|ui| {
            ui.set_w_px(root, 720.0);
            ui.set_h_px(root, 900.0);
            ui.root = Some(root);
        });
        mount_workflow(root, &res, &handler);
        with_ui(|ui| compute_layout(ui, 720.0, 900.0, &ApproxTextMeasurer));

        let find_rect = |needle: &str| -> (f32, f32, f32, f32) {
            with_ui(|ui| {
                ui.nodes
                    .values()
                    .find(|n| matches!(&n.kind, NodeKind::Text(s) if s == needle))
                    .map(|n| (n.rect.x, n.rect.y, n.rect.w, n.rect.h))
                    .unwrap_or_else(|| panic!("text `{needle}` missing from table"))
            })
        };

        // 1. Team numbers: "Goals against per game", "2.85", "10th of 32" on the same row must NOT overlap,
        // and the rightmost column must sit near the right edge of the 720px container (not crammed left).
        let (lbl_x, lbl_y, lbl_w, _) = find_rect("Goals against per game");
        let (val_x, val_y, val_w, _) = find_rect("2.85");
        let (rk_x, rk_y, rk_w, _) = find_rect("10th of 32");
        assert!((lbl_y - val_y).abs() < 4.0 && (val_y - rk_y).abs() < 4.0, "cells must share a row");
        assert!(
            lbl_x + lbl_w + 8.0 <= val_x,
            "label ({lbl_x}..{}) must not overlap value ({val_x}..{})",
            lbl_x + lbl_w,
            val_x + val_w
        );
        assert!(
            val_x + val_w + 8.0 <= rk_x,
            "value ({val_x}..{}) must not overlap rank ({rk_x}..{})",
            val_x + val_w,
            rk_x + rk_w
        );
        assert!(
            rk_x + rk_w > 600.0,
            "rightmost column should sit near the right edge of the 720px table, got right={}",
            rk_x + rk_w
        );

        // 2. Headers "TEAM" and "LEAGUE RANK" must not overlap either.
        let (th_team_x, _, th_team_w, _) = find_rect("TEAM");
        let (th_rk_x, _, th_rk_w, _) = find_rect("LEAGUE RANK");
        assert!(
            th_team_x + th_team_w + 8.0 <= th_rk_x,
            "header TEAM ({th_team_x}..{}) overlaps LEAGUE RANK ({th_rk_x}..{})",
            th_team_x + th_team_w,
            th_rk_x + th_rk_w
        );

        // 3. NHL Standings 11-column row: "NJD", "New Jersey Devils", "33", ..., "W10" must not overlap!
        let (abbrev_x, _, abbrev_w, _) = find_rect("NJD");
        let (name_x, _, name_w, _) = find_rect("New Jersey Devils");
        let (gp_x, _, _, _) = find_rect("33");
        let (strk_x, _, strk_w, _) = find_rect("W10");
        assert!(
            abbrev_x + abbrev_w <= name_x + 1.0,
            "NJD ({abbrev_x}..{}) overlaps New Jersey Devils ({name_x}..{})",
            abbrev_x + abbrev_w,
            name_x + name_w
        );
        assert!(
            name_x + name_w <= gp_x + 1.0,
            "New Jersey Devils ({name_x}..{}) overlaps GP ({gp_x})",
            name_x + name_w
        );
        assert!(
            strk_x + strk_w > 640.0,
            "standings rightmost Strk column should reach right edge, got {}",
            strk_x + strk_w
        );
    }
}
