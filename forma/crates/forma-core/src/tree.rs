use crate::layout::Rect;
use crate::reactive::{
    create_effect, create_scope, dispose_scope, on_cleanup, with_scope, ScopeId, Signal,
};
use crate::style::{ComputedStyle, StyleSheet};
use slotmap::{new_key_type, SlotMap};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

new_key_type! {
    pub struct NodeId;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorIcon {
    Default,
    Pointer,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerEventKind {
    Down,
    Move,
    Up,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyAction {
    Text(String),
    Backspace,
    WordBackspace,
    Delete,
    Left,
    Right,
    WordLeft,
    WordRight,
    SelectLeft,
    SelectRight,
    SelectAll,
    Copy,
    Cut,
    Paste(String),
    Home,
    End,
    Enter,
    ShiftEnter,
    Escape,
    Tab,
    Up,
    Down,
    GlobalKey(String),
}

#[derive(Clone)]
pub struct InputState {
    pub value: String,
    pub placeholder: String,
    pub caret: usize, // char index
    pub selection_anchor: Option<usize>,
    pub bound: Option<Signal<String>>,
    pub on_submit: Option<Rc<dyn Fn()>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PopoverSide {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
    Cursor,
}

#[derive(Clone)]
pub enum NodeKind {
    Col,
    Row,
    Stack,
    /// Scrollable vertical container with clipping and scrollbar.
    Scroll {
        scroll_y: f32,
        content_h: f32,
        pin_bottom: bool,
        stick_to_bottom: bool,
    },
    /// Top-layer portal overlay (Modals, Dialogs).
    /// Renders above the main tree in insertion order and blocks pointer pass-through.
    Overlay {
        on_dismiss: Option<Rc<dyn Fn()>>,
    },
    /// Top-layer floating popover anchored to its parent element's rect.
    /// Automatically flips on viewport collision and clamps inside viewport; clicking outside or pressing Escape calls `on_dismiss`.
    Popover {
        side: PopoverSide,
        on_dismiss: Option<Rc<dyn Fn()>>,
        cursor_pos: Option<(f32, f32)>,
    },
    Text(String),
    Icon(String),
    Image(String),
    /// Dynamic GPU RGBA texture surface (video frames, charts, interactive 60fps games).
    Canvas {
        key: String,
        width: u32,
        height: u32,
    },
    Button(String),
    Input(InputState),
    /// Transparent anchor used for `if` / `for` / component `slot` subtrees.
    Slot,
}

pub struct UiNode {
    pub kind: NodeKind,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub classes: Vec<&'static str>,
    pub variants: Vec<&'static str>,
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
    pub on_press: Option<Rc<dyn Fn()>>,
    pub on_context_menu: Option<Rc<dyn Fn()>>,
    pub on_pointer: Option<Rc<dyn Fn(PointerEventKind, f32, f32)>>,
    pub on_hover: Option<Rc<dyn Fn(bool)>>,
    pub style: ComputedStyle,
    pub w_pct_override: Option<f32>,
    pub w_px_override: Option<f32>,
    pub h_pct_override: Option<f32>,
    pub h_px_override: Option<f32>,
    pub pad_override: Option<crate::style::Edges>,
    pub translate_x: f32,
    pub translate_y: f32,
    pub scale_y: f32,
    pub flap_hinge: bool,
    pub opacity_override: Option<f32>,
    pub accent_override: Option<(crate::style::Color, crate::style::Color)>,
    pub rect: Rect,
    pub intrinsic_w: f32,
    pub intrinsic_h: f32,
    pub last_measure_hint: f32,
    pub wrapped_lines: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Particle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub size_w: f32,
    pub size_h: f32,
    pub rot: f32,
    pub vrot: f32,
    pub gravity: f32,
    pub drag: f32,
    pub color: crate::style::Color,
    pub age: f32,
    pub life: f32,
    pub round: bool,
}

pub struct UiTree {
    pub nodes: SlotMap<NodeId, UiNode>,
    pub root: Option<NodeId>,
    pub overlays: Vec<NodeId>,
    pub particles: Vec<Particle>,
    pub reduced_motion: bool,
    pub active_channel_accent: Option<(crate::style::Color, crate::style::Color)>,
    pub sheet: StyleSheet,
    pub rule_index: HashMap<&'static str, usize>,
    pub dirty: bool,
    /// Set when purely visual properties (`translate_x`, `translate_y`, `opacity`) change
    /// without altering node geometry — skips full `compute_layout()`!
    pub paint_dirty: bool,
    pub hovered_node: Option<NodeId>,
    pub hovered_chain: Vec<NodeId>,
    pub pending_hover_cbs: Vec<(Rc<dyn Fn(bool)>, bool)>,
    pub pressed_node: Option<NodeId>,
    pub pressed_removed_at: Option<(f32, f32)>,
    pub focused_node: Option<NodeId>,
    pub pointer_capture: Option<NodeId>,
    pub drag_translate_node: Option<NodeId>,
    pub drag_shift_nodes: Vec<NodeId>,
    pub last_pointer: (f32, f32),
    pub last_context_menu_pos: Option<(f32, f32)>,
    pub dragging_scroll: Option<(NodeId, f32, f32)>,
    pub dragging_input: Option<NodeId>,
    pub last_input_click: Option<(NodeId, std::time::Instant, f32, f32, u8)>,
    pub scroll_activity: HashMap<NodeId, std::time::Instant>,
    pub global_key_handler: Option<Rc<dyn Fn(&str) -> bool>>,
    pub scoped_key_handler: Option<Rc<dyn Fn(&str) -> bool>>,
    pub composer_key_handler: Option<Rc<dyn Fn(&str) -> bool>>,
    pub key_capture_handler: Option<Rc<dyn Fn(&str) -> bool>>,
}

impl UiTree {
    pub fn new() -> Self {
        Self {
            nodes: SlotMap::with_key(),
            root: None,
            overlays: Vec::new(),
            particles: Vec::new(),
            reduced_motion: false,
            active_channel_accent: None,
            sheet: StyleSheet::default(),
            rule_index: HashMap::new(),
            dirty: true,
            paint_dirty: false,
            hovered_node: None,
            hovered_chain: Vec::new(),
            pending_hover_cbs: Vec::new(),
            pressed_node: None,
            pressed_removed_at: None,
            focused_node: None,
            pointer_capture: None,
            drag_translate_node: None,
            drag_shift_nodes: Vec::new(),
            last_pointer: (0.0, 0.0),
            last_context_menu_pos: None,
            dragging_scroll: None,
            dragging_input: None,
            last_input_click: None,
            scroll_activity: HashMap::new(),
            global_key_handler: None,
            scoped_key_handler: None,
            composer_key_handler: None,
            key_capture_handler: None,
        }
    }

    pub fn spawn_confetti(&mut self, viewport_w: f32, viewport_h: f32) {
        if self.reduced_motion {
            return;
        }
        let palette = [
            crate::style::Color::rgb(0x39, 0xff, 0x14),
            crate::style::Color::rgb(0x38, 0xbd, 0xf8),
            crate::style::Color::rgb(0xf4, 0x72, 0xb6),
            crate::style::Color::rgb(0xfa, 0xcc, 0x15),
            crate::style::Color::rgb(0xfb, 0x92, 0x3c),
            crate::style::Color::rgb(0xa7, 0x8b, 0xfa),
        ];
        let count = 160usize;
        let seed_base = self.particles.len() as f32 + 1.0;
        for i in 0..count {
            let h = |salt: f32| {
                let v = ((i as f32 + seed_base) * 12.9898 + salt * 78.233).sin() * 43758.5453;
                v - v.floor()
            };
            let from_left = i % 2 == 0;
            let origin_x = if from_left {
                viewport_w * 0.18
            } else {
                viewport_w * 0.82
            };
            let origin_y = viewport_h * 0.78;
            let angle = if from_left {
                -std::f32::consts::FRAC_PI_2 + 0.25 + (h(1.0) - 0.5) * 0.75
            } else {
                -std::f32::consts::FRAC_PI_2 - 0.25 + (h(1.0) - 0.5) * 0.75
            };
            let speed = 520.0 + h(2.0) * 560.0;
            self.particles.push(Particle {
                x: origin_x + (h(3.0) - 0.5) * 30.0,
                y: origin_y,
                vx: angle.cos() * speed,
                vy: angle.sin() * speed,
                size_w: 6.0 + h(4.0) * 5.0,
                size_h: 9.0 + h(5.0) * 7.0,
                rot: h(6.0) * std::f32::consts::TAU,
                vrot: (h(7.0) - 0.5) * 14.0,
                gravity: 880.0,
                drag: 1.4,
                color: palette[i % palette.len()],
                age: 0.0,
                life: 2.2 + h(8.0) * 1.4,
                round: false,
            });
        }
    }

    pub fn spawn_fireworks(&mut self, viewport_w: f32, viewport_h: f32) {
        if self.reduced_motion {
            return;
        }
        let centers = [
            (viewport_w * 0.30, viewport_h * 0.30, crate::style::Color::rgb(0x39, 0xff, 0x14)),
            (viewport_w * 0.68, viewport_h * 0.25, crate::style::Color::rgb(0x38, 0xbd, 0xf8)),
            (viewport_w * 0.50, viewport_h * 0.42, crate::style::Color::rgb(0xf4, 0x72, 0xb6)),
        ];
        for (b_idx, &(cx, cy, base_col)) in centers.iter().enumerate() {
            let count = 70usize;
            for i in 0..count {
                let h = |salt: f32| {
                    let v = ((i + b_idx * 97) as f32 * 12.9898 + salt * 78.233).sin() * 43758.5453;
                    v - v.floor()
                };
                let angle = (i as f32 / count as f32) * std::f32::consts::TAU + (h(1.0) - 0.5) * 0.15;
                let speed = 110.0 + h(2.0) * 290.0;
                let col = if i % 5 == 0 {
                    crate::style::Color::rgb(0xfa, 0xcc, 0x15)
                } else {
                    base_col
                };
                self.particles.push(Particle {
                    x: cx,
                    y: cy,
                    vx: angle.cos() * speed,
                    vy: angle.sin() * speed,
                    size_w: 4.5 + h(3.0) * 3.5,
                    size_h: 4.5 + h(3.0) * 3.5,
                    rot: 0.0,
                    vrot: 0.0,
                    gravity: 240.0,
                    drag: 2.2,
                    color: col,
                    age: -(b_idx as f32) * 0.18,
                    life: 1.3 + h(4.0) * 0.7,
                    round: true,
                });
            }
        }
    }

    pub fn step_particles(&mut self, dt: f32) -> bool {
        if self.particles.is_empty() {
            return false;
        }
        let dt = dt.min(0.05);
        for p in &mut self.particles {
            p.age += dt;
            if p.age < 0.0 {
                continue;
            }
            let damp = (-p.drag * dt).exp();
            p.vx *= damp;
            p.vy = p.vy * damp + p.gravity * dt;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.rot += p.vrot * dt;
        }
        self.particles.retain(|p| p.age < p.life);
        !self.particles.is_empty()
    }

    pub fn has_rule(&self, class: &'static str) -> bool {
        self.rule_index.contains_key(class)
    }

    pub fn register_sheet(&mut self, sheet: StyleSheet) {
        let mut added = false;
        for rule in sheet.rules {
            if !self.rule_index.contains_key(rule.class) {
                let idx = self.sheet.rules.len();
                self.rule_index.insert(rule.class, idx);
                self.sheet.rules.push(rule);
                added = true;
            }
        }
        if added {
            self.dirty = true;
        }
    }

    pub fn create_node(&mut self, kind: NodeKind) -> NodeId {
        let is_overlay = matches!(kind, NodeKind::Overlay { .. } | NodeKind::Popover { .. });
        self.dirty = true;
        let id = self.nodes.insert(UiNode {
            kind,
            parent: None,
            children: Vec::new(),
            classes: Vec::new(),
            variants: Vec::new(),
            hovered: false,
            pressed: false,
            focused: false,
            on_press: None,
            on_context_menu: None,
            on_pointer: None,
            on_hover: None,
            style: ComputedStyle::default(),
            w_pct_override: None,
            w_px_override: None,
            h_pct_override: None,
            h_px_override: None,
            pad_override: None,
            translate_x: 0.0,
            translate_y: 0.0,
            scale_y: 1.0,
            flap_hinge: false,
            opacity_override: None,
            accent_override: None,
            rect: Rect::default(),
            intrinsic_w: 0.0,
            intrinsic_h: 0.0,
            last_measure_hint: -1.0,
            wrapped_lines: Vec::new(),
        });
        if is_overlay {
            self.overlays.push(id);
        }
        id
    }

    pub fn create_col(&mut self) -> NodeId {
        self.create_node(NodeKind::Col)
    }

    pub fn create_row(&mut self) -> NodeId {
        self.create_node(NodeKind::Row)
    }

    pub fn create_text(&mut self, s: impl Into<String>) -> NodeId {
        self.create_node(NodeKind::Text(s.into()))
    }

    pub fn create_button(&mut self, s: impl Into<String>) -> NodeId {
        self.create_node(NodeKind::Button(s.into()))
    }

    pub fn create_input(&mut self) -> NodeId {
        self.create_node(NodeKind::Input(InputState {
            value: String::new(),
            placeholder: String::new(),
            caret: 0,
            selection_anchor: None,
            bound: None,
            on_submit: None,
        }))
    }

    pub fn append_child(&mut self, parent: NodeId, child: NodeId) {
        debug_assert!(
            self.nodes.contains_key(child),
            "append_child called with removed/dangling child NodeId (use detach_children instead of clear_children to keep children alive)"
        );
        if !self.nodes.contains_key(child) || !self.nodes.contains_key(parent) {
            return;
        }
        if let Some(c) = self.nodes.get_mut(child) {
            c.parent = Some(parent);
        }
        if let Some(p) = self.nodes.get_mut(parent) {
            p.children.push(child);
        }
        self.dirty = true;
    }

    /// Detach all direct children of `parent` WITHOUT removing them from `self.nodes`.
    /// Use this instead of `clear_children` when re-attaching persistent child nodes.
    pub fn detach_children(&mut self, parent: NodeId) {
        let children = if let Some(p) = self.nodes.get_mut(parent) {
            std::mem::take(&mut p.children)
        } else {
            return;
        };
        for c in children {
            if let Some(node) = self.nodes.get_mut(c) {
                node.parent = None;
            }
        }
        self.dirty = true;
    }

    /// Reset a `Scroll` node's vertical scroll offset back to top.
    pub fn reset_scroll(&mut self, id: NodeId) {
        if let Some(n) = self.nodes.get_mut(id) {
            if let NodeKind::Scroll { scroll_y, .. } = &mut n.kind {
                if *scroll_y != 0.0 {
                    *scroll_y = 0.0;
                    self.dirty = true;
                }
            }
        }
    }

    pub fn clear_children(&mut self, parent: NodeId) {
        let children = if let Some(p) = self.nodes.get_mut(parent) {
            std::mem::take(&mut p.children)
        } else {
            return;
        };
        for c in children {
            self.remove_subtree(c);
        }
        self.dirty = true;
    }

    pub fn remove_subtree(&mut self, id: NodeId) {
        if self.hovered_node == Some(id) {
            self.hovered_node = None;
        }
        self.hovered_chain.retain(|&h| h != id);
        if self.pressed_node == Some(id) {
            self.pressed_node = None;
            self.pressed_removed_at = Some(self.last_pointer);
        }
        if self.focused_node == Some(id) {
            self.focused_node = None;
        }
        if self.pointer_capture == Some(id) {
            self.pointer_capture = None;
        }
        if self.dragging_input == Some(id) {
            self.dragging_input = None;
        }
        if self.drag_translate_node == Some(id) {
            self.drag_translate_node = None;
        }
        self.drag_shift_nodes.retain(|&nid| nid != id);
        self.scroll_activity.remove(&id);
        self.overlays.retain(|&o| o != id);
        if let Some(node) = self.nodes.remove(id) {
            for child in node.children {
                self.remove_subtree(child);
            }
        }
        self.dirty = true;
    }

    pub fn add_class(&mut self, id: NodeId, cls: &'static str) {
        if let Some(n) = self.nodes.get_mut(id) {
            if !n.classes.contains(&cls) {
                n.classes.push(cls);
                self.dirty = true;
            }
        }
    }

    pub fn toggle_class(&mut self, id: NodeId, cls: &'static str, active: bool) {
        if let Some(n) = self.nodes.get_mut(id) {
            let has = n.classes.contains(&cls);
            if active && !has {
                n.classes.push(cls);
                self.dirty = true;
            } else if !active && has {
                n.classes.retain(|&c| c != cls);
                self.dirty = true;
            }
        }
    }

    pub fn set_variant(&mut self, id: NodeId, name: &'static str, active: bool) {
        if let Some(n) = self.nodes.get_mut(id) {
            let has = n.variants.contains(&name);
            if active && !has {
                n.variants.push(name);
                self.dirty = true;
            } else if !active && has {
                n.variants.retain(|&v| v != name);
                self.dirty = true;
            }
        }
    }

    pub fn has_active_drag(&self) -> bool {
        self.pointer_capture.is_some()
            || self.drag_translate_node.is_some()
            || self.dragging_scroll.is_some()
    }

    pub fn set_translate_x(&mut self, id: NodeId, dx: f32) {
        if let Some(n) = self.nodes.get_mut(id) {
            if (n.translate_x - dx).abs() > 0.01 {
                n.translate_x = dx;
                self.paint_dirty = true;
            }
        }
    }

    pub fn set_translate_y(&mut self, id: NodeId, dy: f32) {
        if let Some(n) = self.nodes.get_mut(id) {
            if (n.translate_y - dy).abs() > 0.01 {
                n.translate_y = dy;
                self.paint_dirty = true;
            }
        }
    }

    pub fn set_scale_y(&mut self, id: NodeId, sy: f32) {
        if let Some(n) = self.nodes.get_mut(id) {
            let clamped = sy.clamp(0.02, 2.0);
            if (n.scale_y - clamped).abs() > 0.005 {
                n.scale_y = clamped;
                self.paint_dirty = true;
            }
        }
    }

    pub fn set_flap_hinge(&mut self, id: NodeId, on: bool) {
        if let Some(n) = self.nodes.get_mut(id) {
            if n.flap_hinge != on {
                n.flap_hinge = on;
                self.paint_dirty = true;
            }
        }
    }

    pub fn set_opacity(&mut self, id: NodeId, alpha: Option<f32>) {
        if let Some(n) = self.nodes.get_mut(id) {
            let clamped = alpha.map(|a| a.clamp(0.0, 1.0));
            let changed = match (n.opacity_override, clamped) {
                (Some(a), Some(b)) => (a - b).abs() > 0.005,
                (None, None) => false,
                _ => true,
            };
            if changed {
                n.opacity_override = clamped;
                self.paint_dirty = true;
            }
        }
    }

    pub fn set_text(&mut self, id: NodeId, text: String) {
        if let Some(n) = self.nodes.get_mut(id) {
            match &mut n.kind {
                NodeKind::Text(s) | NodeKind::Icon(s) | NodeKind::Image(s) | NodeKind::Button(s) => {
                    if *s != text {
                        *s = text;
                        self.dirty = true;
                    }
                }
                NodeKind::Input(st) => {
                    if st.value != text {
                        st.value = text;
                        let len = st.value.chars().count();
                        st.caret = st.caret.min(len);
                        self.dirty = true;
                    }
                }
                _ => {}
            }
        }
    }

    pub fn set_placeholder(&mut self, id: NodeId, placeholder: String) {
        if let Some(n) = self.nodes.get_mut(id) {
            if let NodeKind::Input(st) = &mut n.kind {
                st.placeholder = placeholder;
                self.dirty = true;
            }
        }
    }

    pub fn bind_input(&mut self, id: NodeId, sig: Signal<String>) {
        if let Some(n) = self.nodes.get_mut(id) {
            if let NodeKind::Input(st) = &mut n.kind {
                let Some(val) = sig.try_get() else {
                    return;
                };
                st.caret = val.chars().count();
                st.value = val;
                st.bound = Some(sig);
                self.dirty = true;
            }
        }
    }

    pub fn set_on_submit(&mut self, id: NodeId, cb: impl Fn() + 'static) {
        if let Some(n) = self.nodes.get_mut(id) {
            if let NodeKind::Input(st) = &mut n.kind {
                st.on_submit = Some(Rc::new(cb));
            }
        }
    }

    pub fn set_on_dismiss(&mut self, id: NodeId, cb: impl Fn() + 'static) {
        if let Some(n) = self.nodes.get_mut(id) {
            match &mut n.kind {
                NodeKind::Overlay { on_dismiss } | NodeKind::Popover { on_dismiss, .. } => {
                    *on_dismiss = Some(Rc::new(cb));
                }
                _ => {}
            }
        }
    }

    pub fn set_popover_side(&mut self, id: NodeId, side_str: &str) {
        let next = match side_str {
            "top" => PopoverSide::Top,
            "left" => PopoverSide::Left,
            "right" => PopoverSide::Right,
            "cursor" => PopoverSide::Cursor,
            _ => PopoverSide::Bottom,
        };
        if let Some(n) = self.nodes.get_mut(id) {
            if let NodeKind::Popover { side, .. } = &mut n.kind {
                if *side != next {
                    *side = next;
                    self.dirty = true;
                }
            }
        }
    }

    pub fn set_w_pct(&mut self, id: NodeId, pct: f32) {
        if let Some(n) = self.nodes.get_mut(id) {
            let clamped = pct.clamp(0.0, 100.0);
            if n.w_pct_override != Some(clamped) {
                n.w_pct_override = Some(clamped);
                self.dirty = true;
            }
        }
    }

    pub fn set_h_pct(&mut self, id: NodeId, pct: f32) {
        if let Some(n) = self.nodes.get_mut(id) {
            let clamped = pct.clamp(0.0, 100.0);
            if n.h_pct_override != Some(clamped) {
                n.h_pct_override = Some(clamped);
                self.dirty = true;
            }
        }
    }

    pub fn set_w_px(&mut self, id: NodeId, px: f32) {
        if let Some(n) = self.nodes.get_mut(id) {
            let clamped = px.max(0.0);
            if n.w_px_override != Some(clamped) {
                n.w_px_override = Some(clamped);
                self.dirty = true;
            }
        }
    }

    pub fn set_h_px(&mut self, id: NodeId, px: f32) {
        if let Some(n) = self.nodes.get_mut(id) {
            let clamped = px.max(0.0);
            if n.h_px_override != Some(clamped) {
                n.h_px_override = Some(clamped);
                self.dirty = true;
            }
        }
    }

    pub fn set_pad(&mut self, id: NodeId, pad: crate::style::Edges) {
        if let Some(n) = self.nodes.get_mut(id) {
            if n.pad_override != Some(pad) {
                n.pad_override = Some(pad);
                self.dirty = true;
            }
        }
    }

    /// Walk up past transparent `Slot` anchors to find the layout rect of a `Popover`'s anchor element.
    pub fn find_anchor_rect(&self, mut id: NodeId) -> Option<Rect> {
        while let Some(n) = self.nodes.get(id) {
            let p = n.parent?;
            let pn = self.nodes.get(p)?;
            if !matches!(pn.kind, NodeKind::Slot) {
                return Some(pn.rect);
            }
            id = p;
        }
        None
    }

    pub fn set_pin_bottom(&mut self, id: NodeId, pin: bool) {
        if let Some(n) = self.nodes.get_mut(id) {
            if let NodeKind::Scroll {
                pin_bottom,
                stick_to_bottom,
                ..
            } = &mut n.kind
            {
                *pin_bottom = pin;
                *stick_to_bottom = pin;
                self.dirty = true;
            }
        }
    }

    pub fn set_on_press(&mut self, id: NodeId, cb: impl Fn() + 'static) {
        if let Some(n) = self.nodes.get_mut(id) {
            n.on_press = Some(Rc::new(cb));
        }
    }

    pub fn set_on_context_menu(&mut self, id: NodeId, cb: impl Fn() + 'static) {
        if let Some(n) = self.nodes.get_mut(id) {
            n.on_context_menu = Some(Rc::new(cb));
        }
    }

    pub fn mk_col(&mut self) -> NodeId {
        self.create_node(NodeKind::Col)
    }

    pub fn mk_row(&mut self) -> NodeId {
        self.create_node(NodeKind::Row)
    }

    pub fn mk_text(&mut self, s: impl Into<String>) -> NodeId {
        self.create_node(NodeKind::Text(s.into()))
    }

    pub fn mk_button(&mut self, s: impl Into<String>) -> NodeId {
        self.create_node(NodeKind::Button(s.into()))
    }

    pub fn mk_input(&mut self) -> NodeId {
        self.create_node(NodeKind::Input(InputState {
            value: String::new(),
            placeholder: String::new(),
            caret: 0,
            selection_anchor: None,
            bound: None,
            on_submit: None,
        }))
    }

    pub fn mk_scroll(&mut self) -> NodeId {
        self.create_node(NodeKind::Scroll {
            scroll_y: 0.0,
            content_h: 0.0,
            pin_bottom: false,
            stick_to_bottom: false,
        })
    }

    pub fn focus_first_input_in_main(&mut self) -> bool {
        if !self.overlays.is_empty() || crate::is_mobile_viewport() {
            return false;
        }
        let Some(root) = self.root else {
            return false;
        };
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let Some(n) = self.nodes.get(id) else {
                continue;
            };
            if matches!(n.kind, NodeKind::Overlay { .. } | NodeKind::Popover { .. }) {
                continue;
            }
            if matches!(n.kind, NodeKind::Input(_)) {
                self.set_focus(Some(id));
                return true;
            }
            for &c in n.children.iter().rev() {
                stack.push(c);
            }
        }
        false
    }

    pub fn set_focus(&mut self, target: Option<NodeId>) {
        if self.focused_node == target {
            return;
        }
        if let Some(old) = self.focused_node {
            if let Some(n) = self.nodes.get_mut(old) {
                n.focused = false;
            }
        }
        if let Some(new) = target {
            if let Some(n) = self.nodes.get_mut(new) {
                n.focused = true;
            }
        }
        self.focused_node = target;
        self.dirty = true;
    }

    pub fn set_accent_override(
        &mut self,
        id: NodeId,
        accent: Option<(crate::style::Color, crate::style::Color)>,
    ) {
        if let Some(n) = self.nodes.get_mut(id) {
            if n.accent_override != accent {
                n.accent_override = accent;
                self.dirty = true;
            }
        }
    }

    pub fn resolve_all_styles(&mut self) {
        if let Some(root) = self.root {
            self.resolve_subtree_styles(root, None, None, false);
        }
        let overlays = self.overlays.clone();
        for ov in overlays {
            self.resolve_subtree_styles(ov, None, None, false);
        }
    }

    fn node_is_accent_scope(&self, n: &UiNode) -> bool {
        n.classes.iter().any(|&c| {
            matches!(
                c,
                "WorkflowHost::pane" | "ChatPane::chat_shell" | "wf::overlay"
            ) || (matches!(c, "HubSection::row" | "HubSection::indicator")
                && n.variants.contains(&"active"))
        })
    }

    fn apply_node_accent(
        &self,
        n: &UiNode,
        style: &mut ComputedStyle,
        inherited_accent: Option<(crate::style::Color, crate::style::Color)>,
        on_primary_fill: bool,
    ) -> (Option<(crate::style::Color, crate::style::Color)>, bool) {
        let node_accent = n.accent_override.or(inherited_accent).or_else(|| {
            let chan_acc = self.active_channel_accent?;
            if self.node_is_accent_scope(n) {
                Some(chan_acc)
            } else {
                None
            }
        });
        let mut next_on_primary = on_primary_fill;
        if let Some((acc_primary, acc_fg)) = node_accent {
            let own_bg_is_primary = crate::style::is_default_primary_rgb(style.bg);
            if own_bg_is_primary {
                style.bg = crate::style::remap_primary_color(style.bg, acc_primary);
                next_on_primary = true;
            } else if style.bg.a >= 200 {
                next_on_primary = false;
            }
            style.border_color =
                crate::style::remap_primary_color(style.border_color, acc_primary);
            style.glow_color = crate::style::remap_primary_color(style.glow_color, acc_primary);
            if crate::style::is_default_primary_rgb(style.color) {
                style.color = crate::style::remap_primary_color(style.color, acc_primary);
            } else if next_on_primary && crate::style::is_default_primary_fg_rgb(style.color) {
                style.color =
                    crate::style::Color::rgba(acc_fg.r, acc_fg.g, acc_fg.b, style.color.a);
            }
        }
        (node_accent, next_on_primary)
    }

    fn inherited_accent_for_parent(
        &self,
        parent: Option<NodeId>,
    ) -> (Option<(crate::style::Color, crate::style::Color)>, bool) {
        let mut chain = Vec::new();
        let mut cur = parent;
        while let Some(pid) = cur {
            chain.push(pid);
            cur = self.nodes.get(pid).and_then(|n| n.parent);
        }
        let mut acc = None;
        let mut on_primary = false;
        for pid in chain.into_iter().rev() {
            if let Some(pn) = self.nodes.get(pid) {
                acc = pn.accent_override.or(acc).or_else(|| {
                    let chan_acc = self.active_channel_accent?;
                    if self.node_is_accent_scope(pn) {
                        Some(chan_acc)
                    } else {
                        None
                    }
                });
                if let Some((acc_primary, _)) = acc {
                    if pn.style.bg.a > 0
                        && pn.style.bg.r == acc_primary.r
                        && pn.style.bg.g == acc_primary.g
                        && pn.style.bg.b == acc_primary.b
                    {
                        on_primary = true;
                    } else if pn.style.bg.a >= 200 {
                        on_primary = false;
                    }
                }
            }
        }
        (acc, on_primary)
    }

    fn resolve_subtree_styles(
        &mut self,
        id: NodeId,
        parent_style: Option<ComputedStyle>,
        inherited_accent: Option<(crate::style::Color, crate::style::Color)>,
        on_primary_fill: bool,
    ) {
        let (style, children, active_accent, child_on_primary) = {
            let Some(n) = self.nodes.get(id) else {
                return;
            };
            let mut style = self.sheet.resolve_indexed(
                &n.classes,
                &n.variants,
                n.hovered,
                n.pressed,
                n.focused,
                parent_style.as_ref(),
                Some(&self.rule_index),
            );
            if let Some(p) = n.w_pct_override {
                style.w = crate::style::Size::Pct(p);
            }
            if let Some(px) = n.w_px_override {
                style.w = crate::style::Size::Px(px);
            }
            if let Some(p) = n.h_pct_override {
                style.h = crate::style::Size::Pct(p);
            }
            if let Some(px) = n.h_px_override {
                style.h = crate::style::Size::Px(px);
            }
            if let Some(pad) = n.pad_override {
                style.pad = pad;
            }

            let (node_accent, next_on_primary) =
                self.apply_node_accent(n, &mut style, inherited_accent, on_primary_fill);

            (style, n.children.clone(), node_accent, next_on_primary)
        };
        if let Some(n) = self.nodes.get_mut(id) {
            n.style = style;
        }
        for child in children {
            self.resolve_subtree_styles(child, Some(style), active_accent, child_on_primary);
        }
    }

    fn node_has_group_hover_rule(&self, id: NodeId) -> bool {
        let Some(n) = self.nodes.get(id) else {
            return false;
        };
        n.classes.iter().any(|cls| {
            self.rule_index
                .get(cls)
                .and_then(|&idx| self.sheet.rules.get(idx))
                .is_some_and(|r| r.variants.iter().any(|v| v.name == "group_hover"))
        })
    }

    fn ancestor_is_hovered(&self, id: NodeId) -> bool {
        let mut cur = self.nodes.get(id).and_then(|n| n.parent);
        let mut hops = 0;
        while let Some(pid) = cur {
            if hops >= 5 {
                break;
            }
            if let Some(pn) = self.nodes.get(pid) {
                if pn.hovered {
                    return true;
                }
                // Never leak hover state from underneath a Popover/Overlay into its floating card
                if matches!(pn.kind, NodeKind::Overlay { .. } | NodeKind::Popover { .. }) {
                    return false;
                }
                cur = pn.parent;
            } else {
                break;
            }
            hops += 1;
        }
        false
    }

    fn refresh_group_hover_descendants(&mut self, root: NodeId) {
        let mut stack = self
            .nodes
            .get(root)
            .map(|n| n.children.clone())
            .unwrap_or_default();
        while let Some(cid) = stack.pop() {
            if self.node_has_group_hover_rule(cid) {
                let gh = self.ancestor_is_hovered(cid);
                if let Some(n) = self.nodes.get_mut(cid) {
                    if gh {
                        if !n.variants.contains(&"group_hover") {
                            n.variants.push("group_hover");
                        }
                    } else {
                        n.variants.retain(|&v| v != "group_hover");
                    }
                }
                if self.refresh_node_style_fast(cid) {
                    self.dirty = true;
                }
            }
            if let Some(n) = self.nodes.get(cid) {
                if !matches!(n.kind, NodeKind::Overlay { .. } | NodeKind::Popover { .. })
                    && !n.children.is_empty()
                {
                    stack.extend_from_slice(&n.children);
                }
            }
        }
    }

    /// Re-resolve styles for a single node (and its subtree if inherited text styles changed).
    /// Returns `true` if any layout-affecting style property changed.
    fn refresh_node_style_fast(&mut self, id: NodeId) -> bool {
        let parent_style = self
            .nodes
            .get(id)
            .and_then(|n| n.parent)
            .and_then(|p| self.nodes.get(p))
            .map(|pn| pn.style);
        let (old_style, new_style, node_acc, next_on_prim) = {
            let Some(n) = self.nodes.get(id) else {
                return false;
            };
            let mut s = self.sheet.resolve_indexed(
                &n.classes,
                &n.variants,
                n.hovered,
                n.pressed,
                n.focused,
                parent_style.as_ref(),
                Some(&self.rule_index),
            );
            if let Some(p) = n.w_pct_override {
                s.w = crate::style::Size::Pct(p);
            }
            if let Some(px) = n.w_px_override {
                s.w = crate::style::Size::Px(px);
            }
            if let Some(p) = n.h_pct_override {
                s.h = crate::style::Size::Pct(p);
            }
            if let Some(px) = n.h_px_override {
                s.h = crate::style::Size::Px(px);
            }
            if let Some(pad) = n.pad_override {
                s.pad = pad;
            }
            let (inh_acc, inh_on_prim) = self.inherited_accent_for_parent(n.parent);
            let (node_acc, next_on_prim) = self.apply_node_accent(n, &mut s, inh_acc, inh_on_prim);
            (n.style, s, node_acc, next_on_prim)
        };
        if let Some(n) = self.nodes.get_mut(id) {
            n.style = new_style;
        }
        let inherited_changed = old_style.color != new_style.color
            || old_style.font_size != new_style.font_size
            || old_style.font_weight != new_style.font_weight
            || old_style.font_family != new_style.font_family
            || old_style.tracking != new_style.tracking;
        if inherited_changed {
            let children = self
                .nodes
                .get(id)
                .map(|n| n.children.clone())
                .unwrap_or_default();
            for c in children {
                self.resolve_subtree_styles(c, Some(new_style), node_acc, next_on_prim);
            }
        }
        !old_style.layout_eq(&new_style)
    }

    /// Fast O(subtree) vertical rect shift used during scroll — avoids full re-measure & re-layout!
    fn shift_children_y(&mut self, parent: NodeId, dy: f32) {
        let mut stack = match self.nodes.get(parent) {
            Some(n) if !n.children.is_empty() => n.children.clone(),
            _ => return,
        };
        while let Some(id) = stack.pop() {
            if let Some(n) = self.nodes.get_mut(id) {
                if matches!(n.kind, NodeKind::Overlay { .. } | NodeKind::Popover { .. }) {
                    continue;
                }
                if !matches!(n.kind, NodeKind::Slot) {
                    n.rect.y += dy;
                }
                if !n.children.is_empty() {
                    stack.extend_from_slice(&n.children);
                }
            }
        }
    }

    /// Hit test topmost overlay first (blocking clicks to background), then root tree.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<NodeId> {
        if let Some(&top_overlay) = self.overlays.last() {
            return self.hit_test_node(top_overlay, x, y, true);
        }
        let root = self.root?;
        self.hit_test_node(root, x, y, false)
    }

    fn hit_test_node(
        &self,
        id: NodeId,
        x: f32,
        y: f32,
        is_overlay_root: bool,
    ) -> Option<NodeId> {
        let node = self.nodes.get(id)?;
        // Never traverse into Overlay/Popover portals during normal root traversal; overlays are hit-tested separately.
        if !is_overlay_root
            && matches!(node.kind, NodeKind::Overlay { .. } | NodeKind::Popover { .. })
        {
            return None;
        }

        // Clip check for scroll containers
        if matches!(node.kind, NodeKind::Scroll { .. }) && !node.rect.contains(x, y) {
            return None;
        }

        for &child in node.children.iter().rev() {
            if let Some(hit) = self.hit_test_node(child, x, y, false) {
                return Some(hit);
            }
        }

        if matches!(node.kind, NodeKind::Slot) {
            return None;
        }

        // A Popover's own hit-test catches any click outside its floating content card (full viewport)
        if is_overlay_root && matches!(node.kind, NodeKind::Popover { .. }) {
            if node.rect.contains(x, y) {
                return Some(id);
            }
            // Click landed outside the anchored Popover card -> still return Popover id to dismiss!
            return Some(id);
        }

        if node.rect.contains(x, y) {
            let interactive = node.on_press.is_some()
                || node.on_pointer.is_some()
                || matches!(
                    node.kind,
                    NodeKind::Button(_)
                        | NodeKind::Input(_)
                        | NodeKind::Overlay { .. }
                        | NodeKind::Popover { .. }
                );
            if interactive {
                return Some(id);
            }
            // Non-interactive card/surface inside an overlay/popover blocks click-through to the
            // backdrop, EXCEPT when an interactive ancestor (e.g. a clickable switch track or
            // button row wrapping an opaque thumb/badge) sits inside the same overlay.
            if !is_overlay_root
                && node.style.bg.a > 0
                && self.is_descendant_of_overlay(id)
                && !self.has_interactive_ancestor_in_overlay(id)
            {
                return Some(id);
            }
        }
        None
    }

    fn is_descendant_of_overlay(&self, mut id: NodeId) -> bool {
        while let Some(n) = self.nodes.get(id) {
            if let Some(p) = n.parent {
                if let Some(pn) = self.nodes.get(p) {
                    if matches!(pn.kind, NodeKind::Overlay { .. } | NodeKind::Popover { .. }) {
                        return true;
                    }
                }
                id = p;
            } else {
                break;
            }
        }
        false
    }

    fn has_interactive_ancestor_in_overlay(&self, mut id: NodeId) -> bool {
        while let Some(n) = self.nodes.get(id) {
            if let Some(p) = n.parent {
                if let Some(pn) = self.nodes.get(p) {
                    if matches!(pn.kind, NodeKind::Overlay { .. } | NodeKind::Popover { .. }) {
                        return false;
                    }
                    if pn.on_press.is_some()
                        || pn.on_pointer.is_some()
                        || matches!(pn.kind, NodeKind::Button(_) | NodeKind::Input(_))
                    {
                        return true;
                    }
                }
                id = p;
            } else {
                break;
            }
        }
        false
    }

    /// Find the deepest `Scroll` container under `(x, y)` and apply vertical scroll delta.
    pub fn scroll_node_by(&mut self, scroll_id: NodeId, delta_y: f32) -> bool {
        let mut moved_delta = 0.0f32;
        if let Some(n) = self.nodes.get_mut(scroll_id) {
            if let NodeKind::Scroll {
                scroll_y,
                content_h,
                pin_bottom,
                stick_to_bottom,
            } = &mut n.kind
            {
                let max_scroll = (*content_h - n.rect.h).max(0.0);
                let prev = *scroll_y;
                *scroll_y = (*scroll_y - delta_y).clamp(0.0, max_scroll);
                if *stick_to_bottom && max_scroll > 0.0 {
                    *pin_bottom = (*scroll_y) >= max_scroll - 12.0;
                }
                let diff = prev - *scroll_y;
                if diff.abs() > 0.01 {
                    moved_delta = diff;
                }
            }
        }
        if moved_delta.abs() > 0.01 {
            self.scroll_activity.insert(scroll_id, std::time::Instant::now());
            self.shift_children_y(scroll_id, moved_delta);
            return true;
        }
        false
    }

    /// Scroll the enclosing `Scroll` container in the active overlay so the node carrying `variant`
    /// (e.g. `"selected"` in Ctrl+K command palette) sits flush at the bottom or top edge if clipped.
    pub fn scroll_overlay_variant_into_view(&mut self, variant: &str) -> bool {
        let Some(&ov) = self.overlays.last() else {
            return false;
        };
        let mut stack = vec![ov];
        let mut target = None;
        while let Some(id) = stack.pop() {
            let Some(n) = self.nodes.get(id) else { continue };
            if n.variants.iter().any(|&v| v == variant) && n.rect.h > 0.5 {
                target = Some(id);
                break;
            }
            for &c in n.children.iter().rev() {
                stack.push(c);
            }
        }
        let Some(target_id) = target else {
            return false;
        };
        let mut cur = self.nodes.get(target_id).and_then(|n| n.parent);
        let mut scroll_id = None;
        while let Some(pid) = cur {
            let Some(pn) = self.nodes.get(pid) else { break };
            if matches!(pn.kind, NodeKind::Scroll { .. }) {
                scroll_id = Some(pid);
                break;
            }
            cur = pn.parent;
        }
        let Some(sid) = scroll_id else {
            return false;
        };
        let item_rect = self.nodes[target_id].rect;
        let scroll_node = &self.nodes[sid];
        let view_top = scroll_node.rect.y + scroll_node.style.pad.top;
        let view_bot = scroll_node.rect.y + scroll_node.rect.h - scroll_node.style.pad.bottom;
        let item_top = item_rect.y;
        let item_bot = item_rect.y + item_rect.h;
        if item_bot > view_bot + 0.5 {
            return self.scroll_node_by(sid, -(item_bot - view_bot));
        }
        if item_top < view_top - 0.5 {
            return self.scroll_node_by(sid, view_top - item_top);
        }
        false
    }

    pub fn handle_scroll(&mut self, x: f32, y: f32, delta_y: f32) -> bool {
        let start = if let Some(&top) = self.overlays.last() {
            Some(top)
        } else {
            self.root
        };
        let Some(root) = start else {
            return false;
        };
        let mut cur = self.find_scroll_under(root, x, y, !self.overlays.is_empty());
        while let Some(scroll_id) = cur {
            if self.scroll_node_by(scroll_id, delta_y) {
                return true;
            }
            // Scroll chaining: if this inner scroll container has no room left in `delta_y`'s
            // direction, bubble up to the next enclosing Scroll ancestor!
            let mut next_parent = self.nodes.get(scroll_id).and_then(|n| n.parent);
            cur = None;
            while let Some(pid) = next_parent {
                let Some(pn) = self.nodes.get(pid) else { break };
                if matches!(pn.kind, NodeKind::Overlay { .. } | NodeKind::Popover { .. }) {
                    break;
                }
                if let NodeKind::Scroll { content_h, .. } = pn.kind {
                    if pn.rect.contains(x, y) && content_h > pn.rect.h + 1.0 {
                        cur = Some(pid);
                        break;
                    }
                }
                next_parent = pn.parent;
            }
        }
        false
    }

    fn find_scroll_under(
        &self,
        id: NodeId,
        x: f32,
        y: f32,
        is_overlay_root: bool,
    ) -> Option<NodeId> {
        let node = self.nodes.get(id)?;
        if !is_overlay_root
            && matches!(node.kind, NodeKind::Overlay { .. } | NodeKind::Popover { .. })
        {
            return None;
        }
        for &c in node.children.iter().rev() {
            if let Some(found) = self.find_scroll_under(c, x, y, false) {
                return Some(found);
            }
        }
        if let NodeKind::Scroll { content_h, .. } = node.kind {
            if node.rect.contains(x, y) && content_h > node.rect.h + 1.0 {
                return Some(id);
            }
        }
        None
    }

    /// Deepest visible node containing `(x, y)` (including non-interactive rows/cards) for CSS-like
    /// ancestor `:hover` propagation and right-click context menu dispatch.
    fn hit_test_hover(&self, x: f32, y: f32) -> Option<NodeId> {
        if x < 0.0 || y < 0.0 {
            return None;
        }
        if let Some(&top_overlay) = self.overlays.last() {
            return self.hit_test_hover_node(top_overlay, x, y, true);
        }
        let root = self.root?;
        self.hit_test_hover_node(root, x, y, false)
    }

    fn hit_test_hover_node(
        &self,
        id: NodeId,
        x: f32,
        y: f32,
        is_overlay_root: bool,
    ) -> Option<NodeId> {
        let node = self.nodes.get(id)?;
        if !is_overlay_root
            && matches!(node.kind, NodeKind::Overlay { .. } | NodeKind::Popover { .. })
        {
            return None;
        }
        if matches!(node.kind, NodeKind::Scroll { .. }) && !node.rect.contains(x, y) {
            return None;
        }
        for &child in node.children.iter().rev() {
            if let Some(hit) = self.hit_test_hover_node(child, x, y, false) {
                return Some(hit);
            }
        }
        if matches!(node.kind, NodeKind::Slot) {
            return None;
        }
        if node.rect.contains(x, y) {
            let wants_hover = node.on_press.is_some()
                || node.on_context_menu.is_some()
                || node.on_pointer.is_some()
                || matches!(
                    node.kind,
                    NodeKind::Button(_)
                        | NodeKind::Input(_)
                        | NodeKind::Scroll { .. }
                        | NodeKind::Overlay { .. }
                        | NodeKind::Popover { .. }
                )
                || node.classes.iter().any(|cls| {
                    self.rule_index
                        .get(cls)
                        .and_then(|&idx| self.sheet.rules.get(idx))
                        .is_some_and(|r| r.hover.is_some())
                });
            if wants_hover {
                return Some(id);
            }
        }
        None
    }

    pub fn handle_context_menu(&mut self, x: f32, y: f32) -> Option<Rc<dyn Fn()>> {
        self.last_pointer = (x, y);
        self.last_context_menu_pos = Some((x, y));
        let mut cur = self.hit_test_hover(x, y);
        while let Some(id) = cur {
            if let Some(n) = self.nodes.get(id) {
                if let Some(cb) = n.on_context_menu.clone() {
                    return Some(cb);
                }
                cur = n.parent;
            } else {
                break;
            }
        }
        None
    }

    /// Scroll the primary (widest) visible `Scroll` container in the active overlay or root tree.
    pub fn scroll_main_view_by(&mut self, delta_y: f32) -> bool {
        let start = self.overlays.last().copied().or(self.root);
        let Some(root) = start else {
            return false;
        };
        let is_ov = !self.overlays.is_empty();
        let mut best: Option<(NodeId, f32)> = None;
        let mut stack = vec![(root, is_ov)];
        while let Some((id, is_root_ov)) = stack.pop() {
            let Some(n) = self.nodes.get(id) else { continue };
            if !is_root_ov && matches!(n.kind, NodeKind::Overlay { .. } | NodeKind::Popover { .. }) {
                continue;
            }
            if let NodeKind::Scroll { content_h, .. } = n.kind {
                if content_h > n.rect.h + 1.0 && n.rect.w > 120.0 {
                    if best.is_none_or(|(_, bw)| n.rect.w > bw) {
                        best = Some((id, n.rect.w));
                    }
                }
            }
            for &c in &n.children {
                stack.push((c, false));
            }
        }
        if let Some((sid, _)) = best {
            return self.scroll_node_by(sid, delta_y);
        }
        false
    }

    pub fn cursor_for_hover(&self) -> CursorIcon {
        for &id in &self.hovered_chain {
            let Some(n) = self.nodes.get(id) else {
                continue;
            };
            match &n.kind {
                NodeKind::Input(_) => return CursorIcon::Text,
                NodeKind::Button(_) => return CursorIcon::Pointer,
                _ if n.on_press.is_some() || n.on_pointer.is_some() => return CursorIcon::Pointer,
                _ => {}
            }
        }
        CursorIcon::Default
    }

    pub fn set_on_pointer(
        &mut self,
        id: NodeId,
        f: impl Fn(PointerEventKind, f32, f32) + 'static,
    ) {
        if let Some(n) = self.nodes.get_mut(id) {
            n.on_pointer = Some(Rc::new(f));
        }
    }

    pub fn set_on_hover(&mut self, id: NodeId, f: impl Fn(bool) + 'static) {
        if let Some(n) = self.nodes.get_mut(id) {
            n.on_hover = Some(Rc::new(f));
        }
    }

    pub fn take_hover_callbacks(&mut self) -> Vec<(Rc<dyn Fn(bool)>, bool)> {
        std::mem::take(&mut self.pending_hover_cbs)
    }

    pub fn find_pointer_target(&self, start: NodeId) -> Option<NodeId> {
        let mut cur = Some(start);
        while let Some(id) = cur {
            if let Some(n) = self.nodes.get(id) {
                if n.on_pointer.is_some() {
                    return Some(id);
                }
                cur = n.parent;
            } else {
                break;
            }
        }
        None
    }

    pub fn handle_pointer_move_drag(&mut self, x: f32, y: f32) -> (bool, Option<Rc<dyn Fn()>>) {
        self.last_pointer = (x, y);
        if let Some(cap) = self.pointer_capture {
            if let Some(n) = self.nodes.get(cap) {
                if let Some(cb) = n.on_pointer.clone() {
                    let lx = x - n.rect.x;
                    let ly = y - n.rect.y;
                    return (
                        true,
                        Some(Rc::new(move || cb(PointerEventKind::Move, lx, ly))),
                    );
                }
            }
            self.pointer_capture = None;
        }
        let hover_changed = self.handle_pointer_move(x, y);
        let hover_cbs = self.take_hover_callbacks();
        let mut pointer_cb: Option<Rc<dyn Fn()>> = None;
        if let Some(hid) = self.hovered_node {
            if let Some(pid) = self.find_pointer_target(hid) {
                if let Some(n) = self.nodes.get(pid) {
                    if let Some(cb) = n.on_pointer.clone() {
                        let lx = x - n.rect.x;
                        let ly = y - n.rect.y;
                        pointer_cb = Some(Rc::new(move || cb(PointerEventKind::Move, lx, ly)));
                    }
                }
            }
        }
        if hover_cbs.is_empty() {
            return (hover_changed, pointer_cb);
        }
        let combined: Rc<dyn Fn()> = Rc::new(move || {
            for (cb, entered) in &hover_cbs {
                cb(*entered);
            }
            if let Some(pcb) = &pointer_cb {
                pcb();
            }
        });
        (true, Some(combined))
    }

    /// Re-synchronize hover state at `last_pointer` after a layout pass when reactive `for`/`if`
    /// rebuilds replaced nodes directly underneath a stationary cursor (prevents 100ms hover drop).
    pub fn resync_hover_after_layout(&mut self) {
        let (x, y) = self.last_pointer;
        if x <= 0.0 && y <= 0.0 {
            return;
        }
        if self.dragging_scroll.is_some() || self.pointer_capture.is_some() || self.dragging_input.is_some() {
            return;
        }

        let hit = self.hit_test_hover(x, y);
        if hit == self.hovered_node && hit.is_some_and(|id| self.nodes.contains_key(id)) {
            return;
        }
        let mut next_chain = Vec::new();
        let mut cur = hit;
        while let Some(id) = cur {
            next_chain.push(id);
            cur = self.nodes.get(id).and_then(|n| n.parent);
        }
        let prev_chain = std::mem::replace(&mut self.hovered_chain, next_chain.clone());
        self.hovered_node = hit;
        for &old in &prev_chain {
            if !next_chain.contains(&old) {
                if let Some(n) = self.nodes.get_mut(old) {
                    n.hovered = false;
                }
                let _ = self.refresh_node_style_fast(old);
                self.refresh_group_hover_descendants(old);
            }
        }
        for &new in &next_chain {
            if !prev_chain.contains(&new) {
                if let Some(n) = self.nodes.get_mut(new) {
                    n.hovered = true;
                }
                let _ = self.refresh_node_style_fast(new);
                self.refresh_group_hover_descendants(new);
            }
        }
    }

    pub fn handle_pointer_move(&mut self, x: f32, y: f32) -> bool {
        self.last_pointer = (x, y);
        // Handle active scrollbar thumb drag smoothly at O(subtree) cost!
        if let Some((sid, start_y, start_scroll)) = self.dragging_scroll {
            let delta = self.nodes.get(sid).and_then(|n| {
                if let NodeKind::Scroll {
                    scroll_y,
                    content_h,
                    ..
                } = n.kind
                {
                    let r = n.rect;
                    if content_h > r.h + 1.0 && r.h > 10.0 {
                        let ratio = (r.h / content_h).clamp(0.08, 1.0);
                        let thumb_h = (r.h * ratio).max(24.0);
                        let track_h = (r.h - 8.0 - thumb_h).max(1.0);
                        let max_scroll = (content_h - r.h).max(0.0);
                        let target = (start_scroll + ((y - start_y) / track_h) * max_scroll)
                            .clamp(0.0, max_scroll);
                        return Some(scroll_y - target);
                    }
                }
                None
            });
            if let Some(dy) = delta {
                if dy.abs() > 0.1 {
                    self.scroll_node_by(sid, dy);
                    return true;
                }
            }
            return false;
        }

        if let Some(iid) = self.dragging_input {
            let updated = if let Some(n) = self.nodes.get_mut(iid) {
                let pos = Self::input_caret_from_point(n, x, y);
                if let NodeKind::Input(st) = &mut n.kind {
                    if st.caret != pos {
                        st.caret = pos;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            };
            if updated {
                self.paint_dirty = true;
                return true;
            }
            return false;
        }

        let hit = self.hit_test_hover(x, y);
        let mut next_chain = Vec::new();
        let mut cur = hit;
        while let Some(id) = cur {
            next_chain.push(id);
            cur = self.nodes.get(id).and_then(|n| n.parent);
        }
        if next_chain == self.hovered_chain {
            return false;
        }
        let prev_chain = std::mem::replace(&mut self.hovered_chain, next_chain.clone());
        self.hovered_node = hit;

        let mut layout_changed = false;
        for &old in &prev_chain {
            if !next_chain.contains(&old) {
                if let Some(n) = self.nodes.get_mut(old) {
                    n.hovered = false;
                    if let Some(cb) = n.on_hover.clone() {
                        self.pending_hover_cbs.push((cb, false));
                    }
                }
                layout_changed |= self.refresh_node_style_fast(old);
                self.refresh_group_hover_descendants(old);
            }
        }
        for &new in &next_chain {
            if !prev_chain.contains(&new) {
                if let Some(n) = self.nodes.get_mut(new) {
                    n.hovered = true;
                    if let Some(cb) = n.on_hover.clone() {
                        self.pending_hover_cbs.push((cb, true));
                    }
                }
                layout_changed |= self.refresh_node_style_fast(new);
                self.refresh_group_hover_descendants(new);
            }
        }
        if layout_changed {
            self.dirty = true;
        }
        true
    }

    pub fn handle_pointer_down(&mut self, x: f32, y: f32) -> (bool, Option<Rc<dyn Fn()>>) {
        self.last_pointer = (x, y);
        let hit = self.hit_test(x, y);

        // Backdrop / click-outside on an Overlay or Popover dismisses it immediately
        if let Some(hid) = hit {
            if let Some(n) = self.nodes.get(hid) {
                match &n.kind {
                    NodeKind::Overlay { on_dismiss } => {
                        let cb = on_dismiss.clone();
                        self.set_focus(None);
                        return (true, cb);
                    }
                    NodeKind::Popover { on_dismiss, .. } => {
                        // Only dismiss when click landed OUTSIDE the floating popover card
                        if !n.rect.contains(x, y) {
                            let cb = on_dismiss.clone();
                            self.set_focus(None);
                            return (true, cb);
                        }
                    }
                    _ => {}
                }
            }
        }

        // Check if pointer landed on a scrollable container's right-edge scrollbar thumb!
        let scroll_start = if let Some(&top) = self.overlays.last() {
            Some(top)
        } else {
            self.root
        };
        if let Some(sroot) = scroll_start {
            if let Some(cid) = self.find_scroll_under(sroot, x, y, !self.overlays.is_empty()) {
                if let Some(n) = self.nodes.get(cid) {
                    if let NodeKind::Scroll {
                        scroll_y,
                        content_h,
                        ..
                    } = n.kind
                    {
                        let r = n.rect;
                        if content_h > r.h + 1.0
                            && r.w > 80.0
                            && x >= r.x + r.w - 14.0
                            && x <= r.x + r.w
                            && y >= r.y
                            && y <= r.y + r.h
                        {
                            self.dragging_scroll = Some((cid, y, scroll_y));
                            return (true, None);
                        }
                    }
                }
            }
        }

        // Update focus when clicking an Input (or blur when clicking elsewhere)
        if let Some(hid) = hit {
            let is_input = self
                .nodes
                .get(hid)
                .map(|n| matches!(n.kind, NodeKind::Input(_)))
                .unwrap_or(false);
            if is_input {
                self.set_focus(Some(hid));
                let now = std::time::Instant::now();
                let click_count = match self.last_input_click {
                    Some((prev_id, prev_t, px, py, cnt))
                        if prev_id == hid
                            && now.duration_since(prev_t).as_millis() <= 420
                            && (x - px).hypot(y - py) <= 8.0 =>
                    {
                        if cnt >= 3 { 1 } else { cnt + 1 }
                    }
                    _ => 1,
                };
                self.last_input_click = Some((hid, now, x, y, click_count));

                if let Some(n) = self.nodes.get_mut(hid) {
                    let pos = Self::input_caret_from_point(n, x, y);
                    if let NodeKind::Input(st) = &mut n.kind {
                        let chars: Vec<char> = st.value.chars().collect();
                        let len = chars.len();
                        if click_count == 3 {
                            // Triple-click: select all
                            st.selection_anchor = Some(0);
                            st.caret = len;
                            self.dragging_input = None;
                        } else if click_count == 2 && len > 0 {
                            // Double-click: select word around click
                            let idx = pos.min(len.saturating_sub(1));
                            let is_word = |c: char| c.is_alphanumeric() || c == '_';
                            let target_word = is_word(chars[idx]);
                            let mut start = idx;
                            while start > 0 && is_word(chars[start - 1]) == target_word {
                                start -= 1;
                            }
                            let mut end = idx + 1;
                            while end < len && is_word(chars[end]) == target_word {
                                end += 1;
                            }
                            st.selection_anchor = Some(start);
                            st.caret = end;
                            self.dragging_input = None;
                        } else {
                            // Single-click: place caret and begin drag-selection
                            st.caret = pos;
                            st.selection_anchor = Some(pos);
                            self.dragging_input = Some(hid);
                        }
                    }
                }
            } else {
                self.dragging_input = None;
                self.set_focus(None);
            }
        } else {
            self.dragging_input = None;
            self.set_focus(None);
        }

        if let Some(old) = self.pressed_node {
            if let Some(n) = self.nodes.get_mut(old) {
                n.pressed = false;
            }
        }
        self.pressed_removed_at = None;
        self.pressed_node = hit;
        if let Some(id) = hit {
            if let Some(n) = self.nodes.get_mut(id) {
                n.pressed = true;
            }
            self.dirty = true;
            if let Some(pid) = self.find_pointer_target(id) {
                if let Some(pn) = self.nodes.get(pid) {
                    if let Some(cb) = pn.on_pointer.clone() {
                        let lx = x - pn.rect.x;
                        let ly = y - pn.rect.y;
                        self.pointer_capture = Some(pid);
                        return (
                            true,
                            Some(Rc::new(move || cb(PointerEventKind::Down, lx, ly))),
                        );
                    }
                }
            }
            return (true, None);
        }
        (false, None)
    }

    pub fn has_pointer_capture(&self) -> bool {
        self.pointer_capture.is_some()
    }

    pub fn clear_drag_sibling_shifts(&mut self) {
        let shifted = std::mem::take(&mut self.drag_shift_nodes);
        for id in shifted {
            if let Some(n) = self.nodes.get_mut(id) {
                if n.translate_y != 0.0 {
                    n.translate_y = 0.0;
                    self.paint_dirty = true;
                }
            }
        }
    }

    pub fn clear_drag_translate(&mut self) {
        self.clear_drag_sibling_shifts();
        if let Some(id) = self.drag_translate_node.take() {
            if let Some(n) = self.nodes.get_mut(id) {
                if n.translate_y != 0.0 {
                    n.translate_y = 0.0;
                    self.paint_dirty = true;
                }
            }
        }
    }

    /// Elevate the active pointer-captured node (or nearest ancestor matching `target_class`)
    /// so it paints above siblings immediately when drag mode engages (even before `dy != 0`),
    /// or clear drag elevation + sibling shifts when `active == false`.
    pub fn set_pointer_capture_drag_active(&mut self, target_class: Option<&str>, active: bool) {
        if !active {
            self.clear_drag_translate();
            return;
        }
        let Some(cap) = self.pointer_capture else {
            return;
        };
        let target = self.resolve_drag_target(cap, target_class);
        if self.drag_translate_node != Some(target) {
            self.clear_drag_translate();
            self.drag_translate_node = Some(target);
            self.paint_dirty = true;
        }
    }

    fn resolve_drag_target(&self, cap: NodeId, target_class: Option<&str>) -> NodeId {
        if let Some(cls) = target_class {
            let mut cur = Some(cap);
            while let Some(id) = cur {
                if let Some(n) = self.nodes.get(id) {
                    if n.classes.iter().any(|&c| c == cls) {
                        return id;
                    }
                    cur = n.parent;
                } else {
                    break;
                }
            }
        }
        cap
    }

    /// Translate the active pointer-captured node (or its nearest ancestor matching `target_class`)
    /// vertically during drag-and-drop so it glides 1:1 with the cursor without perturbing layout.
    pub fn set_pointer_capture_translate_y(&mut self, target_class: Option<&str>, dy: f32) {
        let Some(cap) = self.pointer_capture else {
            self.clear_drag_translate();
            return;
        };
        let target = self.resolve_drag_target(cap, target_class);
        if self.drag_translate_node != Some(target) {
            self.clear_drag_translate();
        }
        if let Some(n) = self.nodes.get_mut(target) {
            if (n.translate_y - dy).abs() > 0.01 {
                n.translate_y = dy;
                self.paint_dirty = true;
            }
            self.drag_translate_node = Some(target);
        }
    }

    /// Smoothly shift non-dragged sibling slots matching `class` (optionally scoped to `scope_class`)
    /// up or down by `shift_px` to open a physical landing gap at `target_idx` (matching Tauri's `shift(id)`).
    pub fn set_drag_sibling_shifts(
        &mut self,
        class: &str,
        scope_class: Option<&str>,
        orig_idx: usize,
        target_idx: usize,
        shift_px: f32,
    ) {
        let start = if let (Some(sc), Some(cap)) = (scope_class, self.pointer_capture) {
            let mut cur = Some(cap);
            let mut found = self.root;
            while let Some(id) = cur {
                if let Some(n) = self.nodes.get(id) {
                    if n.classes.iter().any(|&c| c == sc) {
                        found = Some(id);
                        break;
                    }
                    cur = n.parent;
                } else {
                    break;
                }
            }
            found
        } else {
            self.root
        };
        let mut ids = Vec::new();
        if let Some(root) = start {
            self.collect_slot_ids(root, class, &mut ids);
        }
        // Reset any previously shifted nodes no longer in this set
        let prev = std::mem::take(&mut self.drag_shift_nodes);
        for old_id in prev {
            if !ids.contains(&old_id) && self.drag_translate_node != Some(old_id) {
                if let Some(n) = self.nodes.get_mut(old_id) {
                    if n.translate_y != 0.0 {
                        n.translate_y = 0.0;
                        self.paint_dirty = true;
                    }
                }
            }
        }
        for (i, &nid) in ids.iter().enumerate() {
            if i == orig_idx || self.drag_translate_node == Some(nid) {
                continue;
            }
            let shift = if orig_idx < i && i <= target_idx {
                -shift_px
            } else if target_idx <= i && i < orig_idx {
                shift_px
            } else {
                0.0
            };
            if let Some(n) = self.nodes.get_mut(nid) {
                if (n.translate_y - shift).abs() > 0.01 {
                    n.translate_y = shift;
                    self.paint_dirty = true;
                }
            }
            if shift.abs() > 0.01 {
                self.drag_shift_nodes.push(nid);
            }
        }
    }

    fn collect_slot_ids(&self, id: NodeId, class: &str, out: &mut Vec<NodeId>) {
        let Some(n) = self.nodes.get(id) else {
            return;
        };
        if n.classes.iter().any(|&c| c == class) && n.rect.h > 0.5 {
            out.push(id);
        }
        for &c in &n.children {
            self.collect_slot_ids(c, class, out);
        }
    }

    /// Returns `(top, bottom)` in viewport logical pixels for the currently pointer-captured node
    /// (or its nearest ancestor matching `target_class`).
    pub fn pointer_capture_rect(&self, target_class: Option<&str>) -> Option<(f32, f32)> {
        let cap = self.pointer_capture?;
        let target = if let Some(cls) = target_class {
            let mut cur = Some(cap);
            let mut found = cap;
            while let Some(id) = cur {
                if let Some(n) = self.nodes.get(id) {
                    if n.classes.iter().any(|&c| c == cls) {
                        found = id;
                        break;
                    }
                    cur = n.parent;
                } else {
                    break;
                }
            }
            found
        } else {
            cap
        };
        let n = self.nodes.get(target)?;
        if n.rect.h > 0.5 {
            Some((n.rect.y, n.rect.y + n.rect.h))
        } else {
            None
        }
    }

    /// Collect `(top, bottom)` viewport rects in visual pre-order for every visible node with `class`.
    /// When `scope_class` is `Some(sc)`, restricts search to the nearest ancestor of `pointer_capture`
    /// matching `sc` (e.g., `"HubSection::section"` for channels within a single hub).
    pub fn slot_rects_for_class(&self, class: &str, scope_class: Option<&str>) -> Vec<(f32, f32)> {
        let start = if let (Some(sc), Some(cap)) = (scope_class, self.pointer_capture) {
            let mut cur = Some(cap);
            let mut found = self.root;
            while let Some(id) = cur {
                if let Some(n) = self.nodes.get(id) {
                    if n.classes.iter().any(|&c| c == sc) {
                        found = Some(id);
                        break;
                    }
                    cur = n.parent;
                } else {
                    break;
                }
            }
            found
        } else {
            self.root
        };
        let mut out = Vec::new();
        if let Some(root) = start {
            self.collect_slot_rects(root, class, &mut out);
        }
        out
    }

    fn collect_slot_rects(&self, id: NodeId, class: &str, out: &mut Vec<(f32, f32)>) {
        let Some(n) = self.nodes.get(id) else {
            return;
        };
        if n.classes.iter().any(|&c| c == class) && n.rect.h > 0.5 {
            out.push((n.rect.y, n.rect.y + n.rect.h));
        }
        for &c in &n.children {
            self.collect_slot_rects(c, class, out);
        }
    }

    pub fn cancel_active_press(&mut self) {
        self.pressed_removed_at = None;
        if let Some(old) = self.pressed_node.take() {
            if let Some(n) = self.nodes.get_mut(old) {
                n.pressed = false;
            }
            self.dirty = true;
        }
        self.clear_drag_translate();
        self.pointer_capture = None;
        self.dragging_input = None;
    }

    fn input_caret_from_point(n: &UiNode, x: f32, y: f32) -> usize {
        let style = n.style;
        let rect = n.rect;
        let NodeKind::Input(st) = &n.kind else {
            return 0;
        };
        let chars: Vec<char> = st.value.chars().collect();
        if chars.is_empty() {
            return 0;
        }
        let approx_char_w = |ch: char| -> f32 {
            let base = style.font_size;
            if matches!(style.font_family, crate::FontFamily::Mono) {
                return (base * 0.6).max(5.0);
            }
            let factor = match ch {
                'i' | 'l' | 'I' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' => 0.28,
                'f' | 'j' | 'r' | 't' | '(' | ')' | '[' | ']' => 0.36,
                ' ' => 0.29,
                'm' | 'w' | 'M' | 'W' => 0.82,
                'A'..='Z' => 0.65,
                _ => 0.54,
            };
            (base * factor + style.tracking).max(2.5)
        };
        let col_from_x = |line_chars: &[char], rel_x: f32| -> usize {
            if rel_x <= 0.0 {
                return 0;
            }
            let mut acc = 0.0f32;
            for (i, &c) in line_chars.iter().enumerate() {
                let cw = approx_char_w(c);
                if rel_x < acc + cw * 0.5 {
                    return i;
                }
                acc += cw;
            }
            line_chars.len()
        };
        let line_h = style.line_height.unwrap_or(style.font_size * 1.25 + 3.0).max(14.0);
        let is_multi = matches!(style.h, crate::Size::Fit) || st.value.contains('\n');
        if is_multi && n.wrapped_lines.len() > 1 {
            let rel_y = (y - (rect.y + style.pad.top)).max(0.0);
            let row = ((rel_y / line_h).floor() as usize).min(n.wrapped_lines.len().saturating_sub(1));
            let rel_x = (x - (rect.x + style.pad.left)).max(0.0);
            let mut offset = 0usize;
            for (ri, line) in n.wrapped_lines.iter().enumerate() {
                let lchars: Vec<char> = line.chars().collect();
                if ri == row {
                    let col = col_from_x(&lchars, rel_x);
                    return (offset + col).min(chars.len());
                }
                offset += lchars.len();
                if offset < chars.len() && chars[offset] == '\n' {
                    offset += 1;
                }
            }
            chars.len()
        } else {
            let inner_w = (rect.w - style.pad.left - style.pad.right).max(12.0);
            let caret_w: f32 = chars.iter().take(st.caret.min(chars.len())).map(|&c| approx_char_w(c)).sum();
            let scroll_x = if n.focused && caret_w > inner_w - 6.0 {
                (caret_w - (inner_w - 6.0)).max(0.0)
            } else {
                0.0
            };
            let rel_x = (x - (rect.x + style.pad.left) + scroll_x).max(0.0);
            col_from_x(&chars, rel_x).min(chars.len())
        }
    }

    pub fn handle_pointer_up(&mut self, x: f32, y: f32) -> Option<Rc<dyn Fn()>> {
        self.last_pointer = (x, y);
        if let Some(iid) = self.dragging_input.take() {
            if let Some(n) = self.nodes.get_mut(iid) {
                if let NodeKind::Input(st) = &mut n.kind {
                    if st.selection_anchor == Some(st.caret) {
                        st.selection_anchor = None;
                    }
                }
            }
            self.paint_dirty = true;
        }
        if self.dragging_scroll.take().is_some() {
            self.pressed_removed_at = None;
            return None;
        }
        if let Some(cap) = self.pointer_capture.take() {
            self.clear_drag_translate();
            self.pressed_node = None;
            self.pressed_removed_at = None;
            if let Some(n) = self.nodes.get(cap) {
                if let Some(cb) = n.on_pointer.clone() {
                    let lx = x - n.rect.x;
                    let ly = y - n.rect.y;
                    self.dirty = true;
                    return Some(Rc::new(move || cb(PointerEventKind::Up, lx, ly)));
                }
            }
        }
        let pressed = self.pressed_node.take();
        let removed_at = self.pressed_removed_at.take();
        let hit = self.hit_test(x, y);
        let mut callback = None;
        if let Some(pid) = pressed {
            if let Some(n) = self.nodes.get_mut(pid) {
                n.pressed = false;
                if Some(pid) == hit {
                    callback = n.on_press.clone();
                }
            }
            self.dirty = true;
        } else if let (Some((dx, dy)), Some(hid)) = (removed_at, hit) {
            // If a reactive list rebuilt the pressed button in-place between pointer down and up,
            // still honor the click when the pointer stayed on the rebuilt button.
            if (x - dx).hypot(y - dy) <= 8.0 {
                if let Some(n) = self.nodes.get(hid) {
                    callback = n.on_press.clone();
                }
                self.dirty = true;
            }
        }
        callback
    }

    /// Process a keyboard action. Returns `(changed, deferred_callback)` so callbacks run
    /// after releasing the `UiTree` borrow!
    pub fn handle_key(&mut self, action: KeyAction) -> (bool, Option<Rc<dyn Fn()>>) {
        // High-priority key capture (e.g. recording a custom keyboard shortcut in Settings)
        if let Some(cap) = self.key_capture_handler.clone() {
            let captured = match &action {
                KeyAction::GlobalKey(k) => Some(k.clone()),
                KeyAction::Escape => Some("Esc".into()),
                KeyAction::Backspace => Some("Backspace".into()),
                KeyAction::Delete => Some("Delete".into()),
                KeyAction::Enter => Some("Enter".into()),
                KeyAction::ShiftEnter => Some("Shift+Enter".into()),
                KeyAction::Tab => Some("Tab".into()),
                KeyAction::Up => Some("Up".into()),
                KeyAction::Down => Some("Down".into()),
                KeyAction::Left => Some("Left".into()),
                KeyAction::Right => Some("Right".into()),
                KeyAction::Home => Some("Home".into()),
                KeyAction::End => Some("End".into()),
                KeyAction::Text(s) if !s.is_empty() => Some(s.to_uppercase()),
                _ => None,
            };
            if let Some(k) = captured {
                return (
                    true,
                    Some(Rc::new(move || {
                        let _ = cap(&k);
                    })),
                );
            }
            return (false, None);
        }

        // Escape closes the topmost open overlay first, then lets scoped handlers dismiss
        // inline popups/editors, or blurs the focused input.
        if action == KeyAction::Escape {
            if let Some(&top) = self.overlays.last() {
                let cb = self.nodes.get(top).and_then(|n| match &n.kind {
                    NodeKind::Overlay { on_dismiss } | NodeKind::Popover { on_dismiss, .. } => {
                        on_dismiss.clone()
                    }
                    _ => None,
                });
                if cb.is_some() {
                    return (true, cb);
                }
            }
            let sh = self.scoped_key_handler.clone();
            let ch = self.composer_key_handler.clone();
            if sh.is_some() || ch.is_some() {
                let had_focus = self.focused_node.is_some();
                return (
                    true,
                    Some(Rc::new(move || {
                        if let Some(ref f) = sh {
                            if f("escape") {
                                return;
                            }
                        }
                        if let Some(ref f) = ch {
                            if f("escape") {
                                return;
                            }
                        }
                        if had_focus {
                            crate::with_ui(|ui| ui.set_focus(None));
                        }
                    })),
                );
            }
            if self.focused_node.is_some() {
                self.set_focus(None);
                return (true, None);
            }
            return (false, None);
        }

        // Global key shortcuts (e.g., Ctrl+K search palette, composer Cmd+B/I/E, or game keys)
        if let KeyAction::GlobalKey(ref key_name) = action {
            let scoped = self.scoped_key_handler.clone();
            let composer = self.composer_key_handler.clone();
            let global = self.global_key_handler.clone();
            if scoped.is_some() || composer.is_some() || global.is_some() {
                let k = key_name.clone();
                return (
                    true,
                    Some(Rc::new(move || {
                        if let Some(ref sh) = scoped {
                            if sh(&k) {
                                return;
                            }
                        }
                        if let Some(ref ch) = composer {
                            if ch(&k) {
                                return;
                            }
                        }
                        if let Some(ref gh) = global {
                            let _ = gh(&k);
                        }
                    })),
                );
            }
            return (false, None);
        }

        // Tab: let scoped/composer handlers accept open autocomplete suggestions first, otherwise cycle Input focus!
        if action == KeyAction::Tab {
            if self.focused_node.is_some() {
                let sh = self.scoped_key_handler.clone();
                let ch = self.composer_key_handler.clone();
                if sh.is_some() || ch.is_some() {
                    return (
                        true,
                        Some(Rc::new(move || {
                            if let Some(ref f) = sh {
                                if f("tab") {
                                    return;
                                }
                            }
                            if let Some(ref f) = ch {
                                if f("tab") {
                                    return;
                                }
                            }
                            crate::with_ui(|ui| ui.cycle_input_focus());
                        })),
                    );
                }
            }
            if self.cycle_input_focus() {
                return (true, None);
            }
            return (false, None);
        }

        let Some(fid) = self.focused_node else {
            return (false, None);
        };
        let Some(node) = self.nodes.get_mut(fid) else {
            return (false, None);
        };
        let NodeKind::Input(st) = &mut node.kind else {
            return (false, None);
        };

        let mut chars: Vec<char> = st.value.chars().collect();
        let mut mutated = false;
        let mut submit_cb = None;

        let delete_selection = |chars: &mut Vec<char>, st: &mut InputState| -> bool {
            if let Some(anchor) = st.selection_anchor.take() {
                let a = anchor.min(chars.len());
                let b = st.caret.min(chars.len());
                if a != b {
                    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                    chars.drain(lo..hi);
                    st.caret = lo;
                    return true;
                }
            }
            false
        };

        let selected_slice = |chars: &[char], st: &InputState| -> Option<String> {
            let anchor = st.selection_anchor?;
            let a = anchor.min(chars.len());
            let b = st.caret.min(chars.len());
            if a == b {
                return None;
            }
            let (lo, hi) = if a < b { (a, b) } else { (b, a) };
            Some(chars[lo..hi].iter().collect())
        };

        match action {
            KeyAction::Text(s) | KeyAction::Paste(s) => {
                let clean: Vec<char> = s
                    .chars()
                    .filter(|c| !c.is_control() || *c == '\n')
                    .collect();
                if !clean.is_empty() {
                    let _ = delete_selection(&mut chars, st);
                    let pos = st.caret.min(chars.len());
                    for (i, ch) in clean.iter().enumerate() {
                        chars.insert(pos + i, *ch);
                    }
                    st.caret = pos + clean.len();
                    mutated = true;
                }
            }
            KeyAction::ShiftEnter => {
                let _ = delete_selection(&mut chars, st);
                let pos = st.caret.min(chars.len());
                chars.insert(pos, '\n');
                st.caret = pos + 1;
                mutated = true;
            }
            KeyAction::Backspace => {
                if delete_selection(&mut chars, st) {
                    mutated = true;
                } else if st.caret > 0 && st.caret <= chars.len() {
                    chars.remove(st.caret - 1);
                    st.caret -= 1;
                    mutated = true;
                }
            }
            KeyAction::WordBackspace => {
                if delete_selection(&mut chars, st) {
                    mutated = true;
                } else if st.caret > 0 && st.caret <= chars.len() {
                    let end = st.caret;
                    let mut start = end;
                    while start > 0 && chars[start - 1].is_whitespace() && chars[start - 1] != '\n' {
                        start -= 1;
                    }
                    if start == end && start > 0 && chars[start - 1] == '\n' {
                        start -= 1;
                    } else {
                        while start > 0 && !chars[start - 1].is_whitespace() {
                            start -= 1;
                        }
                    }
                    if start < end {
                        chars.drain(start..end);
                        st.caret = start;
                        mutated = true;
                    }
                }
            }
            KeyAction::Delete => {
                if delete_selection(&mut chars, st) {
                    mutated = true;
                } else if st.caret < chars.len() {
                    chars.remove(st.caret);
                    mutated = true;
                }
            }
            KeyAction::Left => {
                st.selection_anchor = None;
                if st.caret > 0 {
                    st.caret -= 1;
                    self.dirty = true;
                    return (true, None);
                }
            }
            KeyAction::Right => {
                st.selection_anchor = None;
                if st.caret < chars.len() {
                    st.caret += 1;
                    self.dirty = true;
                    return (true, None);
                }
            }
            KeyAction::WordLeft => {
                st.selection_anchor = None;
                let mut pos = st.caret.min(chars.len());
                while pos > 0 && chars[pos - 1].is_whitespace() {
                    pos -= 1;
                }
                while pos > 0 && !chars[pos - 1].is_whitespace() {
                    pos -= 1;
                }
                st.caret = pos;
                self.dirty = true;
                return (true, None);
            }
            KeyAction::WordRight => {
                st.selection_anchor = None;
                let mut pos = st.caret.min(chars.len());
                while pos < chars.len() && !chars[pos].is_whitespace() {
                    pos += 1;
                }
                while pos < chars.len() && chars[pos].is_whitespace() {
                    pos += 1;
                }
                st.caret = pos;
                self.dirty = true;
                return (true, None);
            }
            KeyAction::SelectLeft => {
                if st.selection_anchor.is_none() {
                    st.selection_anchor = Some(st.caret);
                }
                if st.caret > 0 {
                    st.caret -= 1;
                }
                self.dirty = true;
                return (true, None);
            }
            KeyAction::SelectRight => {
                if st.selection_anchor.is_none() {
                    st.selection_anchor = Some(st.caret);
                }
                if st.caret < chars.len() {
                    st.caret += 1;
                }
                self.dirty = true;
                return (true, None);
            }
            KeyAction::SelectAll => {
                st.selection_anchor = Some(0);
                st.caret = chars.len();
                self.dirty = true;
                return (true, None);
            }
            KeyAction::Copy => {
                if let Some(sel) = selected_slice(&chars, st) {
                    crate::write_clipboard(&sel);
                }
                return (false, None);
            }
            KeyAction::Cut => {
                if let Some(sel) = selected_slice(&chars, st) {
                    crate::write_clipboard(&sel);
                    mutated = delete_selection(&mut chars, st);
                }
            }
            KeyAction::Home => {
                st.selection_anchor = None;
                let mut pos = st.caret.min(chars.len());
                while pos > 0 && chars[pos - 1] != '\n' {
                    pos -= 1;
                }
                st.caret = pos;
                self.dirty = true;
                return (true, None);
            }
            KeyAction::End => {
                st.selection_anchor = None;
                let mut pos = st.caret.min(chars.len());
                while pos < chars.len() && chars[pos] != '\n' {
                    pos += 1;
                }
                st.caret = pos;
                self.dirty = true;
                return (true, None);
            }
            KeyAction::Enter => {
                // Inside an unclosed fenced code block (``` ...), Enter inserts a newline
                // so the user can write multi-line code inline until they close ```!
                let is_multiline = matches!(node.style.h, crate::Size::Fit);
                let in_open_fence = is_multiline && {
                    let prefix_str: String = chars[..st.caret.min(chars.len())].iter().collect();
                    let full_str: String = chars.iter().collect();
                    let prefix_fences = prefix_str.matches("```").count();
                    let total_fences = full_str.matches("```").count();
                    prefix_fences % 2 == 1 && total_fences % 2 == 1
                };
                if in_open_fence {
                    let _ = delete_selection(&mut chars, st);
                    let pos = st.caret.min(chars.len());
                    chars.insert(pos, '\n');
                    st.caret = pos + 1;
                    mutated = true;
                } else {
                    let on_sub = st.on_submit.clone();
                    let sh = self.scoped_key_handler.clone();
                    let ch = self.composer_key_handler.clone();
                    if sh.is_some() || ch.is_some() {
                        return (
                            true,
                            Some(Rc::new(move || {
                                if let Some(ref f) = sh {
                                    if f("enter") {
                                        return;
                                    }
                                }
                                if let Some(ref f) = ch {
                                    if f("enter") {
                                        return;
                                    }
                                }
                                if let Some(ref f) = on_sub {
                                    f();
                                }
                            })),
                        );
                    }
                    submit_cb = on_sub;
                }
            }
            KeyAction::Up | KeyAction::Down => {
                let is_up = action == KeyAction::Up;
                let has_newlines = chars.contains(&'\n');
                let key_name = if is_up { "up" } else { "down" }.to_string();
                let scoped = self.scoped_key_handler.clone();
                let composer = self.composer_key_handler.clone();
                let global = self.global_key_handler.clone();
                if scoped.is_some() || composer.is_some() {
                    return (
                        true,
                        Some(Rc::new(move || {
                            if let Some(ref sh) = scoped {
                                if sh(&key_name) {
                                    return;
                                }
                            }
                            if let Some(ref ch) = composer {
                                if ch(&key_name) {
                                    return;
                                }
                            }
                            if has_newlines {
                                let moved = crate::with_ui(|ui| ui.move_focused_caret_vertical(is_up));
                                if moved {
                                    return;
                                }
                            }
                            if let Some(ref gh) = global {
                                let _ = gh(&key_name);
                            }
                        })),
                    );
                }
                if has_newlines && self.move_focused_caret_vertical(is_up) {
                    return (true, None);
                }
                if let Some(gh) = global {
                    return (
                        true,
                        Some(Rc::new(move || {
                            let _ = gh(&key_name);
                        })),
                    );
                }
                return (false, None);
            }
            KeyAction::Tab | KeyAction::Escape | KeyAction::GlobalKey(_) => {}
        }

        if mutated {
            let next: String = chars.into_iter().collect();
            st.value = next.clone();
            let bound = st.bound;
            self.dirty = true;
            if let Some(sig) = bound {
                return (
                    true,
                    Some(Rc::new(move || {
                        sig.set(next.clone());
                    })),
                );
            }
            return (true, None);
        }

        (submit_cb.is_some(), submit_cb)
    }

    fn cycle_input_focus(&mut self) -> bool {
        let mut inputs = Vec::new();
        if let Some(root) = self.overlays.last().copied().or(self.root) {
            let mut stack = vec![root];
            while let Some(id) = stack.pop() {
                if let Some(n) = self.nodes.get(id) {
                    if matches!(n.kind, NodeKind::Input(_)) {
                        inputs.push(id);
                    }
                    for &c in n.children.iter().rev() {
                        stack.push(c);
                    }
                }
            }
        }
        if !inputs.is_empty() {
            let next = match self.focused_node.and_then(|f| inputs.iter().position(|&id| id == f)) {
                Some(idx) => inputs[(idx + 1) % inputs.len()],
                None => inputs[0],
            };
            self.set_focus(Some(next));
            return true;
        }
        false
    }

    /// Move caret up or down one `\n`-delimited line inside the focused multi-line input.
    /// Returns `true` if the caret moved to another line.
    pub fn move_focused_caret_vertical(&mut self, up: bool) -> bool {
        let Some(fid) = self.focused_node else {
            return false;
        };
        let Some(node) = self.nodes.get_mut(fid) else {
            return false;
        };
        let NodeKind::Input(st) = &mut node.kind else {
            return false;
        };
        let chars: Vec<char> = st.value.chars().collect();
        let pos = st.caret.min(chars.len());
        let mut line_start = pos;
        while line_start > 0 && chars[line_start - 1] != '\n' {
            line_start -= 1;
        }
        let col = pos - line_start;
        if up {
            if line_start == 0 {
                return false;
            }
            let prev_end = line_start - 1;
            let mut prev_start = prev_end;
            while prev_start > 0 && chars[prev_start - 1] != '\n' {
                prev_start -= 1;
            }
            st.caret = (prev_start + col).min(prev_end);
            st.selection_anchor = None;
            self.dirty = true;
            true
        } else {
            let mut line_end = pos;
            while line_end < chars.len() && chars[line_end] != '\n' {
                line_end += 1;
            }
            if line_end >= chars.len() {
                return false;
            }
            let next_start = line_end + 1;
            let mut next_end = next_start;
            while next_end < chars.len() && chars[next_end] != '\n' {
                next_end += 1;
            }
            st.caret = (next_start + col).min(next_end);
            st.selection_anchor = None;
            self.dirty = true;
            true
        }
    }

    pub fn focused_input_caret(&self) -> Option<usize> {
        let fid = self.focused_node?;
        match &self.nodes.get(fid)?.kind {
            NodeKind::Input(st) => Some(st.caret.min(st.value.chars().count())),
            _ => None,
        }
    }

    /// Replace `[start_char..end_char]` inside the currently focused `Input` with `replacement`
    /// and place the caret right after `replacement`. Returns the bound signal update closure.
    pub fn replace_focused_input_range(
        &mut self,
        start_char: usize,
        end_char: usize,
        replacement: &str,
    ) -> Option<Rc<dyn Fn()>> {
        let fid = self.focused_node?;
        let node = self.nodes.get_mut(fid)?;
        let NodeKind::Input(st) = &mut node.kind else {
            return None;
        };
        let mut chars: Vec<char> = st.value.chars().collect();
        let lo = start_char.min(chars.len());
        let hi = end_char.min(chars.len()).max(lo);
        let rep: Vec<char> = replacement.chars().collect();
        let new_caret = lo + rep.len();
        chars.splice(lo..hi, rep);
        let next: String = chars.into_iter().collect();
        st.value = next.clone();
        st.caret = new_caret;
        st.selection_anchor = None;
        let bound = st.bound;
        self.dirty = true;
        bound.map(|sig| Rc::new(move || sig.set(next.clone())) as Rc<dyn Fn()>)
    }

    /// Exact port of Tauri's `markdown-wrap.ts` `wrapSelection`:
    /// wraps the current selection in `marker` (e.g. `**`, `*`, `` ` ``, `~~`),
    /// unwraps it if already wrapped, or inserts a fresh pair with caret in the middle.
    pub fn wrap_focused_input_selection(&mut self, marker: &str) -> Option<Rc<dyn Fn()>> {
        let fid = self.focused_node?;
        let node = self.nodes.get_mut(fid)?;
        let NodeKind::Input(st) = &mut node.kind else {
            return None;
        };
        let chars: Vec<char> = st.value.chars().collect();
        let mchars: Vec<char> = marker.chars().collect();
        let mlen = mchars.len();
        let b = st.caret.min(chars.len());
        let a = st.selection_anchor.unwrap_or(b).min(chars.len());
        let (start, end) = if a <= b { (a, b) } else { (b, a) };

        let mut next_chars = Vec::with_capacity(chars.len() + mlen * 2);
        let (next_start, next_end) = if start == end {
            next_chars.extend_from_slice(&chars[..start]);
            next_chars.extend_from_slice(&mchars);
            next_chars.extend_from_slice(&mchars);
            next_chars.extend_from_slice(&chars[end..]);
            (start + mlen, start + mlen)
        } else if start >= mlen
            && end + mlen <= chars.len()
            && chars[start - mlen..start] == mchars[..]
            && chars[end..end + mlen] == mchars[..]
        {
            next_chars.extend_from_slice(&chars[..start - mlen]);
            next_chars.extend_from_slice(&chars[start..end]);
            next_chars.extend_from_slice(&chars[end + mlen..]);
            (start - mlen, end - mlen)
        } else {
            next_chars.extend_from_slice(&chars[..start]);
            next_chars.extend_from_slice(&mchars);
            next_chars.extend_from_slice(&chars[start..end]);
            next_chars.extend_from_slice(&mchars);
            next_chars.extend_from_slice(&chars[end..]);
            (start + mlen, end + mlen)
        };

        let next: String = next_chars.into_iter().collect();
        st.value = next.clone();
        st.selection_anchor = if next_start == next_end {
            None
        } else {
            Some(next_start)
        };
        st.caret = next_end;
        let bound = st.bound;
        self.dirty = true;
        bound.map(|sig| Rc::new(move || sig.set(next.clone())) as Rc<dyn Fn()>)
    }
}

thread_local! {
    static UI: RefCell<UiTree> = RefCell::new(UiTree::new());
}

pub fn with_ui<R>(f: impl FnOnce(&mut UiTree) -> R) -> R {
    UI.with(|ui| f(&mut ui.borrow_mut()))
}

pub fn reset_ui() {
    crate::clear_ui_tasks();
    crate::clear_viewport_listeners();
    UI.with(|ui| *ui.borrow_mut() = UiTree::new());
}

/// Spawn a full-window GPU confetti burst (safe to call from any `.forma` handler).
pub fn trigger_confetti() {
    with_ui(|ui| {
        let (w, h) = ui
            .root
            .and_then(|r| ui.nodes.get(r))
            .map(|n| (n.rect.w.max(800.0), n.rect.h.max(600.0)))
            .unwrap_or((1200.0, 800.0));
        ui.spawn_confetti(w, h);
    });
}

/// Spawn 3 multi-color GPU firework bursts across the window.
pub fn trigger_fireworks() {
    with_ui(|ui| {
        let (w, h) = ui
            .root
            .and_then(|r| ui.nodes.get(r))
            .map(|n| (n.rect.w.max(800.0), n.rect.h.max(600.0)))
            .unwrap_or((1200.0, 800.0));
        ui.spawn_fireworks(w, h);
    });
}

/// Toggle reduced motion / static flair mode globally (mirrors Tawks' performance mode).
pub fn set_reduced_motion(enabled: bool) {
    crate::store_reduced_motion_global(enabled);
    with_ui(|ui| {
        ui.reduced_motion = enabled;
        if enabled {
            ui.particles.clear();
        }
        ui.dirty = true;
    });
}

/// Sets the active channel accent color (hex like `"#ce1126"`), computing contrast-safe OKLCH
/// dark-theme tokens matching `open/web/ui/src/lib/accent.ts`. Passing `None` restores default
/// Tawks green (`#39ff14`).
pub fn set_active_channel_accent(hex: Option<&str>) {
    let next = hex.and_then(crate::style::accent_tokens_dark);
    with_ui(|ui| {
        if ui.active_channel_accent != next {
            ui.active_channel_accent = next;
            ui.dirty = true;
        }
    });
}

pub fn active_channel_accent() -> Option<(crate::style::Color, crate::style::Color)> {
    with_ui(|ui| ui.active_channel_accent)
}

// Builder helpers called by generated `.forma` code
pub fn el_col() -> NodeId {
    with_ui(|ui| ui.create_node(NodeKind::Col))
}

pub fn el_row() -> NodeId {
    with_ui(|ui| ui.create_node(NodeKind::Row))
}

pub fn el_stack() -> NodeId {
    with_ui(|ui| ui.create_node(NodeKind::Stack))
}

pub fn el_scroll() -> NodeId {
    with_ui(|ui| {
        ui.create_node(NodeKind::Scroll {
            scroll_y: 0.0,
            content_h: 0.0,
            pin_bottom: false,
            stick_to_bottom: false,
        })
    })
}

pub fn el_overlay() -> NodeId {
    with_ui(|ui| ui.create_node(NodeKind::Overlay { on_dismiss: None }))
}

pub fn el_popover() -> NodeId {
    with_ui(|ui| {
        let cursor_pos = if ui.last_pointer != (0.0, 0.0) {
            Some(ui.last_pointer)
        } else {
            ui.last_context_menu_pos
        };
        ui.create_node(NodeKind::Popover {
            side: PopoverSide::Bottom,
            on_dismiss: None,
            cursor_pos,
        })
    })
}

pub fn el_text(s: impl Into<String>) -> NodeId {
    with_ui(|ui| ui.create_node(NodeKind::Text(s.into())))
}

pub fn el_icon(name: impl Into<String>) -> NodeId {
    with_ui(|ui| ui.create_node(NodeKind::Icon(name.into())))
}

pub fn el_image(src: impl Into<String>) -> NodeId {
    with_ui(|ui| ui.create_node(NodeKind::Image(src.into())))
}

pub fn el_button(s: impl Into<String>) -> NodeId {
    with_ui(|ui| ui.create_node(NodeKind::Button(s.into())))
}

pub fn set_global_key_handler(handler: impl Fn(&str) -> bool + 'static) {
    with_ui(|ui| {
        ui.global_key_handler = Some(Rc::new(handler));
    });
}

pub fn set_scoped_key_handler(handler: impl Fn(&str) -> bool + 'static) {
    with_ui(|ui| {
        ui.scoped_key_handler = Some(Rc::new(handler));
    });
}

pub fn set_composer_key_handler(handler: impl Fn(&str) -> bool + 'static) {
    with_ui(|ui| {
        ui.composer_key_handler = Some(Rc::new(handler));
    });
}

pub fn clear_composer_key_handler() {
    with_ui(|ui| {
        ui.composer_key_handler = None;
    });
}

pub fn scroll_active_overlay_variant_into_view(variant: &str) {
    with_ui(|ui| {
        ui.scroll_overlay_variant_into_view(variant);
    });
}

pub fn focus_first_input() -> bool {
    with_ui(|ui| ui.focus_first_input_in_main())
}

pub fn clear_scoped_key_handler() {
    with_ui(|ui| {
        ui.scoped_key_handler = None;
    });
}

pub fn set_key_capture_handler(handler: impl Fn(&str) -> bool + 'static) {
    with_ui(|ui| {
        ui.key_capture_handler = Some(Rc::new(handler));
    });
}

pub fn clear_key_capture_handler() {
    with_ui(|ui| {
        ui.key_capture_handler = None;
    });
}

pub fn has_key_capture_handler() -> bool {
    with_ui(|ui| ui.key_capture_handler.is_some())
}

pub fn el_canvas(key: impl Into<String>, width: u32, height: u32) -> NodeId {
    with_ui(|ui| {
        ui.create_node(NodeKind::Canvas {
            key: key.into(),
            width,
            height,
        })
    })
}

pub fn el_input() -> NodeId {
    with_ui(|ui| {
        ui.create_node(NodeKind::Input(InputState {
            value: String::new(),
            placeholder: String::new(),
            caret: 0,
            selection_anchor: None,
            bound: None,
            on_submit: None,
        }))
    })
}

pub fn el_slot() -> NodeId {
    with_ui(|ui| ui.create_node(NodeKind::Slot))
}

/// Reactive `if` branch with automatic Owner Scope disposal.
pub fn mount_if(
    parent: NodeId,
    cond: impl Fn() -> bool + 'static,
    then_branch: impl Fn(NodeId) + 'static,
    else_branch: Option<Box<dyn Fn(NodeId)>>,
) -> NodeId {
    let anchor = el_slot();
    with_ui(|ui| ui.append_child(parent, anchor));

    let active_scope: Rc<RefCell<Option<ScopeId>>> = Rc::new(RefCell::new(None));
    let scope_for_cleanup = active_scope.clone();
    on_cleanup(move || {
        if let Some(old_scope) = scope_for_cleanup.borrow_mut().take() {
            dispose_scope(old_scope);
        }
    });
    let last_state: Rc<RefCell<Option<bool>>> = Rc::new(RefCell::new(None));

    create_effect(move || {
        let now = cond();
        if *last_state.borrow() == Some(now) {
            return;
        }
        *last_state.borrow_mut() = Some(now);

        if let Some(old_scope) = active_scope.borrow_mut().take() {
            dispose_scope(old_scope);
        }
        with_ui(|ui| ui.clear_children(anchor));

        let scope = create_scope();
        *active_scope.borrow_mut() = Some(scope);
        with_scope(scope, || {
            on_cleanup(move || {
                with_ui(|ui| ui.clear_children(anchor));
            });
            if now {
                then_branch(anchor);
            } else if let Some(ref eb) = else_branch {
                eb(anchor);
            }
        });
    });

    anchor
}

/// Reactive `for` loop with automatic Owner Scope disposal.
pub fn mount_for<T: 'static>(
    parent: NodeId,
    items: impl Fn() -> Vec<T> + 'static,
    render_item: impl Fn(NodeId, T) + 'static,
) -> NodeId {
    let anchor = el_slot();
    with_ui(|ui| ui.append_child(parent, anchor));

    let active_scope: Rc<RefCell<Option<ScopeId>>> = Rc::new(RefCell::new(None));
    let scope_for_cleanup = active_scope.clone();
    on_cleanup(move || {
        if let Some(old_scope) = scope_for_cleanup.borrow_mut().take() {
            dispose_scope(old_scope);
        }
    });

    create_effect(move || {
        let list = items();
        if let Some(old_scope) = active_scope.borrow_mut().take() {
            dispose_scope(old_scope);
        }
        with_ui(|ui| ui.clear_children(anchor));

        let scope = create_scope();
        *active_scope.borrow_mut() = Some(scope);
        with_scope(scope, || {
            on_cleanup(move || {
                with_ui(|ui| ui.clear_children(anchor));
            });
            for item in list {
                render_item(anchor, item);
            }
        });
    });

    anchor
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        compute_layout, read_canvas_rgba, reset_runtime, update_canvas_rgba, ApproxTextMeasurer,
        Size, StylePatch, StyleRule, StyleSheet,
    };

    fn get_input_text(ui: &UiTree, id: NodeId) -> String {
        match &ui.nodes[id].kind {
            NodeKind::Input(st) => st.value.clone(),
            _ => String::new(),
        }
    }

    #[test]
    fn input_rich_editing_clipboard_selection_and_tab_focus() {
        reset_runtime();
        reset_ui();

        let root = el_col();
        let inp1 = el_input();
        let inp2 = el_input();
        with_ui(|ui| {
            ui.root = Some(root);
            ui.append_child(root, inp1);
            ui.append_child(root, inp2);
            ui.focused_node = Some(inp1);
            ui.nodes[inp1].focused = true;

            ui.handle_key(KeyAction::Text("hello world".into()));
            assert_eq!(get_input_text(ui, inp1), "hello world");

            // Word jump left + select all + copy + cut + paste
            ui.handle_key(KeyAction::WordLeft);
            ui.handle_key(KeyAction::SelectAll);
            ui.handle_key(KeyAction::Copy);
            ui.handle_key(KeyAction::Cut);
            assert_eq!(get_input_text(ui, inp1), "");
            let clip = crate::read_clipboard();
            assert_eq!(clip, "hello world");
            ui.handle_key(KeyAction::Paste(clip));
            assert_eq!(get_input_text(ui, inp1), "hello world");

            // Shift+Enter inserts newline
            ui.handle_key(KeyAction::End);
            ui.handle_key(KeyAction::ShiftEnter);
            ui.handle_key(KeyAction::Text("!".into()));
            assert_eq!(get_input_text(ui, inp1), "hello world\n!");

            // Tab cycles focus to second input
            ui.handle_key(KeyAction::Tab);
            assert_eq!(ui.focused_node, Some(inp2));
        });
    }

    #[test]
    fn canvas_rgba_updates_and_scrollbar_drag_scrolls() {
        reset_runtime();
        reset_ui();

        let rgba = vec![255u8; 16 * 16 * 4];
        update_canvas_rgba("test-surface", 16, 16, rgba);
        let (ver, w, h, buf) = read_canvas_rgba("test-surface").expect("canvas exists");
        assert!(ver >= 1 && w == 16 && h == 16 && buf.len() == 16 * 16 * 4);

        let root = el_col();
        let sc = el_scroll();
        let tall = el_col();
        with_ui(|ui| {
            ui.root = Some(root);
            ui.register_sheet(StyleSheet {
                rules: vec![
                    StyleRule {
                        class: "t::sc",
                        base: StylePatch {
                            w: Some(Size::Px(200.0)),
                            h: Some(Size::Px(100.0)),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                    StyleRule {
                        class: "t::tall",
                        base: StylePatch {
                            w: Some(Size::Px(200.0)),
                            h: Some(Size::Px(500.0)),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                ],
            });
            ui.add_class(sc, "t::sc");
            ui.add_class(tall, "t::tall");
            ui.append_child(sc, tall);
            ui.append_child(root, sc);
            compute_layout(ui, 200.0, 100.0, &ApproxTextMeasurer);
            // Drag on right-edge scrollbar track (x = 197, y = 10 -> y = 50)
            ui.handle_pointer_down(197.0, 10.0);
            ui.handle_pointer_move(197.0, 50.0);
            ui.handle_pointer_up(197.0, 50.0);
            let sy = match ui.nodes[sc].kind {
                NodeKind::Scroll { scroll_y, .. } => scroll_y,
                _ => 0.0,
            };
            assert!(sy > 100.0, "dragging scrollbar thumb should scroll, got {sy}");
        });
    }

    #[test]
    fn pointer_capture_hits_canvas_and_fires_down_move_up() {
        reset_ui();
        let root = el_col();
        let canvas = el_canvas("drag-test", 300, 200);
        let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::<(PointerEventKind, i32, i32)>::new()));
        let log_c = log.clone();
        with_ui(|ui| {
            ui.root = Some(root);
            ui.append_child(root, canvas);
            ui.set_on_pointer(canvas, move |kind, lx, ly| {
                log_c.borrow_mut().push((kind, lx.round() as i32, ly.round() as i32));
            });
            compute_layout(ui, 400.0, 300.0, &ApproxTextMeasurer);
            let r = ui.nodes[canvas].rect;
            assert_eq!((r.w, r.h), (300.0, 200.0));
            assert_eq!(ui.hit_test(r.x + 40.0, r.y + 50.0), Some(canvas));
        });
        let r = with_ui(|ui| ui.nodes[canvas].rect);
        let (chg, cb_down) = with_ui(|ui| ui.handle_pointer_down(r.x + 40.0, r.y + 50.0));
        assert!(chg);
        cb_down.expect("down callback")();
        let (chg_m, cb_move) = with_ui(|ui| ui.handle_pointer_move_drag(r.x + 120.0, r.y + 90.0));
        assert!(chg_m);
        cb_move.expect("move callback")();
        let cb_up = with_ui(|ui| ui.handle_pointer_up(r.x + 120.0, r.y + 90.0));
        cb_up.expect("up callback")();
        assert_eq!(
            *log.borrow(),
            vec![
                (PointerEventKind::Down, 40, 50),
                (PointerEventKind::Move, 120, 90),
                (PointerEventKind::Up, 120, 90),
            ]
        );
    }

    #[test]
    fn mobile_viewport_breakpoint_and_touch_scroll_cancel_press() {
        reset_ui();
        let widths = std::rc::Rc::new(std::cell::RefCell::new(Vec::<(f32, bool)>::new()));
        let w_c = widths.clone();
        crate::on_viewport_resize(move |w, _h| {
            w_c.borrow_mut().push((w, crate::is_mobile_viewport()));
        });
        crate::set_viewport_size(390.0, 844.0);
        assert!(crate::is_mobile_viewport());
        assert_eq!(crate::viewport_size(), (390.0, 844.0));

        // Verify touch press -> cancel on scroll -> finger scroll moves Scroll node
        let root = el_col();
        let sc = el_scroll();
        let btn = el_button("Tap me");
        let tall = el_col();
        let clicked = std::rc::Rc::new(std::cell::Cell::new(false));
        let clk_c = clicked.clone();
        with_ui(|ui| {
            ui.root = Some(root);
            ui.register_sheet(StyleSheet {
                rules: vec![
                    StyleRule {
                        class: "m::sc",
                        base: StylePatch {
                            w: Some(Size::Px(390.0)),
                            h: Some(Size::Px(400.0)),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                    StyleRule {
                        class: "m::tall",
                        base: StylePatch {
                            w: Some(Size::Px(390.0)),
                            h: Some(Size::Px(1200.0)),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                ],
            });
            ui.add_class(sc, "m::sc");
            ui.add_class(tall, "m::tall");
            ui.set_on_press(btn, move || clk_c.set(true));
            ui.append_child(sc, btn);
            ui.append_child(sc, tall);
            ui.append_child(root, sc);
            compute_layout(ui, 390.0, 844.0, &ApproxTextMeasurer);
            ui.handle_pointer_down(100.0, 10.0);
            assert!(!ui.has_pointer_capture());
            // Finger turns into vertical scroll: cancel active press so release won't accidentally tap!
            ui.cancel_active_press();
            assert!(ui.handle_scroll(100.0, 100.0, -180.0));
            let sy = match ui.nodes[sc].kind {
                NodeKind::Scroll { scroll_y, .. } => scroll_y,
                _ => 0.0,
            };
            assert!((sy - 180.0).abs() < 1.0, "touch scroll should advance scroll_y to 180, got {sy}");
        });
        assert!(!clicked.get(), "cancelled press must not fire button click");

        crate::set_viewport_size(1280.0, 720.0);
        assert!(!crate::is_mobile_viewport());
        assert_eq!(*widths.borrow(), vec![(390.0, true), (1280.0, false)]);
    }

    #[test]
    fn popover_blocks_group_hover_leak_from_parent() {
        reset_ui();
        let root = el_col();
        let row = el_row();
        let pop = el_popover();
        let card = el_col();
        let badge = el_button("Customize");
        with_ui(|ui| {
            ui.root = Some(root);
            ui.append_child(card, badge);
            ui.append_child(pop, card);
            ui.append_child(row, pop);
            ui.append_child(root, row);

            // Hovering the parent userlist row must NOT leak group_hover into the popover card
            ui.nodes[row].hovered = true;
            assert!(
                !ui.ancestor_is_hovered(badge),
                "Hover on underlying row must not leak across NodeKind::Popover boundary"
            );

            // Hovering the popover card itself MUST activate group_hover for children inside it
            ui.nodes[card].hovered = true;
            assert!(
                ui.ancestor_is_hovered(badge),
                "Hover inside popover card must activate group_hover for its children"
            );
        });
    }

    #[test]
    fn popover_fit_scroll_never_phantom_scrolls_or_latches_pin_bottom() {
        reset_ui();
        let root = el_col();
        let anchor = el_col();
        let pop = el_popover();
        let sc = el_scroll();
        let body = el_col();
        let mut texts = Vec::new();
        for i in 0..8 {
            texts.push(el_text(format!("Notification item {i}")));
        }
        with_ui(|ui| {
            ui.root = Some(root);
            ui.register_sheet(StyleSheet {
                rules: vec![
                    StyleRule {
                        class: "t::pop",
                        base: StylePatch {
                            w: Some(Size::Px(384.0)),
                            max_h: Some(480.0),
                            pad: Some(crate::Edges::all(8.0)),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                    StyleRule {
                        class: "t::sc",
                        base: StylePatch {
                            w: Some(Size::Fill),
                            max_h: Some(464.0),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                    StyleRule {
                        class: "t::body",
                        base: StylePatch {
                            w: Some(Size::Fill),
                            gap: Some(6.0),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                    StyleRule {
                        class: "t::tall_item",
                        base: StylePatch {
                            w: Some(Size::Fill),
                            h: Some(Size::Px(80.0)),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                ],
            });
            ui.add_class(pop, "t::pop");
            ui.add_class(sc, "t::sc");
            ui.add_class(body, "t::body");
            for &t in &texts {
                ui.append_child(body, t);
            }
            ui.append_child(sc, body);
            ui.append_child(pop, sc);
            ui.append_child(anchor, pop);
            ui.append_child(root, anchor);

            // 1. Short content (well under max_h=464): Fit Scroll must grow to actual_full
            //    so max_scroll == 0 and wheel events do NOT clip the top item!
            compute_layout(ui, 1280.0, 800.0, &ApproxTextMeasurer);
            let (sy, ch, rect_h) = match ui.nodes[sc].kind {
                NodeKind::Scroll {
                    scroll_y,
                    content_h,
                    ..
                } => (scroll_y, content_h, ui.nodes[sc].rect.h),
                _ => unreachable!(),
            };
            assert!(
                (ch - rect_h).abs() < 1.0,
                "Fit scroll under max_h must match content_h ({ch}) == rect.h ({rect_h})"
            );
            assert!(sy.abs() < 0.1, "scroll_y should start at 0, got {sy}");
            let r = ui.nodes[sc].rect;
            assert!(
                !ui.handle_scroll(r.x + 20.0, r.y + 20.0, -40.0),
                "Short popover scroll must not scroll when content fits inside max_h"
            );

            // 2. Tall content (exceeds max_h=464): must clamp at 464, scroll smoothly to bottom,
            //    and NOT latch pin_bottom=true so subsequent content additions don't jump!
            for _ in 0..8 {
                let card = ui.mk_col();
                ui.add_class(card, "t::tall_item");
                ui.append_child(body, card);
            }
            compute_layout(ui, 1280.0, 800.0, &ApproxTextMeasurer);
            let r2 = ui.nodes[sc].rect;
            assert!(
                (r2.h - 464.0).abs() < 1.0,
                "Overflowing fit scroll must clamp at max_h=464, got {}",
                r2.h
            );
            assert!(ui.handle_scroll(r2.x + 20.0, r2.y + 20.0, -5000.0));
            let (sy2, pin2) = match ui.nodes[sc].kind {
                NodeKind::Scroll {
                    scroll_y,
                    pin_bottom,
                    ..
                } => (scroll_y, pin_bottom),
                _ => unreachable!(),
            };
            assert!(sy2 > 100.0, "Tall popover should scroll down, got {sy2}");
            assert!(
                !pin2,
                "Non-chat Scroll must never latch pin_bottom=true when scrolled to bottom"
            );
        });
    }

    #[test]
    fn channel_accent_cascades_to_main_pane_and_active_sidebar_row_only() {
        use crate::style::{accent_tokens_dark, Color, StylePatch, StyleRule, StyleSheet};
        reset_ui();
        let (devils_p, devils_fg) = accent_tokens_dark("#ce1126").unwrap();

        with_ui(|ui| {
            ui.register_sheet(StyleSheet {
                rules: vec![
                    StyleRule {
                        class: "t::prim_btn",
                        base: StylePatch {
                            bg: Some(Color::rgb(0x39, 0xff, 0x14)),
                            color: Some(Color::rgb(0x14, 0x14, 0x14)),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                    StyleRule {
                        class: "t::prim_soft",
                        base: StylePatch {
                            bg: Some(Color::rgba(0x39, 0xff, 0x14, 38)),
                            border_color: Some(Color::rgba(0x39, 0xff, 0x14, 128)),
                            color: Some(Color::rgb(0x39, 0xff, 0x14)),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    },
                ],
            });

            let root = ui.mk_row();
            ui.root = Some(root);

            // Active sidebar row + inactive sidebar row
            let active_row = ui.mk_row();
            ui.add_class(active_row, "HubSection::row");
            ui.set_variant(active_row, "active", true);
            let active_bar = ui.mk_col();
            ui.add_class(active_bar, "t::prim_btn");
            ui.append_child(active_row, active_bar);
            ui.append_child(root, active_row);

            let inactive_row = ui.mk_row();
            ui.add_class(inactive_row, "HubSection::row");
            let inactive_dot = ui.mk_col();
            ui.add_class(inactive_dot, "t::prim_btn");
            ui.append_child(inactive_row, inactive_dot);
            ui.append_child(root, inactive_row);

            // Main workflow pane with solid button + soft-tinted pill
            let wf_pane = ui.mk_col();
            ui.add_class(wf_pane, "WorkflowHost::pane");
            let wf_btn = ui.mk_row();
            ui.add_class(wf_btn, "t::prim_btn");
            let wf_btn_lbl = ui.mk_text("Follow");
            ui.append_child(wf_btn, wf_btn_lbl);
            let wf_pill = ui.mk_row();
            ui.add_class(wf_pill, "t::prim_soft");
            ui.append_child(wf_pane, wf_btn);
            ui.append_child(wf_pane, wf_pill);
            ui.append_child(root, wf_pane);

            ui.active_channel_accent = Some((devils_p, devils_fg));
            ui.resolve_all_styles();

            // Active sidebar row and workflow pane inherit Devils accent & preserve alpha
            assert_eq!(ui.nodes[active_bar].style.bg, devils_p);
            assert_eq!(ui.nodes[wf_btn].style.bg, devils_p);
            assert_eq!(ui.nodes[wf_btn].style.color, devils_fg);
            assert_eq!(ui.nodes[wf_btn_lbl].style.color, devils_fg);
            assert_eq!(
                ui.nodes[wf_pill].style.bg,
                Color::rgba(devils_p.r, devils_p.g, devils_p.b, 38)
            );
            assert_eq!(
                ui.nodes[wf_pill].style.border_color,
                Color::rgba(devils_p.r, devils_p.g, devils_p.b, 128)
            );
            assert_eq!(ui.nodes[wf_pill].style.color, devils_p);

            // Inactive row outside scope stays default Tawks green
            assert_eq!(ui.nodes[inactive_dot].style.bg, Color::rgb(0x39, 0xff, 0x14));

            // Clearing accent restores default green everywhere
            ui.active_channel_accent = None;
            ui.resolve_all_styles();
            assert_eq!(ui.nodes[wf_btn].style.bg, Color::rgb(0x39, 0xff, 0x14));
            assert_eq!(ui.nodes[wf_btn].style.color, Color::rgb(0x14, 0x14, 0x14));
        });
    }
}
