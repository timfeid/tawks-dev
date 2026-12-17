//! Single-process headless parity control server for Forma (`FORMA_PARITY_PORT=<port>`).
//!
//! Exposes the exact same 5-endpoint JSON/PNG protocol as Tauri's `--parity-harness`:
//!   - GET  /health
//!   - POST /resize      { width, height }
//!   - POST /navigate    { href, steps?, scroll_y?, wait_ms? }
//!   - GET  /snapshot    -> Normalized UI/Layout Tree + runtime health JSON
//!   - GET  /screenshot  -> Offscreen wgpu PNG bytes
//!   - POST /quit

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use forma_core::{
    compute_layout, set_reduced_motion, set_viewport_size, with_ui, Color, NodeId, NodeKind,
    PointerEventKind, UiTree,
};
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};

use crate::{
    block_on, emit_node, AnimState, FontSet, GlyphAtlas, ImageAtlas, QuadInstance, Uniforms,
    ATLAS_SIZE, IMAGE_ATLAS_SIZE,
};

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn color_hex(c: Color) -> String {
    if c.a == 0 {
        "transparent".into()
    } else if c.a == 255 {
        format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
    } else {
        format!("#{:02x}{:02x}{:02x}{:02x}", c.r, c.g, c.b, c.a)
    }
}

fn font_family_name(ff: forma_core::FontFamily) -> &'static str {
    match ff {
        forma_core::FontFamily::Sans => "sans",
        forma_core::FontFamily::Mono => "mono",
        forma_core::FontFamily::Brand => "brand",
    }
}

fn serialize_node_style(s: &forma_core::ComputedStyle, classes: &[&str]) -> String {
    let bw = s.border_widths;
    let lh = s.line_height.unwrap_or((s.font_size * 1.4).round());
    let cls_json: Vec<String> = classes.iter().map(|c| json_escape(c)).collect();
    format!(
        "{{\"font_size\":{:.1},\"font_weight\":{},\"line_height\":{:.1},\"font_family\":{},\"color\":{},\"bg_color\":{},\"opacity\":{:.2},\"border_widths\":[{:.1},{:.1},{:.1},{:.1}],\"border_color\":{},\"border_dashed\":{},\"radii\":[{:.1},{:.1},{:.1},{:.1}],\"pad\":[{:.1},{:.1},{:.1},{:.1}],\"gap\":{:.1},\"underline\":{},\"line_through\":{},\"italic\":{},\"has_shadow\":{},\"classes\":[{}]}}",
        s.font_size,
        s.font_weight,
        lh,
        json_escape(font_family_name(s.font_family)),
        json_escape(&color_hex(s.color)),
        json_escape(&color_hex(s.bg)),
        s.opacity,
        bw.top, bw.right, bw.bottom, bw.left,
        json_escape(&color_hex(s.border_color)),
        s.border_dashed,
        s.radius.tl, s.radius.tr, s.radius.br, s.radius.bl,
        s.pad.top, s.pad.right, s.pad.bottom, s.pad.left,
        s.gap,
        s.underline,
        s.strikethrough,
        s.italic,
        s.glow_radius > 0.5 && s.glow_color.a > 0,
        cls_json.join(","),
    )
}

fn platform_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "unknown"
    }
}

/// Parse simple flat JSON string/number/array fields without adding serde_json to forma-render.
fn extract_json_str(body: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let idx = body.find(&needle)?;
    let rest = &body[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = after[1..].chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(esc) = chars.next() {
                match esc {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    other => out.push(other),
                }
            }
        } else if c == '"' {
            return Some(out);
        } else {
            out.push(c);
        }
    }
    None
}

