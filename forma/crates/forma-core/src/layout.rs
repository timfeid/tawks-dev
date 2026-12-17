use crate::style::{Align, FontFamily, Justify, Size};
use crate::tree::{NodeId, NodeKind, UiTree};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

pub trait TextMeasurer {
    fn measure(
        &self,
        text: &str,
        font_size: f32,
        font_weight: u16,
        family: FontFamily,
        tracking: f32,
    ) -> (f32, f32);
}

/// Simple deterministic fallback measurer for headless tests.
pub struct ApproxTextMeasurer;

impl TextMeasurer for ApproxTextMeasurer {
    fn measure(
        &self,
        text: &str,
        font_size: f32,
        _font_weight: u16,
        _family: FontFamily,
        tracking: f32,
    ) -> (f32, f32) {
        let count = text.chars().count() as f32;
        (
            count * font_size * 0.58 + (count - 1.0).max(0.0) * tracking,
            font_size * 1.3,
        )
    }
}

/// Word-wrap `text` into lines that fit within `max_width` in O(W) time (measuring each word once).
pub fn wrap_text(
    text: &str,
    max_width: f32,
    font_size: f32,
    font_weight: u16,
    family: FontFamily,
    tracking: f32,
    measurer: &dyn TextMeasurer,
) -> Vec<String> {
    if max_width <= 0.0 || text.is_empty() {
        return vec![text.to_string()];
    }
    let (space_w, _) = measurer.measure(" ", font_size, font_weight, family, tracking);
    let space_w = if space_w > 0.0 { space_w } else { font_size * 0.28 };
    let mut lines = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            lines.push(String::new());
            continue;
        }
        // Fast path: if the whole raw line already fits (common for titles, labels, badges), no split needed!
        let (full_w, _) = measurer.measure(raw_line, font_size, font_weight, family, tracking);
        if full_w <= max_width {
            lines.push(raw_line.to_string());
            continue;
        }
        let mut current = String::new();
        let mut cur_w = 0.0f32;
        for word in raw_line.split_whitespace() {
            let (ww, _) = measurer.measure(word, font_size, font_weight, family, tracking);
            if ww > max_width && word.chars().count() > 1 {
                // CSS `overflow-wrap: anywhere` + Unicode soft hyphen (`\u{00AD}`): prefer breaking at
                // a soft hyphen with a visible `-`, otherwise split an oversized single token by char.
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                    cur_w = 0.0;
                }
                if word.contains('\u{00AD}') {
                    let parts: Vec<&str> = word.split('\u{00AD}').collect();
                    let mut acc = String::new();
                    for (idx, part) in parts.iter().enumerate() {
                        let is_last = idx + 1 == parts.len();
                        let cand = if acc.is_empty() {
                            part.to_string()
                        } else {
                            format!("{acc}{part}")
                        };
                        let probe = if is_last { cand.clone() } else { format!("{cand}-") };
                        let (pw, _) = measurer.measure(&probe, font_size, font_weight, family, tracking);
                        if !acc.is_empty() && pw > max_width {
                            lines.push(format!("{acc}-"));
                            acc = part.to_string();
                        } else {
                            acc = cand;
                        }
                    }
                    if !acc.is_empty() {
                        let (pw, _) = measurer.measure(&acc, font_size, font_weight, family, tracking);
                        current = acc;
                        cur_w = pw;
                    }
                    continue;
                }
                let mut piece = String::new();
                for ch in word.chars() {
                    let mut cand = piece.clone();
                    cand.push(ch);
                    let (nw, _) = measurer.measure(&cand, font_size, font_weight, family, tracking);
                    if !piece.is_empty() && nw > max_width {
                        lines.push(std::mem::take(&mut piece));
                    }
                    piece.push(ch);
                }
                if !piece.is_empty() {
                    let (pw, _) = measurer.measure(&piece, font_size, font_weight, family, tracking);
                    current = piece;
                    cur_w = pw;
                }
                continue;
            }
            if current.is_empty() {
                current.push_str(word);
                cur_w = ww;
            } else if cur_w + space_w + ww <= max_width {
                current.push(' ');
                current.push_str(word);
                cur_w += space_w + ww;
            } else {
                // CSS hyphen line-breaking (`long-form` -> `long-` on current line, `form` on next line).
                if let Some(hidx) = word.find('-') {
                    if hidx + 1 < word.len() {
                        let prefix = &word[..=hidx];
                        let suffix = &word[hidx + 1..];
                        let (pw, _) = measurer.measure(prefix, font_size, font_weight, family, tracking);
                        if !current.is_empty() && cur_w + space_w + pw <= max_width {
                            current.push(' ');
                            current.push_str(prefix);
                            lines.push(std::mem::take(&mut current));
                            let (sw, _) = measurer.measure(suffix, font_size, font_weight, family, tracking);
                            current.push_str(suffix);
                            cur_w = sw;
                            continue;
                        }
                    }
                }
                lines.push(std::mem::take(&mut current));
                current.push_str(word);
                cur_w = ww;
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Visual line slice for a multi-line `Input`, preserving exact character offsets into `value.chars()`.
#[derive(Clone, Debug, PartialEq)]
pub struct InputVisualLine {
    pub start_char: usize,
    pub end_char: usize,
    pub text: String,
}

/// Split `value` on explicit `\n` and soft-wrap long lines to `max_width`, preserving exact
/// `chars()` indices so layout height, rendering, selection highlights, and caret placement
/// match 100% pixel-for-pixel.
pub fn wrap_input_lines(
    value: &str,
    max_width: f32,
    font_size: f32,
    font_weight: u16,
    family: FontFamily,
    tracking: f32,
    measurer: &dyn TextMeasurer,
) -> Vec<InputVisualLine> {
    let chars: Vec<char> = value.chars().collect();
    if chars.is_empty() {
        return vec![InputVisualLine {
            start_char: 0,
            end_char: 0,
            text: String::new(),
        }];
    }

    let mut out = Vec::new();
    let mut hard_start = 0usize;
    let total = chars.len();
    loop {
        let mut hard_end = hard_start;
        while hard_end < total && chars[hard_end] != '\n' {
            hard_end += 1;
        }
        let hard_slice: String = chars[hard_start..hard_end].iter().collect();
        if hard_start == hard_end || max_width <= 20.0 {
            out.push(InputVisualLine {
                start_char: hard_start,
                end_char: hard_end,
                text: hard_slice,
            });
        } else {
            let (full_w, _) = measurer.measure(&hard_slice, font_size, font_weight, family, tracking);
            if full_w <= max_width {
                out.push(InputVisualLine {
                    start_char: hard_start,
                    end_char: hard_end,
                    text: hard_slice,
                });
            } else {
                let mut cur_start = hard_start;
                while cur_start < hard_end {
                    let mut cur_end = cur_start;
                    let mut last_space: Option<usize> = None;
                    let mut buf = String::new();
                    while cur_end < hard_end {
                        let ch = chars[cur_end];
                        buf.push(ch);
                        let (bw, _) = measurer.measure(&buf, font_size, font_weight, family, tracking);
                        if bw > max_width && cur_end > cur_start {
                            // Break after last whitespace if available, otherwise hard-break at char boundary
                            if let Some(sp) = last_space {
                                if sp + 1 > cur_start {
                                    cur_end = sp + 1;
                                    break;
                                }
                            }
                            break;
                        }
                        if ch.is_whitespace() {
                            last_space = Some(cur_end);
                        }
                        cur_end += 1;
                    }
                    if cur_end == cur_start {
                        cur_end = (cur_start + 1).min(hard_end);
                    }
                    let line_txt: String = chars[cur_start..cur_end].iter().collect();
                    out.push(InputVisualLine {
                        start_char: cur_start,
                        end_char: cur_end,
                        text: line_txt,
                    });
                    cur_start = cur_end;
                }
            }
        }
        if hard_end < total && chars[hard_end] == '\n' {
            hard_start = hard_end + 1;
        } else {
            break;
        }
    }
    if out.is_empty() {
        out.push(InputVisualLine {
            start_char: 0,
            end_char: 0,
            text: String::new(),
        });
    }
    out
}

/// 2-Pass Constraint Layout Engine:
/// - Pass 1 (bottom-up): compute intrinsic `Fit` sizes (with optional width constraints for wrapping text).
/// - Pass 2 (top-down): resolve `Fill` / `Px` / `Fit` sizes, clamp `min`/`max`, apply `Scroll` offsets,
///   and assign final `Rect`s for both the main tree and every active `Overlay` portal.
pub fn compute_layout(
    tree: &mut UiTree,
    viewport_w: f32,
    viewport_h: f32,
    measurer: &dyn TextMeasurer,
) {
    tree.resolve_all_styles();

    if let Some(root) = tree.root {
        measure_node(tree, root, Some(viewport_w), measurer, false);
        arrange_node(tree, root, 0.0, 0.0, viewport_w, viewport_h, measurer, false);
    }

    // Lay out every active top-layer Overlay (Modal) or anchored Popover over the viewport
    let overlays = tree.overlays.clone();
    for ov in overlays {
        let popover_info = tree.nodes.get(ov).and_then(|n| match n.kind {
            NodeKind::Popover {
                side, cursor_pos, ..
            } => Some((side, cursor_pos)),
            _ => None,
        });
        if let Some((side, cursor_pos)) = popover_info {
            let max_w = (viewport_w - 16.0).max(120.0);
            let (iw, ih) = measure_node(tree, ov, Some(max_w), measurer, true);
            let pop_w = iw.min(max_w);
            let pop_h = ih.min((viewport_h - 16.0).max(40.0));
            let (px, py) = if let Some(anchor) = tree.find_anchor_rect(ov) {
                const GAP: f32 = 8.0;
                const PAD: f32 = 8.0;
                match side {
                    crate::tree::PopoverSide::Left => {
                        let left_x = anchor.x - pop_w - GAP;
                        let right_x = anchor.x + anchor.w + GAP;
                        let x = if left_x >= PAD {
                            left_x
                        } else if right_x + pop_w <= viewport_w - PAD {
                            right_x
                        } else {
                            left_x.clamp(PAD, (viewport_w - pop_w - PAD).max(PAD))
                        };
                        let y = anchor.y.clamp(PAD, (viewport_h - pop_h - PAD).max(PAD));
                        (x, y)
                    }
                    crate::tree::PopoverSide::Right => {
                        let right_x = anchor.x + anchor.w + GAP;
                        let left_x = anchor.x - pop_w - GAP;
                        let x = if right_x + pop_w <= viewport_w - PAD {
                            right_x
                        } else if left_x >= PAD {
                            left_x
                        } else {
                            right_x.clamp(PAD, (viewport_w - pop_w - PAD).max(PAD))
                        };
                        let y = anchor.y.clamp(PAD, (viewport_h - pop_h - PAD).max(PAD));
                        (x, y)
                    }
                    crate::tree::PopoverSide::Top => {
                        let x = anchor.x.clamp(PAD, (viewport_w - pop_w - PAD).max(PAD));
                        let above = anchor.y - pop_h - 7.0;
                        let below = anchor.y + anchor.h + 7.0;
                        let y = if above >= PAD {
                            above
                        } else {
                            below.clamp(PAD, (viewport_h - pop_h - PAD).max(PAD))
                        };
                        (x, y)
                    }
                    crate::tree::PopoverSide::Bottom => {
                        let x = anchor.x.clamp(PAD, (viewport_w - pop_w - PAD).max(PAD));
                        let below = anchor.y + anchor.h + GAP;
                        let above = anchor.y - pop_h - GAP;
                        let y = if below + pop_h <= viewport_h - PAD {
                            below
                        } else {
                            above.max(PAD)
                        };
                        (x, y)
                    }
                    crate::tree::PopoverSide::Cursor => {
                        // Radix/Floating-UI shift semantics: clamp inside viewport padding; only
                        // flip above the cursor when the full menu fits above without clipping.
                        let (cx, cy) = cursor_pos
                            .or(tree.last_context_menu_pos)
                            .unwrap_or((anchor.x + anchor.w * 0.5, anchor.y + anchor.h * 0.5));
                        let x = cx.clamp(PAD, (viewport_w - pop_w - PAD).max(PAD));
                        let y = if cy + pop_h <= viewport_h - PAD {
                            cy.max(PAD)
                        } else if cy - pop_h - 4.0 >= PAD {
                            cy - pop_h - 4.0
                        } else {
                            cy.clamp(PAD, (viewport_h - pop_h - PAD).max(PAD))
                        };
                        (x, y)
                    }
                }
            } else if side == crate::tree::PopoverSide::Cursor {
                const PAD: f32 = 8.0;
                let (cx, cy) = cursor_pos
                    .or(tree.last_context_menu_pos)
                    .unwrap_or(((viewport_w - pop_w) * 0.5, (viewport_h - pop_h) * 0.5));
                let x = cx.clamp(PAD, (viewport_w - pop_w - PAD).max(PAD));
                let y = if cy + pop_h <= viewport_h - PAD {
                    cy.max(PAD)
                } else if cy - pop_h - 4.0 >= PAD {
                    cy - pop_h - 4.0
                } else {
                    cy.clamp(PAD, (viewport_h - pop_h - PAD).max(PAD))
                };
                (x, y)
            } else {
                (
                    ((viewport_w - pop_w) * 0.5).max(8.0),
                    ((viewport_h - pop_h) * 0.5).max(8.0),
                )
            };
            arrange_node(tree, ov, px, py, pop_w, pop_h, measurer, false);
        } else {
            measure_node(tree, ov, Some(viewport_w), measurer, true);
            arrange_node(tree, ov, 0.0, 0.0, viewport_w, viewport_h, measurer, true);
        }
    }

    tree.dirty = false;
    tree.resync_hover_after_layout();
}

/// Collect visible layout children, flattening transparent `Slot` anchors and skipping `Overlay` portals.
fn layout_children(tree: &UiTree, id: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    collect_children(tree, id, &mut out);
    out
}

fn collect_children(tree: &UiTree, id: NodeId, out: &mut Vec<NodeId>) {
    let Some(node) = tree.nodes.get(id) else {
        return;
    };
    for &c in &node.children {
        if let Some(cn) = tree.nodes.get(c) {
            match cn.kind {
                NodeKind::Slot => collect_children(tree, c, out),
                NodeKind::Overlay { .. } | NodeKind::Popover { .. } => {} // Portals are laid out in their own top layer
                _ => out.push(c),
            }
        }
    }
}

fn measure_node(
    tree: &mut UiTree,
    id: NodeId,
    max_w_hint: Option<f32>,
    measurer: &dyn TextMeasurer,
    is_overlay_root: bool,
) -> (f32, f32) {
    let style = tree.nodes[id].style;
    let pad_h = style.pad.horizontal();
    let pad_v = style.pad.vertical();

    // Determine available inner width for wrapping children
    let self_max_w = match style.w {
        Size::Px(px) => Some((px - pad_h).max(0.0)),
        Size::Pct(pct) => max_w_hint.map(|mw| (style.clamp_w(mw * (pct / 100.0)) - pad_h).max(0.0)),
        Size::Fill => max_w_hint.map(|mw| (style.clamp_w(mw) - pad_h).max(0.0)),
        Size::Fit => style
            .max_w
            .or(max_w_hint)
            .map(|mw| (mw - pad_h).max(0.0)),
    };

    let is_row = matches!(tree.nodes[id].kind, NodeKind::Row);
    let children = layout_children(tree, id);
    let mut child_sizes = vec![(0.0f32, 0.0f32); children.len()];
    if is_row && !style.wrap {
        if let Some(mw) = self_max_w {
            let mut fixed_w = 0.0f32;
            let mut fill_indices = Vec::new();
            for (idx, &c) in children.iter().enumerate() {
                if matches!(tree.nodes[c].style.w, Size::Fill) {
                    fill_indices.push(idx);
                } else {
                    let sz = measure_node(tree, c, None, measurer, false);
                    fixed_w += sz.0;
                    child_sizes[idx] = sz;
                }
            }
            if !fill_indices.is_empty() {
                let total_gaps = if children.len() > 1 {
                    style.gap * (children.len() - 1) as f32
                } else {
                    0.0
                };
                let fill_w = ((mw - fixed_w - total_gaps).max(20.0)) / fill_indices.len() as f32;
                for idx in fill_indices {
                    child_sizes[idx] =
                        measure_node(tree, children[idx], Some(fill_w), measurer, false);
                }
            }
        } else {
            for (idx, &c) in children.iter().enumerate() {
                child_sizes[idx] = measure_node(tree, c, None, measurer, false);
            }
        }
    } else {
        for (idx, &c) in children.iter().enumerate() {
            let child_hint = if is_row { None } else { self_max_w };
            child_sizes[idx] = measure_node(tree, c, child_hint, measurer, false);
        }
    }

    let (content_w, content_h, lines) = match &tree.nodes[id].kind {
        NodeKind::Text(s) => {
            let single_line_clip = style.overflow == crate::Overflow::Clip && !style.wrap;
            if let Some(mw) = self_max_w {
                let (single_w, line_h) = measurer.measure(
                    s,
                    style.font_size,
                    style.font_weight,
                    style.font_family,
                    style.tracking,
                );
                if !single_line_clip && single_w > mw && mw > 20.0 {
                    let mut wrapped = wrap_text(
                        s,
                        mw,
                        style.font_size,
                        style.font_weight,
                        style.font_family,
                        style.tracking,
                        measurer,
                    );
                    if let Some(max_l) = style.max_lines {
                        let max_l = max_l as usize;
                        if max_l > 0 && wrapped.len() > max_l {
                            wrapped.truncate(max_l);
                            if let Some(last) = wrapped.last_mut() {
                                let trimmed = last.trim_end();
                                *last = format!("{trimmed}…");
                            }
                        }
                    }
                    let mut max_lw = 0.0f32;
                    for l in &wrapped {
                        let (lw, _) = measurer.measure(
                            l,
                            style.font_size,
                            style.font_weight,
                            style.font_family,
                            style.tracking,
                        );
                        max_lw = max_lw.max(lw);
                    }
                    let step = if let Some(lh) = style.line_height {
                        lh
                    } else if wrapped.len() > 1 {
                        line_h + 0.9
                    } else {
                        line_h + 2.0
                    };
                    let total_h = wrapped.len() as f32 * step;
                    (max_lw.ceil(), total_h, wrapped)
                } else {
                    (single_w.ceil(), style.line_height.unwrap_or(line_h), vec![s.clone()])
                }
            } else {
                let (w, h) = measurer.measure(
                    s,
                    style.font_size,
                    style.font_weight,
                    style.font_family,
                    style.tracking,
                );
                (w.ceil(), style.line_height.unwrap_or(h), vec![s.clone()])
            }
        }
        NodeKind::Icon(_) => {
            let iw = match style.w {
                Size::Px(px) => px,
                _ => style.font_size.max(14.0),
            };
            let ih = match style.h {
                Size::Px(px) => px,
                _ => iw,
            };
            (iw, ih, Vec::new())
        }
        NodeKind::Image(_) => {
            let iw = match style.w {
                Size::Px(px) => px,
                _ => 32.0,
            };
            let ih = match style.h {
                Size::Px(px) => px,
                _ => iw,
            };
            (iw, ih, Vec::new())
        }
        NodeKind::Canvas { width, height, .. } => {
            let nat_w = (*width).max(32) as f32;
            let nat_h = (*height).max(32) as f32;
            let iw = match style.w {
                Size::Px(px) => px,
                Size::Fill => self_max_w.unwrap_or(nat_w).max(32.0),
                Size::Pct(p) => (self_max_w.unwrap_or(nat_w) * (p / 100.0)).max(32.0),
                Size::Fit => nat_w,
            };
            let ih = match style.h {
                Size::Px(px) => px,
                _ => (iw * nat_h / nat_w).max(32.0),
            };
            let clamped_h = if let Some(mh) = style.max_h { ih.min(mh) } else { ih };
            let clamped_w = if let Some(mw) = style.max_w { iw.min(mw) } else { iw };
            (clamped_w, clamped_h, Vec::new())
        }
        NodeKind::Button(s) => {
            let (w, h) = measurer.measure(
                s,
                style.font_size,
                style.font_weight,
                style.font_family,
                style.tracking,
            );
            (w.ceil(), h, vec![s.clone()])
        }
        NodeKind::Input(st) => {
            let is_multiline = matches!(style.h, Size::Fit) || st.value.contains('\n');
            let (_, line_h) = measurer.measure(
                "Mg",
                style.font_size,
                style.font_weight,
                style.font_family,
                style.tracking,
            );
            if is_multiline {
                let wrap_w = self_max_w.unwrap_or(0.0);
                let vlines = wrap_input_lines(
                    &st.value,
                    wrap_w,
                    style.font_size,
                    style.font_weight,
                    style.font_family,
                    style.tracking,
                    measurer,
                );
                let step = style.line_height.unwrap_or(line_h + 3.0);
                let needed_h = (vlines.len().max(1) as f32 * step).max(line_h);
                let mut max_lw = 120.0f32;
                for l in &vlines {
                    let (lw, _) = measurer.measure(
                        &l.text,
                        style.font_size,
                        style.font_weight,
                        style.font_family,
                        style.tracking,
                    );
                    max_lw = max_lw.max(lw.ceil());
                }
                let lines: Vec<String> = vlines.into_iter().map(|l| l.text).collect();
                (max_lw, needed_h, lines)
            } else {
                let sample = if st.value.is_empty() {
                    if st.placeholder.is_empty() {
                        "M"
                    } else {
                        &st.placeholder
                    }
                } else {
                    &st.value
                };
                let (w, h) = measurer.measure(
                    sample,
                    style.font_size,
                    style.font_weight,
                    style.font_family,
                    style.tracking,
                );
                (w.ceil().max(120.0), h.max(style.font_size * 1.3), Vec::new())
            }
        }
        NodeKind::Col | NodeKind::Scroll { .. } | NodeKind::Popover { .. } => {
            let mut w: f32 = 0.0;
            let mut h: f32 = 0.0;
            for (i, &(cw, ch)) in child_sizes.iter().enumerate() {
                w = w.max(cw);
                h += ch;
                if i > 0 {
                    h += style.gap;
                }
            }
            (w, h, Vec::new())
        }
        NodeKind::Row => {
            if style.wrap {
                if let Some(limit_w) = self_max_w {
                    let mut max_line_w: f32 = 0.0;
                    let mut total_h: f32 = 0.0;
                    let mut cur_w: f32 = 0.0;
                    let mut cur_h: f32 = 0.0;
                    for (idx, &(intrinsic_cw, ch)) in child_sizes.iter().enumerate() {
                        let cs = tree.nodes[children[idx]].style;
                        let cw = match cs.w {
                            Size::Px(px) => cs.clamp_w(px),
                            Size::Pct(pct) => cs.clamp_w(limit_w * (pct / 100.0)),
                            Size::Fill => cs.clamp_w(limit_w),
                            Size::Fit => intrinsic_cw,
                        };
                        let next_w = if cur_w > 0.0 { cur_w + style.gap + cw } else { cw };
                        if cur_w > 0.0 && next_w > limit_w {
                            max_line_w = max_line_w.max(cur_w);
                            total_h += cur_h + style.gap;
                            cur_w = cw;
                            cur_h = ch;
                        } else {
                            cur_w = next_w;
                            cur_h = cur_h.max(ch);
                        }
                    }
                    if cur_w > 0.0 || cur_h > 0.0 {
                        max_line_w = max_line_w.max(cur_w);
                        total_h += cur_h;
                    }
                    (max_line_w, total_h, Vec::new())
                } else {
                    let mut w: f32 = 0.0;
                    let mut h: f32 = 0.0;
                    for (i, &(cw, ch)) in child_sizes.iter().enumerate() {
                        w += cw;
                        if i > 0 {
                            w += style.gap;
                        }
                        h = h.max(ch);
                    }
                    (w, h, Vec::new())
                }
            } else {
                let mut w: f32 = 0.0;
                let mut h: f32 = 0.0;
                for (i, &(cw, ch)) in child_sizes.iter().enumerate() {
                    w += cw;
                    if i > 0 {
                        w += style.gap;
                    }
                    h = h.max(ch);
                }
                (w, h, Vec::new())
            }
        }
        NodeKind::Stack | NodeKind::Overlay { .. } => {
            let mut w: f32 = 0.0;
            let mut h: f32 = 0.0;
            for &(cw, ch) in &child_sizes {
                w = w.max(cw);
                h = h.max(ch);
            }
            (w, h, Vec::new())
        }
        NodeKind::Slot => (0.0, 0.0, Vec::new()),
    };

    let iw = style.clamp_w(match style.w {
        Size::Px(px) => px,
        Size::Pct(pct) => max_w_hint
            .map(|mw| mw * (pct / 100.0))
            .unwrap_or(content_w + pad_h),
        Size::Fit | Size::Fill => content_w + pad_h,
    });
    let ih = style.clamp_h(match style.h {
        Size::Px(px) => px,
        Size::Pct(_) | Size::Fit | Size::Fill => content_h + pad_v,
    });

    let n = &mut tree.nodes[id];
    n.intrinsic_w = iw;
    n.intrinsic_h = ih;
    n.last_measure_hint = max_w_hint.unwrap_or(-1.0);
    if !lines.is_empty() {
        n.wrapped_lines = lines;
    }
    if let NodeKind::Scroll {
        content_h: ch, ..
    } = &mut n.kind
    {
        *ch = content_h + pad_v;
    }
    let _ = is_overlay_root;
    (iw, ih)
}

#[allow(clippy::too_many_arguments)]
fn arrange_node(
    tree: &mut UiTree,
    id: NodeId,
    x: f32,
    y: f32,
    avail_w: f32,
    avail_h: f32,
    measurer: &dyn TextMeasurer,
    is_overlay_root: bool,
) {
    let style = tree.nodes[id].style;

    let (w, h) = if is_overlay_root {
        (avail_w.max(0.0), avail_h.max(0.0))
    } else {
        let w = style.clamp_w(match style.w {
            Size::Px(px) => px,
            Size::Pct(_) | Size::Fill => avail_w.max(0.0),
            Size::Fit => tree.nodes[id].intrinsic_w,
        });
        let h = style.clamp_h(match style.h {
            Size::Px(px) => px,
            Size::Pct(_) | Size::Fill => avail_h.max(0.0),
            Size::Fit => tree.nodes[id].intrinsic_h,
        });
        (w, h)
    };

    // Re-wrap Text if final width is narrower than measured width (skip for single-line `overflow: clip` labels so the renderer applies `…` ellipsis on one line!)
    if let NodeKind::Text(ref s) = tree.nodes[id].kind {
        let single_line_clip = style.overflow == crate::Overflow::Clip && !style.wrap;
        let inner_w = (w - style.pad.horizontal()).max(0.0);
        if single_line_clip {
            tree.nodes[id].wrapped_lines = vec![s.clone()];
        } else if inner_w > 20.0 {
            let mut wrapped = wrap_text(
                s,
                inner_w,
                style.font_size,
                style.font_weight,
                style.font_family,
                style.tracking,
                measurer,
            );
            if let Some(max_l) = style.max_lines {
                let max_l = max_l as usize;
                if max_l > 0 && wrapped.len() > max_l {
                    wrapped.truncate(max_l);
                    if let Some(last) = wrapped.last_mut() {
                        let trimmed = last.trim_end();
                        *last = format!("{trimmed}…");
                    }
                }
            }
            let (_, line_h) = measurer.measure(
                "Mg",
                style.font_size,
                style.font_weight,
                style.font_family,
                style.tracking,
            );
            let step = if let Some(lh) = style.line_height {
                lh
            } else if wrapped.len() > 1 {
                line_h + 0.9
            } else {
                line_h + 2.0
            };
            let needed_h = wrapped.len() as f32 * step + style.pad.vertical();
            tree.nodes[id].wrapped_lines = wrapped;
            if matches!(style.h, Size::Fit) {
                tree.nodes[id].intrinsic_h = needed_h;
            }
        }
    }

    // Re-wrap multiline Input if final width differs from measured width
    if let NodeKind::Input(ref st) = tree.nodes[id].kind {
        let is_multiline = matches!(style.h, Size::Fit) || st.value.contains('\n');
        if is_multiline {
            let inner_w = (w - style.pad.horizontal()).max(0.0);
            let vlines = wrap_input_lines(
                &st.value,
                inner_w,
                style.font_size,
                style.font_weight,
                style.font_family,
                style.tracking,
                measurer,
            );
            let (_, line_h) = measurer.measure(
                "Mg",
                style.font_size,
                style.font_weight,
                style.font_family,
                style.tracking,
            );
            let step = style.line_height.unwrap_or(line_h + 3.0);
            let needed_h = (vlines.len().max(1) as f32 * step).max(line_h) + style.pad.vertical();
            tree.nodes[id].wrapped_lines = vlines.into_iter().map(|l| l.text).collect();
            if matches!(style.h, Size::Fit) {
                tree.nodes[id].intrinsic_h = needed_h;
            }
        }
    }

    let final_h = if !is_overlay_root && matches!(style.h, Size::Fit) {
        style.clamp_h(tree.nodes[id].intrinsic_h)
    } else {
        h
    };
    tree.nodes[id].rect = Rect {
        x,
        y,
        w,
        h: final_h,
    };

    let children = layout_children(tree, id);
    if children.is_empty() {
        return;
    }

    let inner_x = x + style.pad.left;
    let inner_y = y + style.pad.top;
    let inner_w = (w - style.pad.horizontal()).max(0.0);
    let inner_h = (final_h - style.pad.vertical()).max(0.0);
    let total_gap = style.gap * (children.len().saturating_sub(1) as f32);

    // Handle Scroll container (vertical stack offset by scroll_y)
    if let NodeKind::Scroll {
        scroll_y,
        content_h,
        pin_bottom,
        ..
    } = tree.nodes[id].kind
    {
        // Re-measure children ONLY when their width constraint changed from Pass 1
        // (avoids redundant O(2^d) subtree re-measurement on large nested NHL/workflow pages!).
        let mut total_h = 0.0f32;
        for (i, &c) in children.iter().enumerate() {
            let ch = if (tree.nodes[c].last_measure_hint - inner_w).abs() <= 0.5
                && tree.nodes[c].last_measure_hint >= 0.0
            {
                tree.nodes[c].intrinsic_h
            } else {
                measure_node(tree, c, Some(inner_w), measurer, false).1
            };
            total_h += ch;
            if i > 0 {
                total_h += style.gap;
            }
        }
        let full_content_h = total_h + style.pad.vertical();
        let mut final_h = final_h;
        let mut inner_h = inner_h;
        if !is_overlay_root && matches!(style.h, Size::Fit) {
            let fit_h = style.clamp_h(full_content_h);
            if (fit_h - final_h).abs() > 0.5 {
                final_h = fit_h;
                tree.nodes[id].rect.h = final_h;
                inner_h = (final_h - style.pad.vertical()).max(0.0);
            }
        }
        let max_scroll = (full_content_h - final_h).max(0.0);
        let next_scroll_y = if pin_bottom {
            max_scroll
        } else {
            scroll_y.clamp(0.0, max_scroll)
        };
        if let NodeKind::Scroll {
            scroll_y: sy,
            content_h: ch,
            ..
        } = &mut tree.nodes[id].kind
        {
            *sy = next_scroll_y;
            *ch = full_content_h;
            let _ = content_h;
        }

        let bottom_push = match style.justify {
            Justify::End => (inner_h - total_h).max(0.0),
            Justify::Center => (inner_h - total_h).max(0.0) * 0.5,
            Justify::Start | Justify::Between => 0.0,
        };
        let start_y = inner_y + bottom_push - next_scroll_y;
        let mut cursor_y = start_y;
        for &c in &children {
            let cs = tree.nodes[c].style;
            let ch = match cs.h {
                Size::Px(px) => cs.clamp_h(px),
                Size::Pct(pct) => cs.clamp_h(inner_h * (pct / 100.0)),
                Size::Fit | Size::Fill => cs.clamp_h(tree.nodes[c].intrinsic_h),
            };
            let cw = match cs.w {
                Size::Fill => cs.clamp_w(inner_w),
                Size::Px(px) => cs.clamp_w(px),
                Size::Pct(pct) => cs.clamp_w(inner_w * (pct / 100.0)),
                Size::Fit => {
                    if style.align == Align::Stretch {
                        cs.clamp_w(inner_w)
                    } else {
                        cs.clamp_w(tree.nodes[c].intrinsic_w)
                    }
                }
            };
            let cx = match style.align {
                Align::Start | Align::Stretch => inner_x,
                Align::Center => inner_x + (inner_w - cw).max(0.0) * 0.5,
                Align::End => inner_x + (inner_w - cw).max(0.0),
            };
            arrange_node(tree, c, cx, cursor_y, cw, ch, measurer, false);
            cursor_y += tree.nodes[c].rect.h + style.gap;
        }
        // Reconcile actual laid-out content height (in case nested wrapped text grew taller than measure_node).
        // For `Size::Fit` scroll containers (e.g. max-height popovers), grow `rect.h` up to `max_h` first so
        // content that fits within `max_h` never triggers phantom scrolling or clips its top edge!
        let actual_h = if children.is_empty() {
            0.0
        } else {
            (cursor_y - start_y - style.gap).max(total_h)
        };
        let actual_full = actual_h + style.pad.vertical();
        let mut h_changed = false;
        if !is_overlay_root && matches!(style.h, Size::Fit) {
            let fit_h = style.clamp_h(actual_full);
            if (fit_h - final_h).abs() > 0.5 {
                final_h = fit_h;
                tree.nodes[id].rect.h = final_h;
                h_changed = true;
            }
        }
        if actual_full > full_content_h + 0.5 || h_changed {
            let actual_max = (actual_full - final_h).max(0.0);
            let final_scroll = if pin_bottom {
                actual_max
            } else {
                scroll_y.clamp(0.0, actual_max)
            };
            if let NodeKind::Scroll {
                scroll_y: sy,
                content_h: ch,
                ..
            } = &mut tree.nodes[id].kind
            {
                *sy = final_scroll;
                *ch = actual_full;
            }
            let dy = next_scroll_y - final_scroll;
            if dy.abs() > 0.5 {
                let mut stack = children.clone();
                while let Some(nid) = stack.pop() {
                    if let Some(n) = tree.nodes.get_mut(nid) {
                        n.rect.y += dy;
                        stack.extend(n.children.iter().copied());
                    }
                }
            }
        }
        return;
    }

    let kind_code = match tree.nodes[id].kind {
        NodeKind::Col | NodeKind::Popover { .. } => 0,
        NodeKind::Row => 1,
        NodeKind::Stack | NodeKind::Overlay { .. } => 2,
        _ => 3,
    };

    match kind_code {
        // Col & Popover
        0 => {
            let mut fixed_h = 0.0;
            let mut fill_count = 0usize;
            for &c in &children {
                match tree.nodes[c].style.h {
                    Size::Fill => fill_count += 1,
                    Size::Px(px) => fixed_h += tree.nodes[c].style.clamp_h(px),
                    Size::Pct(pct) => fixed_h += tree.nodes[c].style.clamp_h(inner_h * (pct / 100.0)),
                    Size::Fit => fixed_h += tree.nodes[c].intrinsic_h,
                }
            }
            let remaining = (inner_h - fixed_h - total_gap).max(0.0);
            let fill_h = if fill_count > 0 {
                remaining / fill_count as f32
            } else {
                0.0
            };

            let used_h = fixed_h + fill_h * fill_count as f32 + total_gap;
            let mut cursor_y = match style.justify {
                Justify::Start | Justify::Between => inner_y,
                Justify::Center => inner_y + (inner_h - used_h).max(0.0) * 0.5,
                Justify::End => inner_y + (inner_h - used_h).max(0.0),
            };
            let extra_gap = if style.justify == Justify::Between && children.len() > 1 {
                (inner_h - used_h).max(0.0) / (children.len() - 1) as f32
            } else {
                0.0
            };

            for &c in &children {
                let cs = tree.nodes[c].style;
                let ch = match cs.h {
                    Size::Fill => cs.clamp_h(fill_h),
                    Size::Px(px) => cs.clamp_h(px),
                    Size::Pct(pct) => cs.clamp_h(inner_h * (pct / 100.0)),
                    Size::Fit => tree.nodes[c].intrinsic_h,
                };
                let cw = match cs.w {
                    Size::Fill => cs.clamp_w(inner_w),
                    Size::Px(px) => cs.clamp_w(px),
                    Size::Pct(pct) => cs.clamp_w(inner_w * (pct / 100.0)),
                    Size::Fit => {
                        if style.align == Align::Stretch {
                            cs.clamp_w(inner_w)
                        } else {
                            tree.nodes[c].intrinsic_w
                        }
                    }
                };
                let cx = match style.align {
                    Align::Start | Align::Stretch => inner_x,
                    Align::Center => inner_x + (inner_w - cw).max(0.0) * 0.5,
                    Align::End => inner_x + (inner_w - cw).max(0.0),
                };
                arrange_node(tree, c, cx, cursor_y, cw, ch, measurer, false);
                cursor_y += tree.nodes[c].rect.h + style.gap + extra_gap;
            }
            if !is_overlay_root && matches!(style.h, Size::Fit) && !children.is_empty() {
                let needed_h =
                    (cursor_y - inner_y - style.gap - extra_gap).max(0.0) + style.pad.vertical();
                tree.nodes[id].rect.h = style.clamp_h(needed_h);
            }
        }
        // Row (single-line or flex-wrap multi-line!)
        1 => {
            if style.wrap {
                let mut lines: Vec<Vec<(NodeId, f32, f32)>> = Vec::new();
                let mut cur_line: Vec<(NodeId, f32, f32)> = Vec::new();
                let mut cur_w = 0.0f32;
                for &c in &children {
                    let cs = tree.nodes[c].style;
                    let cw = match cs.w {
                        Size::Px(px) => cs.clamp_w(px),
                        Size::Pct(pct) => cs.clamp_w(inner_w * (pct / 100.0)),
                        Size::Fill => cs.clamp_w(inner_w),
                        Size::Fit => tree.nodes[c].intrinsic_w,
                    };
                    let ch = match cs.h {
                        Size::Px(px) => cs.clamp_h(px),
                        Size::Pct(pct) => cs.clamp_h(inner_h * (pct / 100.0)),
                        Size::Fill | Size::Fit => tree.nodes[c].intrinsic_h,
                    };
                    let next_w = if cur_line.is_empty() { cw } else { cur_w + style.gap + cw };
                    if !cur_line.is_empty() && next_w > inner_w {
                        lines.push(std::mem::take(&mut cur_line));
                        cur_w = cw;
                    } else {
                        cur_w = next_w;
                    }
                    cur_line.push((c, cw, ch));
                }
                if !cur_line.is_empty() {
                    lines.push(cur_line);
                }

                let mut cursor_y = inner_y;
                for line in lines {
                    let line_h = line.iter().map(|&(_, _, ch)| ch).fold(0.0f32, f32::max);
                    let line_w: f32 = line.iter().map(|&(_, cw, _)| cw).sum::<f32>()
                        + style.gap * (line.len().saturating_sub(1) as f32);
                    let mut cursor_x = match style.justify {
                        Justify::Start | Justify::Between => inner_x,
                        Justify::Center => inner_x + (inner_w - line_w).max(0.0) * 0.5,
                        Justify::End => inner_x + (inner_w - line_w).max(0.0),
                    };
                    let extra_gap = if style.justify == Justify::Between && line.len() > 1 {
                        (inner_w - line_w).max(0.0) / (line.len() - 1) as f32
                    } else {
                        0.0
                    };
                    let mut actual_line_h = 0.0f32;
                    for (c, cw, ch) in line {
                        let cw_clamped = cw.min(inner_w.max(0.0));
                        let cy = match style.align {
                            Align::Start | Align::Stretch => cursor_y,
                            Align::Center => cursor_y + (line_h - ch).max(0.0) * 0.5,
                            Align::End => cursor_y + (line_h - ch).max(0.0),
                        };
                        arrange_node(tree, c, cursor_x, cy, cw_clamped, ch, measurer, false);
                        cursor_x += tree.nodes[c].rect.w + style.gap + extra_gap;
                        actual_line_h = actual_line_h.max(tree.nodes[c].rect.h);
                    }
                    cursor_y += actual_line_h.max(line_h) + style.gap;
                }
                if !is_overlay_root && matches!(style.h, Size::Fit) && !children.is_empty() {
                    let needed_h = (cursor_y - inner_y - style.gap).max(0.0) + style.pad.vertical();
                    tree.nodes[id].rect.h = style.clamp_h(needed_h);
                }
            } else {
                let mut fixed_w = 0.0;
                let mut fill_count = 0usize;
                for &c in &children {
                    match tree.nodes[c].style.w {
                        Size::Fill => fill_count += 1,
                        Size::Px(px) => fixed_w += tree.nodes[c].style.clamp_w(px),
                        Size::Pct(pct) => {
                            fixed_w += tree.nodes[c].style.clamp_w(inner_w * (pct / 100.0))
                        }
                        Size::Fit => fixed_w += tree.nodes[c].intrinsic_w,
                    }
                }
                let remaining = (inner_w - fixed_w - total_gap).max(0.0);
                let fill_w = if fill_count > 0 {
                    remaining / fill_count as f32
                } else {
                    0.0
                };

                let used_w = fixed_w + fill_w * fill_count as f32 + total_gap;
                let mut cursor_x = match style.justify {
                    Justify::Start | Justify::Between => inner_x,
                    Justify::Center => inner_x + (inner_w - used_w).max(0.0) * 0.5,
                    Justify::End => {
                        if style.overflow == crate::Overflow::Clip {
                            inner_x + (inner_w - used_w)
                        } else {
                            inner_x + (inner_w - used_w).max(0.0)
                        }
                    }
                };
                let extra_gap = if style.justify == Justify::Between && children.len() > 1 {
                    (inner_w - used_w).max(0.0) / (children.len() - 1) as f32
                } else {
                    0.0
                };

                let mut max_child_h = 0.0f32;
                for &c in &children {
                    let cs = tree.nodes[c].style;
                    let cw = match cs.w {
                        Size::Fill => cs.clamp_w(fill_w),
                        Size::Px(px) => cs.clamp_w(px),
                        Size::Pct(pct) => cs.clamp_w(inner_w * (pct / 100.0)),
                        Size::Fit => tree.nodes[c].intrinsic_w,
                    };
                    let ch = match cs.h {
                        Size::Fill => cs.clamp_h(inner_h),
                        Size::Px(px) => cs.clamp_h(px),
                        Size::Pct(pct) => cs.clamp_h(inner_h * (pct / 100.0)),
                        Size::Fit => {
                            if style.align == Align::Stretch {
                                cs.clamp_h(inner_h)
                            } else {
                                tree.nodes[c].intrinsic_h
                            }
                        }
                    };
                    let cy = match style.align {
                        Align::Start | Align::Stretch => inner_y,
                        Align::Center => inner_y + (inner_h - ch).max(0.0) * 0.5,
                        Align::End => inner_y + (inner_h - ch).max(0.0),
                    };
                    arrange_node(tree, c, cursor_x, cy, cw, ch, measurer, false);
                    cursor_x += tree.nodes[c].rect.w + style.gap + extra_gap;
                    max_child_h = max_child_h.max(tree.nodes[c].rect.h);
                }
                // CSS flexbox `align-items: stretch`: if wrapped text inside any sibling made the row taller,
                // stretch all shorter `Fit`/`Fill` siblings to `max_child_h` so cards in the row match height!
                if style.align == Align::Stretch && max_child_h > 0.5 {
                    for &c in &children {
                        let cs = tree.nodes[c].style;
                        let r = tree.nodes[c].rect;
                        if matches!(cs.h, Size::Fit | Size::Fill) && r.h + 0.5 < max_child_h {
                            let stretched_h = cs.clamp_h(max_child_h);
                            arrange_node(tree, c, r.x, inner_y, r.w, stretched_h, measurer, false);
                        }
                    }
                }
                if !is_overlay_root && matches!(style.h, Size::Fit) && !children.is_empty() {
                    let row_h = style.clamp_h(max_child_h + style.pad.vertical());
                    tree.nodes[id].rect.h = row_h;
                    let row_inner_h = (row_h - style.pad.vertical()).max(0.0);
                    if matches!(style.align, Align::Center | Align::End) && max_child_h > inner_h + 0.5 {
                        for &c in &children {
                            let r = tree.nodes[c].rect;
                            let target_y = match style.align {
                                Align::Center => inner_y + (row_inner_h - r.h).max(0.0) * 0.5,
                                Align::End => inner_y + (row_inner_h - r.h).max(0.0),
                                _ => r.y,
                            };
                            if (target_y - r.y).abs() > 0.5 {
                                arrange_node(tree, c, r.x, target_y, r.w, r.h, measurer, false);
                            }
                        }
                    }
                }
            }
        }
        // Stack & Overlay (layered Z-order with align/justify positioning!)
        2 => {
            for &c in &children {
                let cs = tree.nodes[c].style;
                let cw = match cs.w {
                    Size::Fill => cs.clamp_w(inner_w),
                    Size::Px(px) => cs.clamp_w(px),
                    Size::Pct(pct) => cs.clamp_w(inner_w * (pct / 100.0)),
                    Size::Fit => tree.nodes[c].intrinsic_w,
                };
                let ch = match cs.h {
                    Size::Fill => cs.clamp_h(inner_h),
                    Size::Px(px) => cs.clamp_h(px),
                    Size::Pct(pct) => cs.clamp_h(inner_h * (pct / 100.0)),
                    Size::Fit => tree.nodes[c].intrinsic_h,
                };
                let cx = match style.align {
                    Align::Start | Align::Stretch => inner_x,
                    Align::Center => inner_x + (inner_w - cw).max(0.0) * 0.5,
                    Align::End => inner_x + (inner_w - cw).max(0.0),
                };
                let cy = match style.justify {
                    Justify::Start | Justify::Between => inner_y,
                    Justify::Center => inner_y + (inner_h - ch).max(0.0) * 0.5,
                    Justify::End => inner_y + (inner_h - ch).max(0.0),
                };
                arrange_node(tree, c, cx, cy, cw, ch, measurer, false);
            }
        }
        _ => {}
    }
}