fn extract_json_f64(body: &str, key: &str) -> Option<f64> {
    let needle = format!("\"{key}\"");
    let idx = body.find(&needle)?;
    let rest = &body[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    let end = after
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(after.len());
    after[..end].parse::<f64>().ok()
}

fn extract_steps(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(idx) = body.find("\"steps\"") else {
        return out;
    };
    let rest = &body[idx..];
    let Some(open) = rest.find('[') else {
        return out;
    };
    let Some(close) = rest[open..].find(']') else {
        return out;
    };
    let slice = &rest[open + 1..open + close];
    // Supports either `["open_search"]` or `[{"action":"open_search","target":"..."}]`
    if slice.contains("\"action\"") {
        for part in slice.split('{').skip(1) {
            if let Some(act) = extract_json_str(part, "action") {
                if let Some(target) = extract_json_str(part, "target") {
                    out.push(format!("{act}:{target}"));
                } else {
                    out.push(act);
                }
            }
        }
    } else {
        for part in slice.split(',') {
            let trimmed = part.trim().trim_matches('"');
            if !trimmed.is_empty() {
                out.push(trimmed.to_string());
            }
        }
    }
    out
}

fn set_primary_scroll(target_y: f32) {
    with_ui(|ui| {
        let mut best: Option<(NodeId, f32)> = None;
        for (id, node) in ui.nodes.iter() {
            if let NodeKind::Scroll { content_h, .. } = node.kind {
                if node.rect.w > 200.0 && node.rect.h > 200.0 && content_h > node.rect.h + 4.0 {
                    let area = node.rect.w * node.rect.h;
                    if best.map(|(_, a)| area > a).unwrap_or(true) {
                        best = Some((id, area));
                    }
                }
            }
        }
        if let Some((id, _)) = best {
            let h = ui.nodes[id].rect.h;
            if let NodeKind::Scroll {
                ref mut scroll_y,
                content_h,
                ..
            } = ui.nodes[id].kind
            {
                let max_y = (content_h - h).max(0.0);
                *scroll_y = target_y.clamp(0.0, max_y);
            }
            ui.dirty = true;
        }
    });
}

fn dismiss_open_overlays_and_hover() {
    let dismiss_cbs: Vec<std::rc::Rc<dyn Fn()>> = with_ui(|ui| {
        ui.handle_pointer_move(-1.0, -1.0);
        ui.set_focus(None);
        let mut cbs = Vec::new();
        for &ov in &ui.overlays {
            if let Some(node) = ui.nodes.get(ov) {
                match &node.kind {
                    NodeKind::Overlay { on_dismiss: Some(cb) }
                    | NodeKind::Popover { on_dismiss: Some(cb), .. } => {
                        cbs.push(cb.clone());
                    }
                    _ => {}
                }
            }
        }
        cbs
    });
    for cb in dismiss_cbs {
        cb();
    }
}

fn find_text_node_in_region(
    ui: &UiTree,
    needle: &str,
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
) -> Option<NodeId> {
    let needle_l = needle.trim().to_ascii_lowercase();
    ui.nodes.iter().find_map(|(id, n)| {
        if n.rect.w < 0.5 || n.rect.h < 0.5 {
            return None;
        }
        if n.rect.x < min_x || n.rect.x > max_x || n.rect.y < min_y || n.rect.y > max_y {
            return None;
        }
        match &n.kind {
            NodeKind::Text(s) | NodeKind::Button(s)
                if s.trim().eq_ignore_ascii_case(&needle_l) =>
            {
                Some(id)
            }
            _ => None,
        }
    })
}

fn click_node_ancestor(target_id: NodeId) -> bool {
    enum Hit {
        Press(std::rc::Rc<dyn Fn()>),
        Ptr(std::rc::Rc<dyn Fn(PointerEventKind, f32, f32)>),
    }
    let act = with_ui(|ui| {
        let mut cur = Some(target_id);
        while let Some(id) = cur {
            if let Some(cb) = ui.nodes[id].on_press.clone() {
                return Some(Hit::Press(cb));
            }
            if let Some(cb) = ui.nodes[id].on_pointer.clone() {
                return Some(Hit::Ptr(cb));
            }
            cur = ui.nodes[id].parent;
        }
        None
    });
    match act {
        Some(Hit::Press(cb)) => {
            cb();
            true
        }
        Some(Hit::Ptr(cb)) => {
            cb(PointerEventKind::Down, 4.0, 4.0);
            cb(PointerEventKind::Up, 4.0, 4.0);
            true
        }
        None => false,
    }
}

fn click_text_in_tree(needle: &str) -> bool {
    let target = with_ui(|ui| find_text_node_in_region(ui, needle, -1e6, 1e6, -1e6, 1e6));
    target.is_some_and(click_node_ancestor)
}

fn click_user_in_userlist(needle: &str, vw: u32) -> bool {
    let min_x = (vw as f32 - 290.0).max(0.0);
    let target = with_ui(|ui| find_text_node_in_region(ui, needle, min_x, vw as f32, 0.0, 1e6));
    target.is_some_and(click_node_ancestor)
}

fn right_click_user_in_userlist(needle: &str, vw: u32) -> bool {
    let min_x = (vw as f32 - 290.0).max(0.0);
    let cb = with_ui(|ui| {
        let tid = find_text_node_in_region(ui, needle, min_x, vw as f32, 0.0, 1e6)?;
        let r = ui.nodes[tid].rect;
        ui.last_pointer = (r.x + r.w * 0.5, r.y + r.h * 0.5);
        let mut cur = Some(tid);
        while let Some(id) = cur {
            if let Some(cb) = ui.nodes[id].on_context_menu.clone() {
                return Some(cb);
            }
            cur = ui.nodes[id].parent;
        }
        None
    });
    if let Some(cb) = cb {
        cb();
        true
    } else {
        false
    }
}

fn click_userlist_filter(vw: u32, vh: u32) -> bool {
    let min_x = (vw as f32 - 290.0).max(0.0);
    let min_y = (vh as f32 - 58.0).max(0.0);
    let target = with_ui(|ui| {
        ui.nodes.iter().find_map(|(id, n)| match &n.kind {
            NodeKind::Text(s)
                if n.rect.x >= min_x
                    && n.rect.y >= min_y
                    && (s.eq_ignore_ascii_case("All members") || s.ends_with("groups") || s.ends_with("group")) =>
            {
                Some(id)
            }
            _ => None,
        })
    });
    target.is_some_and(click_node_ancestor)
}

fn click_profile_footer_menu(vh: u32) -> bool {
    let min_y = (vh as f32 - 54.0).max(0.0);
    let target = with_ui(|ui| {
        ui.nodes.iter().find_map(|(id, n)| match &n.kind {
            NodeKind::Text(s)
                if n.rect.x < 240.0
                    && n.rect.y >= min_y
                    && (s.starts_with("Rank ") || s.starts_with("Guest ")) =>
            {
                Some(id)
            }
            _ => None,
        })
    });
    target.is_some_and(click_node_ancestor)
}

fn hover_user_in_userlist(needle: &str, vw: u32) -> bool {
    let min_x = (vw as f32 - 290.0).max(0.0);
    with_ui(|ui| {
        let Some(tid) = find_text_node_in_region(ui, needle, min_x, vw as f32, 0.0, 1e6) else {
            return false;
        };
        let r = ui.nodes[tid].rect;
        ui.handle_pointer_move(r.x + r.w * 0.5, r.y + r.h * 0.5);
        true
    })
}

fn click_notifications_bell() -> bool {
    let target = with_ui(|ui| {
        ui.nodes.iter().find_map(|(id, n)| match &n.kind {
            NodeKind::Icon(name)
                if name == "bell" && n.rect.x >= 260.0 && n.rect.x <= 360.0 && n.rect.y < 90.0 =>
            {
                Some(id)
            }
            _ => None,
        })
    });
    target.is_some_and(click_node_ancestor)
}

fn click_open_replies(vw: u32) -> bool {
    let max_x = (vw as f32 - 280.0).max(360.0);
    // Prefer clicking an existing "N reply / replies" link if present, otherwise click the last message's `messages-square` thread button!
    let target = with_ui(|ui| {
        let link = ui.nodes.iter().find_map(|(id, n)| match &n.kind {
            NodeKind::Text(s)
                if n.rect.x >= 352.0
                    && n.rect.x <= max_x
                    && n.rect.h > 0.0
                    && (s.ends_with(" reply") || s.ends_with(" replies")) =>
            {
                Some(id)
            }
            _ => None,
        });
        if link.is_some() {
            return link;
        }
        // Fallback: bottom-most `messages-square` icon inside ChatPane timeline
        ui.nodes
            .iter()
            .filter_map(|(id, n)| match &n.kind {
                NodeKind::Icon(name)
                    if name == "messages-square"
                        && n.rect.x >= 352.0
                        && n.rect.x <= max_x
                        && n.rect.y > 70.0 =>
                {
                    Some((id, n.rect.y))
                }
                _ => None,
            })
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(id, _)| id)
    });
    target.is_some_and(click_node_ancestor)
}

fn hover_text_in_tree(needle: &str) -> bool {
    with_ui(|ui| {
        let Some(tid) = find_text_node_in_region(ui, needle, -1e6, 1e6, -1e6, 1e6) else {
            return false;
        };
        let r = ui.nodes[tid].rect;
        ui.handle_pointer_move(r.x + r.w * 0.5, r.y + r.h * 0.5);
        true
    })
}

/// Export the Forma `UiTree` in the EXACT same Normalized UI Tree JSON schema as Tauri's `parity-harness.ts`.
pub fn serialize_ui_snapshot(ui: &UiTree, url: &str, vw: u32, vh: u32) -> String {
    let mut landmarks = Vec::new();
    let mut nodes_json = Vec::new();
    let mut elements_json = Vec::new();
    let mut loading_indicators: usize = 0;

    // Determine primary scroll container metrics
    let mut scroll_y_out = 0.0f32;
    let mut content_h_out = vh as f32;
    let mut max_y_out = 0.0f32;
    let mut best_scroll_area = 0.0f32;

    // If an opaque full-screen Overlay (e.g. Settings) is mounted, restrict node collection
    // to its visible subtree so occluded background shell nodes are not included.
    // Translucent modal backdrops (e.g. Cmd+K SearchModal) keep the dimmed shell visible just like Tauri.
    let mut visible_ids: Option<std::collections::HashSet<NodeId>> = None;
    let mut fullscreen_overlay: Option<NodeId> = None;
    for (id, node) in ui.nodes.iter() {
        if matches!(node.kind, NodeKind::Overlay { .. })
            && node.rect.w >= (vw as f32) * 0.8
            && node.rect.h >= (vh as f32) * 0.8
            && node.style.bg.a >= 245
        {
            fullscreen_overlay = Some(id);
        }
    }
    if let Some(ov_id) = fullscreen_overlay {
        let mut set = std::collections::HashSet::new();
        let mut stack = vec![ov_id];
        while let Some(cur) = stack.pop() {
            if set.insert(cur) {
                if let Some(n) = ui.nodes.get(cur) {
                    for &ch in &n.children {
                        stack.push(ch);
                    }
                }
            }
        }
        visible_ids = Some(set);
    }

    let compute_clip = |id: NodeId| -> (f32, f32, f32, f32) {
        let mut x0 = 0.0f32;
        let mut y0 = 0.0f32;
        let mut x1 = vw as f32;
        let mut y1 = vh as f32;
        let mut cur = ui.nodes.get(id).and_then(|n| n.parent);
        while let Some(pid) = cur {
            let Some(pn) = ui.nodes.get(pid) else {
                break;
            };
            let clips = matches!(pn.kind, NodeKind::Scroll { .. })
                || matches!(pn.style.overflow, forma_core::Overflow::Clip);
            if clips && pn.rect.w > 0.0 && pn.rect.h > 0.0 {
                x0 = x0.max(pn.rect.x);
                y0 = y0.max(pn.rect.y);
                x1 = x1.min(pn.rect.x + pn.rect.w);
                y1 = y1.min(pn.rect.y + pn.rect.h);
            }
            // Popovers & Overlays render in a viewport-level portal layer, so ancestor Scroll/Clip
            // containers (e.g. Userlist::Scroll clipping a side="left" ProfileCard) do NOT clip them!
            if matches!(pn.kind, NodeKind::Popover { .. } | NodeKind::Overlay { .. }) {
                break;
            }
            cur = pn.parent;
        }
        (x0, y0, x1, y1)
    };

    // Collect opaque floating overlay/popout cards (`bg.a >= 240`) so text nodes painted underneath
    // them (e.g. Chat toolbar behind Thread popout or Linkup tiles behind Notification popout) are
    // not falsely exported as visible/overlapping, matching Tauri's `elementFromPoint` check.
    let mut occluders: Vec<(forma_core::Rect, std::collections::HashSet<NodeId>)> = Vec::new();
    for (id, node) in ui.nodes.iter() {
        let is_floating_card = matches!(node.kind, NodeKind::Popover { .. })
            || node
                .classes
                .iter()
                .any(|c| matches!(*c, "pop::card" | "ChatPane::thread_popout"));
        if is_floating_card
            && node.style.bg.a >= 240
            && node.rect.w >= 100.0
            && node.rect.h >= 50.0
        {
            let mut desc = std::collections::HashSet::new();
            let mut st = vec![id];
            while let Some(cur) = st.pop() {
                if desc.insert(cur) {
                    if let Some(n) = ui.nodes.get(cur) {
                        for &ch in &n.children {
                            st.push(ch);
                        }
                    }
                }
            }
            occluders.push((node.rect, desc));
        }
    }

    for (id, node) in ui.nodes.iter() {
        if let Some(ref vis) = visible_ids {
            if !vis.contains(&id) {
                continue;
            }
        }
        let r = node.rect;
        if let NodeKind::Scroll {
            scroll_y,
            content_h,
            ..
        } = node.kind
        {
            if r.w > 200.0 && r.h > 200.0 && content_h > r.h + 4.0 {
                let area = r.w * r.h;
                if area > best_scroll_area {
                    best_scroll_area = area;
                    scroll_y_out = scroll_y;
                    content_h_out = content_h;
                    max_y_out = (content_h - r.h).max(0.0);
                }
            }
        }

        // Landmarks by canonical class names
        for &cls in &node.classes {
            let role = match cls {
                "App::ticker_host" => Some("topbar"),
                "DmRail::rail" => Some("dm_rail"),
                "ChannelSidebar::sidebar" => Some("sidebar"),
                "App::left_column" => Some("left_column"),
                "Userlist::panel" => Some("userlist"),
                "App::footer_dock" => Some("footer"),
                "WorkflowHost::pane" | "ChatPane::pane" | "StoreView::shell" => Some("main"),
                _ => None,
            };
            if let Some(role) = role {
                if r.w > 0.0 && r.h > 0.0 {
                    landmarks.push(format!(
                        "{{\"role\":{},\"rect\":{{\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1}}}}}",
                        json_escape(role),
                        r.x,
                        r.y,
                        r.w,
                        r.h
                    ));
                }
            }
        }

        if r.w < 1.0 || r.h < 1.0 {
            continue;
        }
        let (cx0, cy0, cx1, cy1) = compute_clip(id);
        let vx0 = r.x.max(cx0);
        let vy0 = r.y.max(cy0);
        let vx1 = (r.x + r.w).min(cx1);
        let vy1 = (r.y + r.h).min(cy1);
        if vx1 - vx0 < 2.0 || vy1 - vy0 < 2.0 {
            continue;
        }
        // Skip nodes that are mostly clipped outside their scroll viewport (e.g. half-cut behind sticky footer)
        let vis_frac = ((vx1 - vx0) * (vy1 - vy0)) / (r.w * r.h).max(1.0);
        if vis_frac < 0.25 {
            continue;
        }
        let r = forma_core::Rect {
            x: vx0,
            y: vy0,
            w: vx1 - vx0,
            h: vy1 - vy0,
        };

        let interactive = node.on_press.is_some() || node.on_pointer.is_some();
        let color = color_hex(node.style.color);
        let bg = color_hex(node.style.bg);
        let fsize = node.style.font_size;
        let style_str = serialize_node_style(&node.style, &node.classes);

        // Emit styled boxes/containers to `elements` for DevTools-style computed-style auditing
        let is_container = matches!(
            node.kind,
            NodeKind::Row | NodeKind::Col | NodeKind::Stack | NodeKind::Scroll { .. }
        );
        if is_container
            && (node.style.bg.a > 0
                || (node.style.border_width > 0.0 && node.style.border_color.a > 0)
                || node.style.radius.tl > 0.0
                || node.style.glow_radius > 0.5
                || interactive)
        {
            elements_json.push(format!(
                "{{\"kind\":\"box\",\"text\":\"\",\"rect\":{{\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1}}},\"interactive\":{},\"style\":{}}}",
                r.x, r.y, r.w, r.h, interactive, style_str
            ));
        }

        match &node.kind {
            NodeKind::Text(s) => {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let cx = r.x + r.w * 0.5;
                let cy = r.y + r.h * 0.5;
                let occluded = occluders.iter().any(|(orect, desc)| {
                    !desc.contains(&id)
                        && cx >= orect.x
                        && cx <= orect.x + orect.w
                        && cy >= orect.y
                        && cy <= orect.y + orect.h
                });
                if occluded {
                    continue;
                }
                let clipped = node.intrinsic_w > r.w + 2.0 && node.wrapped_lines.len() <= 1;
                nodes_json.push(format!(
                    "{{\"kind\":\"text\",\"text\":{},\"rect\":{{\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1}}},\"font_size\":{:.1},\"color\":{},\"bg_color\":{},\"clipped\":{},\"interactive\":{},\"style\":{}}}",
                    json_escape(trimmed),
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    fsize,
                    json_escape(&color),
                    json_escape(&bg),
                    clipped,
                    interactive,
                    style_str
                ));
            }
            NodeKind::Button(s) => {
                nodes_json.push(format!(
                    "{{\"kind\":\"button\",\"text\":{},\"rect\":{{\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1}}},\"font_size\":{:.1},\"color\":{},\"bg_color\":{},\"clipped\":false,\"interactive\":true,\"style\":{}}}",
                    json_escape(s.trim()),
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    fsize,
                    json_escape(&color),
                    json_escape(&bg),
                    style_str
                ));
            }
            NodeKind::Input(inp) => {
                let txt = if inp.value.is_empty() {
                    &inp.placeholder
                } else {
                    &inp.value
                };
                nodes_json.push(format!(
                    "{{\"kind\":\"input\",\"text\":{},\"rect\":{{\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1}}},\"font_size\":{:.1},\"color\":{},\"bg_color\":{},\"clipped\":false,\"interactive\":true,\"style\":{}}}",
                    json_escape(txt),
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    fsize,
                    json_escape(&color),
                    json_escape(&bg),
                    style_str
                ));
            }
            NodeKind::Image(src) => {
                nodes_json.push(format!(
                    "{{\"kind\":\"image\",\"text\":\"\",\"src\":{},\"rect\":{{\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1}}},\"clipped\":false,\"interactive\":{}}}",
                    json_escape(src),
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    interactive
                ));
            }
            NodeKind::Icon(name) => {
                if name.contains("loader") {
                    loading_indicators += 1;
                }
                nodes_json.push(format!(
                    "{{\"kind\":\"icon\",\"text\":{},\"rect\":{{\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1}}},\"color\":{},\"clipped\":false,\"interactive\":{}}}",
                    json_escape(name),
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    json_escape(&color),
                    interactive
                ));
            }
            NodeKind::Canvas { key, .. } => {
                nodes_json.push(format!(
                    "{{\"kind\":\"canvas\",\"text\":{},\"rect\":{{\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1}}},\"clipped\":false,\"interactive\":{}}}",
                    json_escape(key),
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    interactive
                ));
            }
            NodeKind::Overlay { .. } | NodeKind::Popover { .. } => {
                nodes_json.push(format!(
                    "{{\"kind\":\"overlay\",\"text\":\"\",\"rect\":{{\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1}}},\"bg_color\":{},\"clipped\":false,\"interactive\":false}}",
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    json_escape(&bg)
                ));
                if matches!(node.kind, NodeKind::Overlay { .. })
                    && r.w >= (vw as f32) * 0.9
                    && r.h >= (vh as f32) * 0.9
                {
                    for &cid in &node.children {
                        if let Some(cn) = ui.nodes.get(cid) {
                            let cr = cn.rect;
                            if cr.w > 20.0
                                && cr.h > 20.0
                                && !(cr.w >= (vw as f32) * 0.9 && cr.h >= (vh as f32) * 0.9)
                            {
                                let cbg = color_hex(cn.style.bg);
                                nodes_json.push(format!(
                                    "{{\"kind\":\"overlay\",\"text\":\"\",\"rect\":{{\"x\":{:.1},\"y\":{:.1},\"w\":{:.1},\"h\":{:.1}}},\"bg_color\":{},\"clipped\":false,\"interactive\":false}}",
                                    cr.x,
                                    cr.y,
                                    cr.w,
                                    cr.h,
                                    json_escape(&cbg)
                                ));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    format!(
        "{{\"app\":\"forma\",\"platform\":{},\"url\":{},\"viewport\":{{\"w\":{},\"h\":{}}},\"scroll\":{{\"y\":{:.0},\"content_h\":{:.0},\"max_y\":{:.0}}},\"health\":{{\"console_errors\":[],\"page_errors\":[],\"failed_requests\":[],\"broken_images\":[],\"loading_indicators\":{}}},\"landmarks\":[{}],\"nodes\":[{}],\"elements\":[{}]}}",
        json_escape(platform_name()),
        json_escape(url),
        vw,
        vh,
        scroll_y_out,
        content_h_out,
        max_y_out,
        loading_indicators,
        landmarks.join(","),
        nodes_json.join(","),
        elements_json.join(",")
    )
}

/// Persistent single-process offscreen wgpu server for multi-page parity runs.
pub fn run_parity_server(
    port: u16,
    init_w: u32,
    init_h: u32,
    mount: impl FnOnce(),
) -> Result<(), String> {
    let mut cur_w = init_w.max(240);
    let mut cur_h = init_h.max(320);
    let mut current_url = "/".to_string();

    eprintln!("[forma-parity] initializing offscreen wgpu ({cur_w}x{cur_h})...");
    let instance = wgpu::Instance::default();
    let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .or_else(|_| {
        block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: true,
        }))
    })
    .map_err(|e| format!("headless adapter error: {e:?}"))?;
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
        .map_err(|e| format!("headless device error: {e:?}"))?;

    let format = wgpu::TextureFormat::Rgba8Unorm;
    let is_srgb = false;

    let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("forma_parity_uniforms"),
        size: std::mem::size_of::<Uniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let atlas_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("forma_parity_atlas"),
        size: wgpu::Extent3d {
            width: ATLAS_SIZE,
            height: ATLAS_SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let atlas_samp = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        ..Default::default()
    });
    let image_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("forma_parity_images"),
        size: wgpu::Extent3d {
            width: IMAGE_ATLAS_SIZE,
            height: IMAGE_ATLAS_SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let image_view = image_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let image_samp = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let mk_dummy_plane = |label: &str| {
        let t = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: 2, height: 2, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let v = t.create_view(&wgpu::TextureViewDescriptor::default());
        (t, v)
    };
    let (_vy_tex, vy_view) = mk_dummy_plane("forma_parity_vy");
    let (_vu_tex, vu_view) = mk_dummy_plane("forma_parity_vu");
    let (_vv_tex, vv_view) = mk_dummy_plane("forma_parity_vv");
    let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("forma_parity_bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 6,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 7,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("forma_parity_bg"),
        layout: &bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&atlas_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&atlas_samp),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&image_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::Sampler(&image_samp),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(&vy_view),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(&vu_view),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::TextureView(&vv_view),
            },
        ],
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("forma_parity_shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("forma_parity_pl"),
        bind_group_layouts: &[&bgl],
        push_constant_ranges: &[],
    });
    let instance_layout = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<QuadInstance>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &[
            wgpu::VertexAttribute { offset: 0, shader_location: 0, format: wgpu::VertexFormat::Float32x4 },
            wgpu::VertexAttribute { offset: 16, shader_location: 1, format: wgpu::VertexFormat::Float32x4 },
            wgpu::VertexAttribute { offset: 32, shader_location: 2, format: wgpu::VertexFormat::Float32x4 },
            wgpu::VertexAttribute { offset: 48, shader_location: 3, format: wgpu::VertexFormat::Float32x4 },
            wgpu::VertexAttribute { offset: 64, shader_location: 4, format: wgpu::VertexFormat::Float32x4 },
            wgpu::VertexAttribute { offset: 80, shader_location: 5, format: wgpu::VertexFormat::Float32x4 },
            wgpu::VertexAttribute { offset: 96, shader_location: 6, format: wgpu::VertexFormat::Float32x4 },
        ],
    };
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("forma_parity_pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[instance_layout],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    });

    eprintln!("[forma-parity] mounting UI tree...");
    set_reduced_motion(true);
    set_viewport_size(cur_w as f32, cur_h as f32);
    mount();

    let render_scale: f32 = std::env::var("FORMA_PARITY_SCALE")
        .ok()
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|v| *v >= 1.0 && *v <= 4.0)
        .unwrap_or(if cfg!(target_os = "macos") { 2.0 } else { 1.0 });
    eprintln!("[forma-parity] render scale = {render_scale:.2}x");

    let fonts = FontSet::load_system();
    let mut atlas = GlyphAtlas::new(&fonts);
    let mut images = ImageAtlas::new(None);
    let mut anims: HashMap<NodeId, AnimState> = HashMap::new();
    let mut instances: Vec<QuadInstance> = Vec::with_capacity(4096);

    let emit_frame = |w: u32,
                      h: u32,
                      atlas: &mut GlyphAtlas,
                      images: &mut ImageAtlas,
                      anims: &mut HashMap<NodeId, AnimState>,
                      instances: &mut Vec<QuadInstance>| {
        instances.clear();
        let mut dummy = false;
        let phys_w = (w as f32 * render_scale).round().max(1.0);
        let phys_h = (h as f32 * render_scale).round().max(1.0);
        let full_clip = [0.0, 0.0, phys_w, phys_h];
        with_ui(|ui| {
            compute_layout(ui, w as f32, h as f32, &fonts);
            ui.dirty = false;
            if let Some(root) = ui.root {
                emit_node(
                    ui, root, render_scale, 0.016, 0.0, true, is_srgb, &fonts, atlas, images,
                    anims, instances, &mut dummy, full_clip, false, 1.0, (0.0, 0.0), (0.0, 0.0),
                );
            }
            for &ov in &ui.overlays {
                emit_node(
                    ui, ov, render_scale, 0.016, 0.0, true, is_srgb, &fonts, atlas, images, anims,
                    instances, &mut dummy, full_clip, true, 1.0, (0.0, 0.0), (0.0, 0.0),
                );
            }
        });
    };

    let settle = |w: u32,
                  h: u32,
                  max_wait_ms: u64,
                  atlas: &mut GlyphAtlas,
                  images: &mut ImageAtlas,
                  anims: &mut HashMap<NodeId, AnimState>,
                  instances: &mut Vec<QuadInstance>|
     -> (u64, bool) {
        let start = Instant::now();
        let deadline = start + Duration::from_millis(max_wait_ms);
        let mut quiet_ticks = 0u32;
        forma_core::drain_ui_tasks();
        emit_frame(w, h, atlas, images, anims, instances);

        while Instant::now() < deadline {
            let ran_tasks = forma_core::drain_ui_tasks();
            let loaded_img = images.poll_loaded();
            let bg = forma_core::active_bg_count();
            let pending_imgs = images.has_pending();
            let dirty = with_ui(|ui| ui.dirty);

            if ran_tasks || loaded_img || dirty {
                emit_frame(w, h, atlas, images, anims, instances);
                quiet_ticks = 0;
            } else if bg == 0 && !pending_imgs {
                quiet_ticks += 1;
                if quiet_ticks >= 3 {
                    return (start.elapsed().as_millis() as u64, false);
                }
            } else {
                quiet_ticks = 0;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        forma_core::drain_ui_tasks();
        images.poll_loaded();
        emit_frame(w, h, atlas, images, anims, instances);
        (start.elapsed().as_millis() as u64, true)
    };

    // Initial settle so startup hubs/session finish loading once.
    eprintln!("[forma-parity] running initial settle...");
    let (init_ms, init_to) = settle(cur_w, cur_h, 4000, &mut atlas, &mut images, &mut anims, &mut instances);
    eprintln!("[forma-parity] initial settle done in {init_ms}ms (timed_out={init_to})");

    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("failed to bind 127.0.0.1:{port}: {e}"))?;
    println!("FORMA_PARITY_READY port={port}");

    for incoming in listener.incoming() {
        let Ok(mut stream) = incoming else {
            continue;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
        let Ok((method, path, body)) = read_http_req(&mut stream) else {
            continue;
        };
        let clean = path.split('?').next().unwrap_or(&path);
        let body_str = String::from_utf8_lossy(&body);

        match (method.as_str(), clean) {
            ("GET", "/health") => {
                let resp = format!(
                    "{{\"ok\":true,\"app\":\"forma\",\"platform\":{}}}",
                    json_escape(platform_name())
                );
                let _ = write_http(&mut stream, 200, "application/json", resp.as_bytes());
            }
            ("POST", "/resize") => {
                cur_w = extract_json_f64(&body_str, "width")
                    .map(|v| v.max(240.0) as u32)
                    .unwrap_or(cur_w);
                cur_h = extract_json_f64(&body_str, "height")
                    .map(|v| v.max(320.0) as u32)
                    .unwrap_or(cur_h);
                set_viewport_size(cur_w as f32, cur_h as f32);
                let _ = settle(cur_w, cur_h, 1200, &mut atlas, &mut images, &mut anims, &mut instances);
                let resp = format!("{{\"ok\":true,\"width\":{cur_w},\"height\":{cur_h}}}");
                let _ = write_http(&mut stream, 200, "application/json", resp.as_bytes());
            }
            ("POST", "/navigate") => {
                let href = extract_json_str(&body_str, "href").unwrap_or_default();
                let steps = extract_steps(&body_str);
                let scroll_y = extract_json_f64(&body_str, "scroll_y").map(|v| v as f32);
                let wait_ms = extract_json_f64(&body_str, "wait_ms")
                    .map(|v| v.max(200.0) as u64)
                    .unwrap_or(6000);

                dismiss_open_overlays_and_hover();
                anims.clear();
                let nav_res = forma_core::invoke_parity_navigate(&href, &steps);
                match nav_res {
                    Ok(resolved) => {
                        current_url = if href.is_empty() { resolved } else { href };
                        let (settled_ms, timed_out) = settle(
                            cur_w,
                            cur_h,
                            wait_ms,
                            &mut atlas,
                            &mut images,
                            &mut anims,
                            &mut instances,
                        );
                        // Run post-render interactive steps (clicks, right-clicks, dropdowns, hovers).
                        for step in &steps {
                            let triggered = if let Some(lbl) = step.strip_prefix("click_text:") {
                                click_text_in_tree(lbl)
                            } else if let Some(u) = step.strip_prefix("click_user:") {
                                click_user_in_userlist(u, cur_w)
                            } else if let Some(u) = step.strip_prefix("right_click_user:") {
                                right_click_user_in_userlist(u, cur_w)
                            } else if step == "open_userlist_filter" {
                                click_userlist_filter(cur_w, cur_h)
                            } else if step == "open_profile_menu" {
                                click_profile_footer_menu(cur_h)
                            } else if step == "open_notifications" {
                                click_notifications_bell()
                            } else if step == "open_replies" {
                                let ok = click_open_replies(cur_w);
                                with_ui(|ui| {
                                    ui.handle_pointer_move(-1.0, -1.0);
                                    ui.set_focus(None);
                                });
                                ok
                            } else if step == "show_notification_popout" {
                                forma_core::invoke_parity_navigate(
                                    "",
                                    &["__post_show_notification_popout".to_string()],
                                )
                                .is_ok()
                            } else if let Some(u) = step.strip_prefix("hover_user:") {
                                hover_user_in_userlist(u, cur_w)
                            } else if let Some(lbl) = step.strip_prefix("hover_text:") {
                                hover_text_in_tree(lbl)
                            } else {
                                false
                            };
                            if triggered {
                                let _ = settle(
                                    cur_w,
                                    cur_h,
                                    2500,
                                    &mut atlas,
                                    &mut images,
                                    &mut anims,
                                    &mut instances,
                                );
                            }
                        }
                        if let Some(sy) = scroll_y {
                            set_primary_scroll(sy);
                            emit_frame(cur_w, cur_h, &mut atlas, &mut images, &mut anims, &mut instances);
                        }
                        let resp = format!(
                            "{{\"ok\":true,\"url\":{},\"settled_ms\":{},\"timed_out\":{}}}",
                            json_escape(&current_url),
                            settled_ms,
                            timed_out
                        );
                        let _ = write_http(&mut stream, 200, "application/json", resp.as_bytes());
                    }
                    Err(err) => {
                        let resp = format!("{{\"ok\":false,\"error\":{}}}", json_escape(&err));
                        let _ = write_http(&mut stream, 500, "application/json", resp.as_bytes());
                    }
                }
            }
            ("GET", "/snapshot") => {
                emit_frame(cur_w, cur_h, &mut atlas, &mut images, &mut anims, &mut instances);
                let snap = with_ui(|ui| serialize_ui_snapshot(ui, &current_url, cur_w, cur_h));
                let _ = write_http(&mut stream, 200, "application/json", snap.as_bytes());
            }
            ("GET", "/screenshot") => {
                emit_frame(cur_w, cur_h, &mut atlas, &mut images, &mut anims, &mut instances);
                let phys_w = ((cur_w as f32) * render_scale).round().max(1.0) as u32;
                let phys_h = ((cur_h as f32) * render_scale).round().max(1.0) as u32;
                match render_png_bytes(
                    &device,
                    &queue,
                    &pipeline,
                    &bind_group,
                    &uniform_buf,
                    &atlas_tex,
                    &image_tex,
                    &mut atlas,
                    &mut images,
                    &instances,
                    phys_w,
                    phys_h,
                    format,
                ) {
                    Ok(png) => {
                        let _ = write_http(&mut stream, 200, "image/png", &png);
                    }
                    Err(err) => {
                        let resp = format!("{{\"error\":{}}}", json_escape(&err));
                        let _ = write_http(&mut stream, 500, "application/json", resp.as_bytes());
                    }
                }
            }
            ("POST", "/quit") => {
                let _ = write_http(&mut stream, 200, "application/json", b"{\"ok\":true}");
                break;
            }
            _ => {
                let _ = write_http(&mut stream, 404, "application/json", b"{\"error\":\"not_found\"}");
            }
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn render_png_bytes(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
    uniform_buf: &wgpu::Buffer,
    atlas_tex: &wgpu::Texture,
    image_tex: &wgpu::Texture,
    atlas: &mut GlyphAtlas,
    images: &mut ImageAtlas,
    instances: &[QuadInstance],
    w: u32,
    h: u32,
    format: wgpu::TextureFormat,
) -> Result<Vec<u8>, String> {
    crate::upload_glyph_atlas_blits(queue, atlas_tex, atlas);
    crate::upload_image_atlas_blits(queue, image_tex, images);
    for up in images.take_direct_uploads() {
        if up.w == 0 || up.h == 0 || up.stride_w == 0 {
            continue;
        }
        let req_len = (((up.h - 1) * up.stride_w + up.w) * 4) as usize;
        if req_len <= up.data.len() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: image_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: up.x, y: up.y, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                &up.data[..req_len],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(up.stride_w * 4),
                    rows_per_image: Some(up.h),
                },
                wgpu::Extent3d {
                    width: up.w,
                    height: up.h,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    let uniforms = Uniforms {
        viewport: [w as f32, h as f32],
        time: 0.5,
        reduced_motion: 1.0,
    };
    queue.write_buffer(uniform_buf, 0, bytemuck::bytes_of(&uniforms));

    let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("forma_parity_instances"),
        size: (instances.len().max(1) * std::mem::size_of::<QuadInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    if !instances.is_empty() {
        queue.write_buffer(&instance_buf, 0, bytemuck::cast_slice(instances));
    }

    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("forma_parity_target"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());

    let unpadded_bpr = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bpr = unpadded_bpr.div_ceil(align) * align;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("forma_parity_staging"),
        size: (padded_bpr as u64) * (h as u64),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("forma_parity_encoder"),
    });
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("forma_parity_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        if !instances.is_empty() {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind_group, &[]);
            pass.set_vertex_buffer(0, instance_buf.slice(..));
            pass.draw(0..6, 0..instances.len() as u32);
        }
    }
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(std::iter::once(encoder.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res);
    });
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    rx.recv()
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:?}"))?;

    let mapped = slice.get_mapped_range();
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let src_row = &mapped[(y * padded_bpr) as usize..(y * padded_bpr + unpadded_bpr) as usize];
        let dst_row = &mut rgba[(y * unpadded_bpr) as usize..((y + 1) * unpadded_bpr) as usize];
        dst_row.copy_from_slice(src_row);
        for x in 0..w as usize {
            dst_row[x * 4 + 3] = 255;
        }
    }
    drop(mapped);
    staging.unmap();

    let mut png_bytes = Vec::new();
    let enc = PngEncoder::new(&mut png_bytes);
    enc.write_image(&rgba, w, h, ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    Ok(png_bytes)
}

fn read_http_req(stream: &mut TcpStream) -> Result<(String, String, Vec<u8>), String> {
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 2048];
    let header_end;
    loop {
        let n = stream.read(&mut tmp).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("eof".into());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 64 * 1024 {
            return Err("header too large".into());
        }
    }
    let head = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head.split("\r\n");
    let first = lines.next().ok_or_else(|| "empty request".to_string())?;
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_string();
    let path = parts.next().unwrap_or("/").to_string();

    let mut content_len: usize = 0;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = buf[header_end..].to_vec();
    while body.len() < content_len {
        let n = stream.read(&mut tmp).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(content_len);
    Ok((method, path, body))
}

fn write_http(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> Result<(), String> {
    let reason = match status {
        200 => "OK",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).map_err(|e| e.to_string())?;
    stream.write_all(body).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;
    Ok(())
}
