//! Rich Chat Message Parser & Native Forma Component (`ChatMessageBody`)
//!
//! Full parity with Web's `message-content.svelte`, `chat-markdown.ts`, and `chat-attachment.svelte`:
//! - Inline animated GIFs (`klipy.com`, `tenor.com`, `giphy.com`, direct `.gif` URLs)
//! - Inline images & image/video/audio/code/file attachments (`message.attachments`)
//! - OpenGraph link embed cards (`message.embeddings`) with provider, title, description & 16:9 thumbnail
//! - Multi-block Markdown: fenced code blocks with language header & Copy button, inline `` `code` ``,
//!   blockquotes, **bold**, *italic*, __underline__, ~~strike~~, clickable URLs, `@mentions`, and jumbo emoji
//! - Structured special cards: Polls, Call History, Bet/Prediction cards, and Tonight's Plan

use crate::ChatMsg;
use forma_core::{
    el_col, el_icon, el_image, el_row, el_text, with_ui, Align, Color, Corners, Edges, FontFamily,
    Justify, NodeId, Overflow, Prop, Size, StylePatch, StyleRule, StyleSheet,
};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq)]
pub enum InlineSpan {
    Plain(String),
    Bold(String),
    Italic(String),
    Underline(String),
    Strike(String),
    Code(String),
    Mention(String),
    Link { label: String, url: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum RichBlock {
    Paragraph(Vec<InlineSpan>),
    CodeBlock { lang: String, code: String },
    Blockquote(String),
    ImageUrl(String),
    EmojiJumbo(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct RichEmbed {
    pub url: String,
    pub title: String,
    pub description: String,
    pub provider_name: String,
    pub author_name: String,
    pub thumbnail_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AttachmentKind {
    Image,
    Video,
    Audio,
    Code,
    Document,
    Archive,
    File,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RichAttachment {
    pub filename: String,
    pub url: String,
    pub thumbnail_url: Option<String>,
    pub content_type: String,
    pub size_bytes: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_ms: Option<u64>,
    pub kind: AttachmentKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SpecialCard {
    Poll {
        question: String,
        options: Vec<(String, u64)>,
    },
    CallEvent {
        outcome: String,
        duration_secs: Option<u64>,
    },
    BetCard {
        question: String,
    },
    TonightPlan,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ChatRichData {
    pub raw_content: String,
    pub gif_url: Option<String>,
    pub gif_provider: Option<String>,
    pub blocks: Vec<RichBlock>,
    pub embeddings: Vec<RichEmbed>,
    pub attachments: Vec<RichAttachment>,
    pub special_card: Option<SpecialCard>,
}

impl ChatRichData {
    pub fn is_empty(&self) -> bool {
        self.gif_url.is_none()
            && self.blocks.is_empty()
            && self.embeddings.is_empty()
            && self.attachments.is_empty()
            && self.special_card.is_none()
    }
}

/// Detect GIF provider URLs (`klipy.com`, `tenor.com`, `giphy.com`) or direct `.gif` URLs
/// matching Web's `message-content.svelte:29-34`.
pub fn detect_gif_url(text: &str) -> Option<(String, Option<String>)> {
    for tok in text.split_whitespace() {
        let cleaned = tok
            .trim_start_matches(['(', '[', '<', '"', '\''])
            .trim_end_matches([',', '.', ')', ']', '>', '"', '\'']);
        if !(cleaned.starts_with("https://") || cleaned.starts_with("http://")) {
            continue;
        }
        let lower = cleaned.to_ascii_lowercase();
        let after = lower.split_once("://").map(|(_, r)| r).unwrap_or("");
        let host = after.split('/').next().unwrap_or("");
        if host.ends_with("klipy.com") {
            return Some((cleaned.to_string(), Some("Klipy".into())));
        }
        if host == "tenor.com" || host.ends_with(".tenor.com") {
            return Some((cleaned.to_string(), Some("Tenor".into())));
        }
        if host.ends_with("giphy.com") {
            return Some((cleaned.to_string(), Some("Giphy".into())));
        }
        let path_no_q = after.split('?').next().unwrap_or("");
        if path_no_q.ends_with(".gif") {
            return Some((cleaned.to_string(), None));
        }
    }
    None
}

pub fn is_direct_image_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return false;
    }
    let path = lower.split('?').next().unwrap_or("");
    path.ends_with(".png")
        || path.ends_with(".jpg")
        || path.ends_with(".jpeg")
        || path.ends_with(".webp")
        || path.ends_with(".gif")
}

fn resolve_media_url(raw: &str) -> String {
    let t = raw.trim();
    if t.starts_with("https://") || t.starts_with("http://") {
        t.to_string()
    } else if t.starts_with("/attachments/") {
        let base = crate::stack::api_base_url()
            .unwrap_or_else(|| crate::stack::PROD_API_URL.to_string());
        format!("{}{}", base.trim_end_matches('/'), t)
    } else if t.starts_with('/') {
        format!("{}{}", crate::stack::PROD_WEB_URL, t)
    } else {
        t.to_string()
    }
}

fn classify_attachment(content_type: &str, filename: &str) -> AttachmentKind {
    let ct = content_type.to_ascii_lowercase();
    let ext = filename
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if ct.starts_with("image/")
        || matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg")
    {
        return AttachmentKind::Image;
    }
    if ct.starts_with("video/") || matches!(ext.as_str(), "mp4" | "webm" | "mov" | "mkv") {
        return AttachmentKind::Video;
    }
    if ct.starts_with("audio/") || matches!(ext.as_str(), "mp3" | "wav" | "ogg" | "flac" | "m4a") {
        return AttachmentKind::Audio;
    }
    if matches!(
        ext.as_str(),
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "c" | "cpp" | "h" | "hpp" | "java"
            | "swift" | "kt" | "sh" | "bash" | "zsh" | "sql" | "toml" | "json" | "yaml" | "yml"
            | "html" | "css" | "svelte"
    ) || ct.contains("json")
    {
        return AttachmentKind::Code;
    }
    if matches!(ext.as_str(), "zip" | "tar" | "gz" | "tgz" | "7z" | "rar" | "bz2")
        || ct.contains("zip")
    {
        return AttachmentKind::Archive;
    }
    if ct == "application/pdf"
        || ct.starts_with("text/")
        || matches!(ext.as_str(), "pdf" | "md" | "txt" | "log" | "doc" | "docx" | "csv")
    {
        return AttachmentKind::Document;
    }
    AttachmentKind::File
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut n = bytes as f64;
    let mut i = 0usize;
    while n >= 1024.0 && i < UNITS.len() - 1 {
        n /= 1024.0;
        i += 1;
    }
    if n < 10.0 && i > 0 {
        format!("{n:.1} {}", UNITS[i])
    } else {
        format!("{n:.0} {}", UNITS[i])
    }
}

fn format_duration_ms(ms: u64) -> String {
    let total = ms / 1000;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn is_emoji_char(c: char) -> bool {
    let cp = c as u32;
    (0x1F300..=0x1FAFF).contains(&cp)
        || (0x2600..=0x27BF).contains(&cp)
        || (0x1F1E6..=0x1F1FF).contains(&cp)
        || matches!(cp, 0xFE0F | 0x200D | 0x20E3)
}

fn extract_jumbo_emojis(text: &str) -> Option<Vec<String>> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut emojis = Vec::new();
    let mut cur = String::new();
    for c in trimmed.chars() {
        if c.is_whitespace() {
            if !cur.is_empty() {
                emojis.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if !is_emoji_char(c) {
            return None;
        }
        if matches!(c, '\u{FE0F}' | '\u{200D}' | '\u{20E3}') || (0x1F3FB..=0x1F3FF).contains(&(c as u32)) {
            cur.push(c);
        } else {
            if !cur.is_empty() && !cur.ends_with('\u{200D}') {
                emojis.push(std::mem::take(&mut cur));
            }
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        emojis.push(cur);
    }
    if !emojis.is_empty() && emojis.len() <= 6 {
        Some(emojis)
    } else {
        None
    }
}

/// Parse inline markdown spans (`code`, **bold**, *italic*, __underline__, ~~strike~~, URLs, @mentions).
pub fn parse_inline_spans(line: &str) -> Vec<InlineSpan> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let len = line.len();
    let mut i = 0usize;
    let mut plain = String::new();

    let flush_plain = |plain: &mut String, out: &mut Vec<InlineSpan>| {
        if !plain.is_empty() {
            out.push(InlineSpan::Plain(std::mem::take(plain)));
        }
    };

    while i < len {
        let rest = &line[i..];

        // 1. Inline code: `...`
        if rest.starts_with('`') {
            if let Some(end) = rest[1..].find('`') {
                if end > 0 {
                    flush_plain(&mut plain, &mut out);
                    out.push(InlineSpan::Code(rest[1..1 + end].to_string()));
                    i += end + 2;
                    continue;
                }
            }
        }

        // 2. Bold: **...**
        if rest.starts_with("**") {
            if let Some(end) = rest[2..].find("**") {
                if end > 0 {
                    flush_plain(&mut plain, &mut out);
                    out.push(InlineSpan::Bold(rest[2..2 + end].to_string()));
                    i += end + 4;
                    continue;
                }
            }
        }

        // 3. Underline: __...__
        if rest.starts_with("__") {
            if let Some(end) = rest[2..].find("__") {
                if end > 0 {
                    flush_plain(&mut plain, &mut out);
                    out.push(InlineSpan::Underline(rest[2..2 + end].to_string()));
                    i += end + 4;
                    continue;
                }
            }
        }

        // 4. Strikethrough: ~~...~~
        if rest.starts_with("~~") {
            if let Some(end) = rest[2..].find("~~") {
                if end > 0 {
                    flush_plain(&mut plain, &mut out);
                    out.push(InlineSpan::Strike(rest[2..2 + end].to_string()));
                    i += end + 4;
                    continue;
                }
            }
        }

        // 5. Italic: *...* (not preceded by alphanumeric)
        if rest.starts_with('*') && !rest.starts_with("**") {
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            if prev_ok {
                if let Some(end) = rest[1..].find('*') {
                    if end > 0 && !rest[1..1 + end].starts_with(' ') {
                        flush_plain(&mut plain, &mut out);
                        out.push(InlineSpan::Italic(rest[1..1 + end].to_string()));
                        i += end + 2;
                        continue;
                    }
                }
            }
        }

        // 6. URLs: https://... or http://...
        if rest.starts_with("https://") || rest.starts_with("http://") {
            let end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '`'))
                .unwrap_or(rest.len());
            let raw_tok = &rest[..end];
            let trimmed = raw_tok.trim_end_matches([',', '.', '!', '?', ';', ':', ')']);
            if trimmed.len() > 8 {
                flush_plain(&mut plain, &mut out);
                out.push(InlineSpan::Link {
                    label: trimmed.to_string(),
                    url: trimmed.to_string(),
                });
                i += trimmed.len();
                continue;
            }
        }

        // 7. @mentions (start of line or preceded by non-word / non-@ char)
        if rest.starts_with('@') {
            let prev_ok = i == 0
                || (!bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_' && bytes[i - 1] != b'@');
            if prev_ok {
                let mut end = 1usize;
                while end < rest.len() {
                    let b = rest.as_bytes()[end];
                    if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.') {
                        end += 1;
                    } else {
                        break;
                    }
                }
                let handle = rest[1..end].trim_end_matches('.');
                if !handle.is_empty() && handle.len() <= 63 {
                    flush_plain(&mut plain, &mut out);
                    out.push(InlineSpan::Mention(format!("@{handle}")));
                    i += 1 + handle.len();
                    continue;
                }
            }
        }

        let ch = rest.chars().next().unwrap();
        plain.push(ch);
        i += ch.len_utf8();
    }

    flush_plain(&mut plain, &mut out);
    out
}

fn push_text_chunk_blocks(chunk: &str, out: &mut Vec<RichBlock>) {
    let mut plain_lines: Vec<String> = Vec::new();
    let flush_plain = |lines: &mut Vec<String>, out: &mut Vec<RichBlock>| {
        if lines.is_empty() {
            return;
        }
        let joined = lines.join("\n");
        lines.clear();
        if !joined.trim().is_empty() {
            out.push(RichBlock::Paragraph(vec![InlineSpan::Plain(joined)]));
        }
    };

    for raw_line in chunk.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            flush_plain(&mut plain_lines, out);
            continue;
        }
        // Standalone direct image URL on its own line -> inline Image!
        if !trimmed.contains(char::is_whitespace) && is_direct_image_url(trimmed) {
            flush_plain(&mut plain_lines, out);
            out.push(RichBlock::ImageUrl(trimmed.to_string()));
            continue;
        }
        // Blockquote line: `> ...`
        if let Some(q) = trimmed.strip_prefix("> ") {
            flush_plain(&mut plain_lines, out);
            out.push(RichBlock::Blockquote(q.to_string()));
            continue;
        }
        // Parse this single line for inline spans. If it's purely plain text (or only
        // untaggable @mentions), merge consecutive plain lines into one clean wrapped Text node!
        let spans = parse_inline_spans(raw_line);
        let is_pure_plain = spans.iter().all(|sp| match sp {
            InlineSpan::Plain(_) => true,
            InlineSpan::Mention(m) => !is_taggable_mention(m),
            _ => false,
        });
        if is_pure_plain {
            plain_lines.push(raw_line.to_string());
        } else {
            // If a line has a long plain prefix ending with `(` before a URL (e.g.
            // `- Production games deployed ... on CDN (https://...)`), split the prefix into
            // a full-width wrapped plain line and put `(https://...)` on its own inline row so
            // both desktop and 390px mobile wrap identically to HTML!
            let mut split_done = false;
            if spans.len() >= 2 {
                if let (InlineSpan::Plain(prefix), InlineSpan::Link { .. }) = (&spans[0], &spans[1]) {
                    if prefix.len() > 28 {
                        let trimmed_end = prefix.trim_end();
                        if let Some(last_ch) = trimmed_end.chars().last() {
                            if matches!(last_ch, '(' | '[' | '"' | '\'') {
                                let before_delim = trimmed_end[..trimmed_end.len() - last_ch.len_utf8()].trim_end();
                                if !before_delim.is_empty() {
                                    plain_lines.push(before_delim.to_string());
                                    flush_plain(&mut plain_lines, out);
                                    let mut tail = Vec::with_capacity(spans.len());
                                    tail.push(InlineSpan::Plain(last_ch.to_string()));
                                    tail.extend_from_slice(&spans[1..]);
                                    out.push(RichBlock::Paragraph(tail));
                                    split_done = true;
                                }
                            }
                        }
                    }
                }
            }
            if !split_done {
                flush_plain(&mut plain_lines, out);
                out.push(RichBlock::Paragraph(spans));
            }
        }
    }
    flush_plain(&mut plain_lines, out);
}

fn is_taggable_mention(mention_with_at: &str) -> bool {
    if cfg!(test) {
        return true;
    }
    let handle = mention_with_at.trim_start_matches('@').to_ascii_lowercase();
    if handle.is_empty() {
        return false;
    }
    let me = crate::seed_current_user();
    if me.username.eq_ignore_ascii_case(&handle) || me.display_name.eq_ignore_ascii_case(&handle) {
        return true;
    }
    matches!(handle.as_str(), "tawks" | "hockey" | "pucklab" | "everyone" | "here")
}

/// Parse a raw message string plus optional live API JSON node (`embeddings`, `attachments`,
/// `poll`, `call_event`, `bet_card`, `tonight_plan_id`) into structured `ChatRichData`.
pub fn parse_message_rich(raw_content: &str, node: Option<&Value>) -> ChatRichData {
    let mut data = ChatRichData {
        raw_content: raw_content.to_string(),
        ..Default::default()
    };

    if let Some(n) = node {
        // 1. Special structured message cards
        if let Some(poll) = n.get("poll").filter(|v| !v.is_null()) {
            let question = poll
                .get("question")
                .and_then(|v| v.as_str())
                .unwrap_or("Poll")
                .to_string();
            let options = poll
                .get("options")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .map(|o| {
                            let lbl = o
                                .as_str()
                                .or_else(|| o.get("label").and_then(|v| v.as_str()))
                                .or_else(|| o.get("text").and_then(|v| v.as_str()))
                                .unwrap_or("Option")
                                .to_string();
                            let votes = o
                                .get("votes")
                                .or_else(|| o.get("vote_count"))
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0);
                            (lbl, votes)
                        })
                        .collect()
                })
                .unwrap_or_default();
            data.special_card = Some(SpecialCard::Poll { question, options });
        } else if let Some(call) = n.get("call_event").filter(|v| !v.is_null()) {
            let outcome = call
                .get("outcome")
                .and_then(|v| v.as_str())
                .unwrap_or("call")
                .to_string();
            let duration_secs = call.get("duration_secs").and_then(|v| v.as_u64());
            data.special_card = Some(SpecialCard::CallEvent {
                outcome,
                duration_secs,
            });
        } else if let Some(bet) = n.get("bet_card").filter(|v| !v.is_null()) {
            let question = bet
                .get("question")
                .or_else(|| bet.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or("Prediction")
                .to_string();
            data.special_card = Some(SpecialCard::BetCard { question });
        } else if n.get("tonight_plan_id").is_some_and(|v| !v.is_null()) {
            data.special_card = Some(SpecialCard::TonightPlan);
        }

        // 2. OpenGraph link embeddings (`message.embeddings`) — deduplicated by canonical URL
        //    so duplicate server payloads (e.g. create/edit extend bugs) never render doubled cards.
        if let Some(embs) = n.get("embeddings").and_then(|v| v.as_array()) {
            for e in embs {
                let url = e
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let title = e
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let description = e
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let provider_name = e
                    .pointer("/provider/name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let author_name = e
                    .pointer("/author/name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let thumbnail_url = e
                    .pointer("/thumbnail/url")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(resolve_media_url);
                if !url.is_empty() || !title.is_empty() || thumbnail_url.is_some() {
                    let cand = RichEmbed {
                        url,
                        title,
                        description,
                        provider_name,
                        author_name,
                        thumbnail_url,
                    };
                    let key = crate::video_player::canonical_embed_url(&cand.url);
                    if !key.is_empty() {
                        if let Some(existing) = data
                            .embeddings
                            .iter_mut()
                            .find(|ex| crate::video_player::canonical_embed_url(&ex.url) == key)
                        {
                            let cand_richer = (cand.thumbnail_url.is_some()
                                && existing.thumbnail_url.is_none())
                                || (cand.description.len() > existing.description.len())
                                || (cand.title.len() > existing.title.len());
                            if cand_richer {
                                *existing = cand;
                            }
                            continue;
                        }
                    }
                    data.embeddings.push(cand);
                }
            }
        }

        // 3. Attachments (`message.attachments`)
        if let Some(atts) = n.get("attachments").and_then(|v| v.as_array()) {
            for a in atts {
                let filename = a
                    .get("filename")
                    .or_else(|| a.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Attachment")
                    .to_string();
                let url = a
                    .get("url")
                    .and_then(|v| v.as_str())
                    .map(resolve_media_url)
                    .unwrap_or_default();
                let thumbnail_url = a
                    .get("thumbnail_url")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(resolve_media_url);
                let content_type = a
                    .get("content_type")
                    .or_else(|| a.get("original_content_type"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let size_bytes = a
                    .get("size")
                    .or_else(|| a.get("file_size"))
                    .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
                let width = a.get("width").or_else(|| a.get("thumbnail_width")).and_then(|v| v.as_u64()).map(|v| v as u32);
                let height = a.get("height").or_else(|| a.get("thumbnail_height")).and_then(|v| v.as_u64()).map(|v| v as u32);
                let duration_ms = a
                    .get("duration_ms")
                    .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
                let kind = classify_attachment(content_type, &filename);
                if !url.is_empty() || thumbnail_url.is_some() || !filename.is_empty() {
                    data.attachments.push(RichAttachment {
                        filename,
                        url,
                        thumbnail_url,
                        content_type: content_type.to_string(),
                        size_bytes,
                        width,
                        height,
                        duration_ms,
                        kind,
                    });
                }
            }
        }
    }

    if data.special_card.is_some() {
        return data;
    }

    let trimmed = raw_content.trim();
    if trimmed.is_empty() {
        return data;
    }

    // 4. GIF URL detection (klipy / tenor / giphy / .gif)
    if let Some((gif_url, provider)) = detect_gif_url(trimmed) {
        data.gif_url = Some(gif_url.clone());
        data.gif_provider = provider;
        // If the message is ONLY the GIF URL, hide the raw URL text (exact Web parity!)
        let remaining = trimmed.replace(&gif_url, "").trim().to_string();
        if remaining.is_empty() {
            return data;
        }
    }

    // 5. Emoji-only jumbo message
    if data.special_card.is_none() && data.gif_url.is_none() {
        if let Some(emojis) = extract_jumbo_emojis(trimmed) {
            data.blocks.push(RichBlock::EmojiJumbo(emojis));
            return data;
        }
    }

    // 6. Multi-block Markdown parser (supports MULTIPLE fenced code blocks, blockquotes, inline images & rich spans)
    let mut cursor = raw_content;
    while let Some(open_idx) = cursor.find("```") {
        let before = &cursor[..open_idx];
        if !before.trim().is_empty() {
            push_text_chunk_blocks(before, &mut data.blocks);
        }
        let after_open = &cursor[open_idx + 3..];
        let (lang, body_rest) = if let Some(nl) = after_open.find('\n') {
            let header = after_open[..nl].trim();
            if header.len() <= 24 && header.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '#' | '-' | '_' | '.')) {
                (header.to_string(), &after_open[nl + 1..])
            } else {
                (String::new(), after_open)
            }
        } else {
            (String::new(), after_open)
        };
        if let Some(close_idx) = body_rest.find("```") {
            let code = body_rest[..close_idx].trim_end_matches('\n').to_string();
            data.blocks.push(RichBlock::CodeBlock { lang, code });
            cursor = &body_rest[close_idx + 3..];
        } else {
            // Unclosed fence: render as plain text
            push_text_chunk_blocks(&cursor[open_idx..], &mut data.blocks);
            cursor = "";
            break;
        }
    }
    if !cursor.trim().is_empty() {
        push_text_chunk_blocks(cursor, &mut data.blocks);
    }

    data
}

fn ensure_rich_styles() {
    if with_ui(|ui| ui.has_rule("cr::root")) {
        return;
    }
    with_ui(|ui| {
        ui.register_sheet(StyleSheet {
            rules: vec![
                StyleRule {
                    class: "cr::root",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        gap: Some(0.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::block_gap",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::trbl(6.0, 0.0, 0.0, 0.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::url_inline_row",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        gap: Some(0.0),
                        align: Some(Align::Center),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::para_flow",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        wrap: Some(true),
                        gap: Some(0.0),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::plain",
                    base: StylePatch {
                        font_size: Some(14.0),
                        line_height: Some(20.0),
                        color: Some(Color::rgb(244, 244, 245)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::plain_full",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        font_size: Some(14.0),
                        line_height: Some(20.0),
                        color: Some(Color::rgb(244, 244, 245)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::bold",
                    base: StylePatch {
                        font_size: Some(14.0),
                        font_weight: Some(700),
                        line_height: Some(20.0),
                        color: Some(Color::rgb(255, 255, 255)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::italic",
                    base: StylePatch {
                        font_size: Some(14.0),
                        line_height: Some(20.0),
                        color: Some(Color::rgb(212, 212, 216)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::underline",
                    base: StylePatch {
                        font_size: Some(14.0),
                        line_height: Some(20.0),
                        underline: Some(true),
                        color: Some(Color::rgb(244, 244, 245)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::strike",
                    base: StylePatch {
                        font_size: Some(14.0),
                        line_height: Some(20.0),
                        color: Some(Color::rgb(113, 113, 122)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::inline_code",
                    base: StylePatch {
                        pad: Some(Edges::xy(1.0, 5.0)),
                        radius: Some(Corners::all(4.0)),
                        bg: Some(Color::rgba(39, 39, 42, 205)),
                        font_family: Some(FontFamily::Mono),
                        font_size: Some(13.0),
                        color: Some(Color::rgb(228, 228, 231)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::mention",
                    base: StylePatch {
                        pad: Some(Edges::xy(1.0, 4.0)),
                        radius: Some(Corners::all(4.0)),
                        bg: Some(Color::rgba(57, 255, 20, 50)),
                        font_size: Some(14.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(57, 255, 20)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::link",
                    base: StylePatch {
                        font_size: Some(14.0),
                        line_height: Some(20.0),
                        underline: Some(true),
                        color: Some(Color::rgb(57, 255, 20)),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        color: Some(Color::rgb(134, 239, 172)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::quote_row",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        gap: Some(10.0),
                        pad: Some(Edges::xy(2.0, 0.0)),
                        align: Some(Align::Stretch),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::quote_bar",
                    base: StylePatch {
                        w: Some(Size::Px(3.0)),
                        radius: Some(Corners::all(2.0)),
                        bg: Some(Color::rgba(255, 255, 255, 65)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::quote_txt",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        font_size: Some(14.5),
                        line_height: Some(21.0),
                        color: Some(Color::rgb(161, 161, 170)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::code_card",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        max_w: Some(680.0),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgba(39, 39, 42, 205)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 18)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::code_hdr",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(30.0)),
                        pad: Some(Edges::xy(0.0, 10.0)),
                        bg: Some(Color::rgba(255, 255, 255, 10)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Between),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::code_lang",
                    base: StylePatch {
                        font_family: Some(FontFamily::Mono),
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
                    class: "cr::copy_btn",
                    base: StylePatch {
                        h: Some(Size::Px(22.0)),
                        pad: Some(Edges::xy(0.0, 7.0)),
                        gap: Some(4.0),
                        radius: Some(Corners::all(5.0)),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 22)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::copy_ico",
                    base: StylePatch {
                        w: Some(Size::Px(12.0)),
                        h: Some(Size::Px(12.0)),
                        color: Some(Color::rgb(161, 161, 170)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::copy_txt",
                    base: StylePatch {
                        font_size: Some(11.0),
                        color: Some(Color::rgb(212, 212, 216)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::code_body",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(10.0, 12.0)),
                        font_family: Some(FontFamily::Mono),
                        font_size: Some(13.0),
                        line_height: Some(19.0),
                        color: Some(Color::rgb(228, 228, 231)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::gif_wrap",
                    base: StylePatch {
                        gap: Some(4.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::gif_img",
                    base: StylePatch {
                        w: Some(Size::Px(320.0)),
                        h: Some(Size::Px(210.0)),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgb(18, 18, 22)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 18)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::gif_credit",
                    base: StylePatch {
                        font_size: Some(11.0),
                        color: Some(Color::rgb(113, 113, 122)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::inline_img",
                    base: StylePatch {
                        w: Some(Size::Px(340.0)),
                        h: Some(Size::Px(220.0)),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgb(18, 18, 22)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 18)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::jumbo_row",
                    base: StylePatch {
                        gap: Some(6.0),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::jumbo_img",
                    base: StylePatch {
                        w: Some(Size::Px(44.0)),
                        h: Some(Size::Px(44.0)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::embed_card",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        max_w: Some(400.0),
                        pad: Some(Edges::trbl(1.0, 1.0, 1.0, 5.0)),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgb(29, 27, 27)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::embed_inner",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(10.0, 12.0)),
                        gap: Some(5.0),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgb(13, 13, 13)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::link_pill_wrap",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::trbl(12.0, 0.0, 0.0, 0.0)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::link_pill_border",
                    base: StylePatch {
                        pad: Some(Edges::trbl(1.0, 1.0, 1.0, 5.0)),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgb(29, 27, 27)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::link_pill",
                    base: StylePatch {
                        pad: Some(Edges::xy(11.0, 12.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgb(13, 13, 13)),
                        align: Some(Align::Center),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgb(24, 24, 27)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::link_pill_txt",
                    base: StylePatch {
                        font_size: Some(13.5),
                        font_weight: Some(700),
                        color: Some(Color::rgb(250, 250, 250)),
                        underline: Some(true),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::embed_body",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        pad: Some(Edges::xy(10.0, 12.0)),
                        gap: Some(5.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::embed_meta",
                    base: StylePatch {
                        font_size: Some(11.5),
                        color: Some(Color::rgb(161, 161, 170)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::embed_title",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        font_size: Some(14.0),
                        font_weight: Some(600),
                        color: Some(Color::rgb(255, 255, 255)),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        underline: Some(true),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::embed_desc",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        font_size: Some(13.0),
                        line_height: Some(18.0),
                        color: Some(Color::rgb(180, 180, 188)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::embed_thumb",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(180.0)),
                        radius: Some(Corners::all(6.0)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::file_card",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        max_w: Some(400.0),
                        pad: Some(Edges::xy(10.0, 12.0)),
                        gap: Some(10.0),
                        radius: Some(Corners::all(8.0)),
                        bg: Some(Color::rgb(20, 20, 24)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 22)),
                        align: Some(Align::Center),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgb(26, 26, 32)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::file_ico_box",
                    base: StylePatch {
                        w: Some(Size::Px(34.0)),
                        h: Some(Size::Px(34.0)),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgba(255, 255, 255, 14)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Center),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::file_ico",
                    base: StylePatch {
                        w: Some(Size::Px(16.0)),
                        h: Some(Size::Px(16.0)),
                        color: Some(Color::rgb(212, 212, 216)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::file_meta",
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
                    class: "cr::file_name",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        font_size: Some(13.5),
                        font_weight: Some(500),
                        color: Some(Color::rgb(250, 250, 250)),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::file_sub",
                    base: StylePatch {
                        font_size: Some(11.5),
                        color: Some(Color::rgb(161, 161, 170)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_card",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        max_w: Some(384.0),
                        pad: Some(Edges::all(12.0)),
                        gap: Some(10.0),
                        radius: Some(Corners::all(12.0)),
                        bg: forma_core::resolve_token("tawks.card"),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 28)),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_hdr",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        gap: Some(2.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_eyebrow",
                    base: StylePatch {
                        align: Some(Align::Center),
                        gap: Some(4.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_ico",
                    base: StylePatch {
                        w: Some(Size::Px(12.0)),
                        h: Some(Size::Px(12.0)),
                        color: forma_core::resolve_token("tawks.muted"),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_eyebrow_txt",
                    base: StylePatch {
                        font_size: Some(12.0),
                        color: forma_core::resolve_token("tawks.muted"),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_question",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        font_size: Some(14.0),
                        line_height: Some(20.0),
                        font_weight: Some(600),
                        color: forma_core::resolve_token("tawks.fg"),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_opts",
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
                    class: "cr::poll_row",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        align: Some(Align::Center),
                        gap: Some(8.0),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_opt",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        h: Some(Size::Px(32.0)),
                        pad: Some(Edges::xy(0.0, 12.0)),
                        gap: Some(6.0),
                        radius: Some(Corners::all(6.0)),
                        bg: Some(Color::rgba(255, 255, 255, 6)),
                        border_width: Some(1.0),
                        border_color: Some(Color::rgba(255, 255, 255, 32)),
                        align: Some(Align::Center),
                        justify: Some(Justify::Start),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: Some(Color::rgba(255, 255, 255, 16)),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_opt_mine",
                    base: StylePatch {
                        bg: forma_core::resolve_token("tawks.primary"),
                        border_color: forma_core::resolve_token("tawks.primary"),
                        ..Default::default()
                    },
                    hover: Some(StylePatch {
                        bg: forma_core::resolve_token("tawks.primary"),
                        ..Default::default()
                    }),
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_check_ico",
                    base: StylePatch {
                        w: Some(Size::Px(14.0)),
                        h: Some(Size::Px(14.0)),
                        color: forma_core::resolve_token("tawks.primary_fg"),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_opt_lbl",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        font_size: Some(13.0),
                        font_weight: Some(500),
                        max_lines: Some(1),
                        color: forma_core::resolve_token("tawks.fg"),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_opt_lbl_mine",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        font_size: Some(13.0),
                        font_weight: Some(600),
                        max_lines: Some(1),
                        color: forma_core::resolve_token("tawks.primary_fg"),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_bar_track",
                    base: StylePatch {
                        w: Some(Size::Px(64.0)),
                        h: Some(Size::Px(6.0)),
                        radius: Some(Corners::all(999.0)),
                        bg: forma_core::resolve_token("tawks.muted_bg"),
                        overflow: Some(Overflow::Clip),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_bar_fill",
                    base: StylePatch {
                        h: Some(Size::Px(6.0)),
                        radius: Some(Corners::all(999.0)),
                        bg: forma_core::resolve_token("tawks.primary"),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_pct_wrap",
                    base: StylePatch {
                        w: Some(Size::Px(36.0)),
                        align: Some(Align::Center),
                        justify: Some(Justify::End),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_pct_txt",
                    base: StylePatch {
                        font_size: Some(12.0),
                        color: forma_core::resolve_token("tawks.muted"),
                        ..Default::default()
                    },
                    hover: None,
                    pressed: None,
                    focus: None,
                    variants: vec![],
                },
                StyleRule {
                    class: "cr::poll_footer",
                    base: StylePatch {
                        w: Some(Size::Fill),
                        font_size: Some(12.0),
                        color: forma_core::resolve_token("tawks.muted"),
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

#[derive(Clone)]
pub struct ChatMessageBodyProps {
    pub msg: Prop<ChatMsg>,
}

pub struct ChatMessageBody;

impl ChatMessageBody {
    pub fn mount_into(parent: NodeId, props: ChatMessageBodyProps) -> NodeId {
        let root = Self::mount(props);
        with_ui(|ui| ui.append_child(parent, root));
        root
    }

    pub fn mount(props: ChatMessageBodyProps) -> NodeId {
        ensure_rich_styles();
        let root = el_col();
        with_ui(|ui| {
            ui.add_class(root, "cr::root");
        });

        let msg = props.msg.get();
        let rich = &msg.rich;

        // 1. Special cards (Poll / Call / Bet / Tonight's Plan) — mutually exclusive with plain text blocks,
        //    matching Tauri's `message-content.svelte`.
        if let Some(card) = &rich.special_card {
            mount_special_card(root, card, &msg.id);
        } else {
            // 2. Ordered Markdown blocks (Paragraphs, Code Blocks, Blockquotes, Inline Images, Jumbo Emoji)
            for blk in &rich.blocks {
            match blk {
                RichBlock::Paragraph(spans) => {
                    if spans.len() == 1 {
                        if let InlineSpan::Plain(s) = &spans[0] {
                            let t = el_text(s.clone());
                            with_ui(|ui| {
                                ui.add_class(t, "cr::plain_full");
                                ui.append_child(root, t);
                            });
                            continue;
                        }
                    }
                    let is_url_only_row = spans.iter().any(|s| matches!(s, InlineSpan::Link { .. }))
                        && spans.iter().all(|s| match s {
                            InlineSpan::Link { .. } => true,
                            InlineSpan::Plain(p) => p.len() <= 2,
                            _ => false,
                        });
                    let flow = el_row();
                    with_ui(|ui| {
                        ui.add_class(
                            flow,
                            if is_url_only_row {
                                "cr::url_inline_row"
                            } else {
                                "cr::para_flow"
                            },
                        );
                        ui.append_child(root, flow);
                    });
                    for span in spans {
                        match span {
                            InlineSpan::Plain(s) => {
                                let t = el_text(s.clone());
                                with_ui(|ui| {
                                    ui.add_class(t, "cr::plain");
                                    ui.append_child(flow, t);
                                });
                            }
                            InlineSpan::Bold(s) => {
                                let t = el_text(s.clone());
                                with_ui(|ui| {
                                    ui.add_class(t, "cr::bold");
                                    ui.append_child(flow, t);
                                });
                            }
                            InlineSpan::Italic(s) => {
                                let t = el_text(s.clone());
                                with_ui(|ui| {
                                    ui.add_class(t, "cr::italic");
                                    ui.append_child(flow, t);
                                });
                            }
                            InlineSpan::Underline(s) => {
                                let t = el_text(s.clone());
                                with_ui(|ui| {
                                    ui.add_class(t, "cr::underline");
                                    ui.append_child(flow, t);
                                });
                            }
                            InlineSpan::Strike(s) => {
                                let t = el_text(s.clone());
                                with_ui(|ui| {
                                    ui.add_class(t, "cr::strike");
                                    ui.append_child(flow, t);
                                });
                            }
                            InlineSpan::Code(s) => {
                                let t = el_text(s.clone());
                                with_ui(|ui| {
                                    ui.add_class(t, "cr::inline_code");
                                    ui.append_child(flow, t);
                                });
                            }
                            InlineSpan::Mention(s) => {
                                let t = el_text(s.clone());
                                let cls = if is_taggable_mention(s) { "cr::mention" } else { "cr::plain" };
                                with_ui(|ui| {
                                    ui.add_class(t, cls);
                                    ui.append_child(flow, t);
                                });
                            }
                            InlineSpan::Link { label, url } => {
                                let t = el_text(label.clone());
                                let target = url.clone();
                                with_ui(|ui| {
                                    ui.add_class(t, "cr::link");
                                    ui.set_on_press(t, move || {
                                        crate::activity_webview::open_external_url(&target);
                                    });
                                    ui.append_child(flow, t);
                                });
                            }
                        }
                    }
                }
                RichBlock::CodeBlock { lang, code } => {
                    let card = el_col();
                    let hdr = el_row();
                    let lang_lbl = el_text(if lang.is_empty() {
                        "CODE".to_string()
                    } else {
                        lang.to_ascii_uppercase()
                    });
                    let copy_btn = el_row();
                    let copy_ico = el_icon("copy");
                    let copy_txt = el_text("Copy");
                    let body = el_text(code.clone());
                    let code_copy = code.clone();
                    with_ui(|ui| {
                        ui.add_class(card, "cr::code_card");
                        ui.add_class(hdr, "cr::code_hdr");
                        ui.add_class(lang_lbl, "cr::code_lang");
                        ui.add_class(copy_btn, "cr::copy_btn");
                        ui.add_class(copy_ico, "cr::copy_ico");
                        ui.add_class(copy_txt, "cr::copy_txt");
                        ui.add_class(body, "cr::code_body");
                        ui.set_on_press(copy_btn, move || {
                            forma_core::write_clipboard(&code_copy);
                            crate::tawks_runtime::toast_info("Copied code block");
                        });
                        ui.append_child(copy_btn, copy_ico);
                        ui.append_child(copy_btn, copy_txt);
                        ui.append_child(hdr, lang_lbl);
                        ui.append_child(hdr, copy_btn);
                        ui.append_child(card, hdr);
                        ui.append_child(card, body);
                        ui.append_child(root, card);
                    });
                }
                RichBlock::Blockquote(text) => {
                    let row = el_row();
                    let bar = el_col();
                    let t = el_text(text.clone());
                    with_ui(|ui| {
                        ui.add_class(row, "cr::quote_row");
                        ui.add_class(bar, "cr::quote_bar");
                        ui.add_class(t, "cr::quote_txt");
                        ui.append_child(row, bar);
                        ui.append_child(row, t);
                        ui.append_child(root, row);
                    });
                }
                RichBlock::ImageUrl(url) => {
                    let img = el_image(url.clone());
                    let target = url.clone();
                    with_ui(|ui| {
                        ui.add_class(img, "cr::inline_img");
                        ui.set_on_press(img, move || {
                            crate::photo_viewer::open_photo_viewer(
                                crate::photo_viewer::PhotoViewerItem::from_media(
                                    target.clone(),
                                    None,
                                    None,
                                    None,
                                    None,
                                ),
                            );
                        });
                        ui.append_child(root, img);
                    });
                }
                RichBlock::EmojiJumbo(emojis) => {
                    let row = el_row();
                    with_ui(|ui| {
                        ui.add_class(row, "cr::jumbo_row");
                        ui.append_child(root, row);
                    });
                    for em in emojis {
                        let img = el_image(format!("emoji://{em}"));
                        with_ui(|ui| {
                            ui.add_class(img, "cr::jumbo_img");
                            ui.append_child(row, img);
                        });
                    }
                }
            }
        }

        // 3. Inline Animated GIF (`klipy.com` / `tenor.com` / `giphy.com` / `.gif`)
        if let Some(gif_url) = &rich.gif_url {
            let wrap = el_col();
            let img = el_image(gif_url.clone());
            let target = gif_url.clone();
            let prov_label = rich
                .gif_provider
                .as_deref()
                .map(|p| format!("GIF · {p}"))
                .unwrap_or_else(|| "image/gif".to_string());
            with_ui(|ui| {
                ui.add_class(wrap, "cr::gif_wrap");
                ui.add_class(img, "cr::gif_img");
                ui.set_on_press(img, move || {
                    crate::photo_viewer::open_photo_viewer(
                        crate::photo_viewer::PhotoViewerItem::from_media(
                            target.clone(),
                            None,
                            Some(&prov_label),
                            None,
                            None,
                        ),
                    );
                });
                ui.append_child(wrap, img);
                if let Some(prov) = &rich.gif_provider {
                    let cr = ui.mk_text(format!("Powered by {prov}"));
                    ui.add_class(cr, "cr::gif_credit");
                    ui.append_child(wrap, cr);
                }
                ui.append_child(root, wrap);
            });
        }
        }

        // 4. OpenGraph Link Embeds (`message.embeddings`) or compact link card matching Web/Tauri,
        //    plus live Reddit video/media enrichment when Reddit only returned a bare `<title>Reddit</title>`.
        let mut effective_embeds = rich.embeddings.clone();
        if effective_embeds.is_empty()
            && rich.gif_url.is_none()
            && !msg.link_url.is_empty()
            && crate::video_player::is_reddit_post_url(&msg.link_url)
        {
            effective_embeds.push(RichEmbed {
                url: msg.link_url.clone(),
                title: "Reddit".into(),
                description: String::new(),
                provider_name: String::new(),
                author_name: String::new(),
                thumbnail_url: None,
            });
        }

        if !effective_embeds.is_empty() {
            for emb in effective_embeds {
                let is_reddit = crate::video_player::is_reddit_post_url(&emb.url);
                if is_reddit {
                    let slot = el_col();
                    with_ui(|ui| ui.append_child(root, slot));
                    let rev = forma_core::create_signal(0u64);
                    let emb_clone = emb.clone();
                    forma_core::create_effect(move || {
                        let _r = rev.get();
                        with_ui(|ui| ui.clear_children(slot));
                        let reddit_meta = crate::video_player::peek_or_fetch_reddit_meta(
                            &emb_clone.url,
                            move || {
                                if let Some(cur) = rev.try_get() {
                                    rev.set(cur.wrapping_add(1));
                                }
                            },
                        );
                        if let Some(rm) = reddit_meta {
                            let wrap = el_col();
                            let card = el_row();
                            let body = el_col();
                            let target = rm.url.clone();
                            with_ui(|ui| {
                                ui.add_class(wrap, "cr::block_gap");
                                ui.add_class(card, "cr::embed_card");
                                ui.add_class(body, "cr::embed_inner");
                                ui.append_child(card, body);
                                let meta_line = if rm.author.is_empty() {
                                    format!("{} · Reddit", rm.subreddit)
                                } else {
                                    format!("{} · {} · Reddit", rm.subreddit, rm.author)
                                };
                                let m = ui.mk_text(meta_line);
                                ui.add_class(m, "cr::embed_meta");
                                ui.append_child(body, m);
                                let title_txt = if !rm.title.is_empty() {
                                    rm.title.clone()
                                } else if !emb_clone.title.is_empty() {
                                    emb_clone.title.clone()
                                } else {
                                    rm.url.clone()
                                };
                                let t = ui.mk_text(title_txt);
                                ui.add_class(t, "cr::embed_title");
                                if !target.is_empty() {
                                    let u = target.clone();
                                    ui.set_on_press(t, move || {
                                        crate::activity_webview::open_external_url(&u);
                                    });
                                }
                                ui.append_child(body, t);
                                if !rm.description.is_empty() && rm.video_url.is_none() {
                                    let d = ui.mk_text(rm.description.clone());
                                    ui.add_class(d, "cr::embed_desc");
                                    ui.append_child(body, d);
                                }
                                ui.append_child(wrap, card);
                                ui.append_child(slot, wrap);
                            });
                            if let Some(vurl) = rm.video_url {
                                crate::video_player::mount_inline_video(
                                    body,
                                    vurl,
                                    rm.thumbnail_url,
                                    rm.url,
                                    rm.video_width,
                                    rm.video_height,
                                );
                            } else if let Some(thumb) = rm.thumbnail_url {
                                with_ui(|ui| {
                                    let im = ui.create_node(forma_core::NodeKind::Image(thumb));
                                    ui.add_class(im, "cr::embed_thumb");
                                    let u = rm.url.clone();
                                    ui.set_on_press(im, move || {
                                        crate::activity_webview::open_external_url(&u);
                                    });
                                    ui.append_child(body, im);
                                });
                            }
                            return;
                        }
                        // Fallback while loading (or if Reddit fetch failed): single compact card
                        let label = if !emb_clone.title.is_empty() {
                            emb_clone.title.clone()
                        } else {
                            emb_clone.url.clone()
                        };
                        let target = emb_clone.url.clone();
                        let wrap = el_row();
                        let border = el_row();
                        let pill = el_row();
                        let txt = el_text(label);
                        with_ui(|ui| {
                            ui.add_class(wrap, "cr::link_pill_wrap");
                            ui.add_class(border, "cr::link_pill_border");
                            ui.add_class(pill, "cr::link_pill");
                            ui.add_class(txt, "cr::link_pill_txt");
                            if !target.is_empty() {
                                ui.set_on_press(pill, move || {
                                    crate::activity_webview::open_external_url(&target);
                                });
                            }
                            ui.append_child(pill, txt);
                            ui.append_child(border, pill);
                            ui.append_child(wrap, border);
                            ui.append_child(slot, wrap);
                        });
                    });
                    continue;
                }
                let is_simple_link_card = emb.description.is_empty()
                    && emb.provider_name.is_empty()
                    && emb.author_name.is_empty()
                    && emb.thumbnail_url.is_none();
                if is_simple_link_card {
                    let label = if !emb.title.is_empty() {
                        emb.title.clone()
                    } else {
                        emb.url.clone()
                    };
                    let target = emb.url.clone();
                    let wrap = el_row();
                    let border = el_row();
                    let pill = el_row();
                    let txt = el_text(label);
                    with_ui(|ui| {
                        ui.add_class(wrap, "cr::link_pill_wrap");
                        ui.add_class(border, "cr::link_pill_border");
                        ui.add_class(pill, "cr::link_pill");
                        ui.add_class(txt, "cr::link_pill_txt");
                        if !target.is_empty() {
                            ui.set_on_press(pill, move || {
                                crate::activity_webview::open_external_url(&target);
                            });
                        }
                        ui.append_child(pill, txt);
                        ui.append_child(border, pill);
                        ui.append_child(wrap, border);
                        ui.append_child(root, wrap);
                    });
                    continue;
                }
                let wrap = el_col();
                let card = el_row();
                let body = el_col();
                let target = emb.url.clone();
                with_ui(|ui| {
                    ui.add_class(wrap, "cr::block_gap");
                    ui.add_class(card, "cr::embed_card");
                    ui.add_class(body, "cr::embed_inner");
                    ui.append_child(card, body);
                    let meta = match (emb.author_name.is_empty(), emb.provider_name.is_empty()) {
                        (false, false) => format!("{} · {}", emb.author_name, emb.provider_name),
                        (false, true) => emb.author_name.clone(),
                        (true, false) => emb.provider_name.clone(),
                        (true, true) => String::new(),
                    };
                    if !meta.is_empty() {
                        let m = ui.mk_text(meta);
                        ui.add_class(m, "cr::embed_meta");
                        ui.append_child(body, m);
                    }
                    if !emb.title.is_empty() {
                        let t = ui.mk_text(emb.title.clone());
                        ui.add_class(t, "cr::embed_title");
                        if !target.is_empty() {
                            let u = target.clone();
                            ui.set_on_press(t, move || crate::activity_webview::open_external_url(&u));
                        }
                        ui.append_child(body, t);
                    }
                    if !emb.description.is_empty() {
                        let d = ui.mk_text(emb.description.clone());
                        ui.add_class(d, "cr::embed_desc");
                        ui.append_child(body, d);
                    }
                    if let Some(thumb) = &emb.thumbnail_url {
                        let im = ui.create_node(forma_core::NodeKind::Image(thumb.clone()));
                        ui.add_class(im, "cr::embed_thumb");
                        if !target.is_empty() {
                            let u = target.clone();
                            ui.set_on_press(im, move || crate::activity_webview::open_external_url(&u));
                        }
                        ui.append_child(body, im);
                    }
                    ui.append_child(wrap, card);
                    ui.append_child(root, wrap);
                });
            }
        } else if rich.gif_url.is_none()
            && !msg.link_url.is_empty()
            && !is_direct_image_url(&msg.link_url)
        {
            let wrap = el_row();
            let border = el_row();
            let pill = el_row();
            let txt = el_text(msg.link_url.clone());
            let target = msg.link_url.clone();
            with_ui(|ui| {
                ui.add_class(wrap, "cr::link_pill_wrap");
                ui.add_class(border, "cr::link_pill_border");
                ui.add_class(pill, "cr::link_pill");
                ui.add_class(txt, "cr::link_pill_txt");
                ui.set_on_press(pill, move || {
                    crate::activity_webview::open_external_url(&target);
                });
                ui.append_child(pill, txt);
                ui.append_child(border, pill);
                ui.append_child(wrap, border);
                ui.append_child(root, wrap);
            });
        }

        // 5. Attachments (`message.attachments`)
        for att in &rich.attachments {
            match att.kind {
                AttachmentKind::Image => {
                    let src = att
                        .thumbnail_url
                        .clone()
                        .unwrap_or_else(|| att.url.clone());
                    if !src.is_empty() {
                        let img = el_image(src.clone());
                        let full_url = if !att.url.is_empty() {
                            att.url.clone()
                        } else {
                            src
                        };
                        let fname = att.filename.clone();
                        let ctype = att.content_type.clone();
                        let att_w = att.width;
                        let att_h = att.height;
                        let h_px = match (att.width, att.height) {
                            (Some(w), Some(h)) if w > 0 && h > 0 => {
                                ((340.0 * h as f32) / w as f32).clamp(110.0, 280.0).round()
                            }
                            _ => 220.0,
                        };
                        with_ui(|ui| {
                            ui.add_class(img, "cr::inline_img");
                            ui.set_h_px(img, h_px);
                            if !full_url.is_empty() {
                                ui.set_on_press(img, move || {
                                    crate::photo_viewer::open_photo_viewer(
                                        crate::photo_viewer::PhotoViewerItem::from_media(
                                            full_url.clone(),
                                            Some(&fname),
                                            Some(&ctype),
                                            att_w,
                                            att_h,
                                        ),
                                    );
                                });
                            }
                            ui.append_child(root, img);
                        });
                    }
                }
                AttachmentKind::Video if !att.url.is_empty() => {
                    crate::video_player::mount_inline_video(
                        root,
                        att.url.clone(),
                        att.thumbnail_url.clone(),
                        att.url.clone(),
                        att.width,
                        att.height,
                    );
                }
                _ => {
                    let icon_name = match att.kind {
                        AttachmentKind::Video => "film",
                        AttachmentKind::Audio => "music",
                        AttachmentKind::Code => "file-code",
                        AttachmentKind::Archive => "file-archive",
                        AttachmentKind::Document => "file-text",
                        _ => "file",
                    };
                    let card = el_row();
                    let ibox = el_row();
                    let ico = el_icon(icon_name);
                    let meta = el_col();
                    let fname = el_text(att.filename.clone());
                    let mut parts = Vec::new();
                    if let Some(sz) = att.size_bytes {
                        parts.push(format_bytes(sz));
                    }
                    if let Some(ms) = att.duration_ms {
                        parts.push(format_duration_ms(ms));
                    }
                    let sub_str = if parts.is_empty() {
                        "Click to open attachment".to_string()
                    } else {
                        parts.join(" · ")
                    };
                    let sub = el_text(sub_str);
                    let ext_ico = el_icon("external-link");
                    let target = att.url.clone();
                    with_ui(|ui| {
                        ui.add_class(card, "cr::file_card");
                        ui.add_class(ibox, "cr::file_ico_box");
                        ui.add_class(ico, "cr::file_ico");
                        ui.add_class(meta, "cr::file_meta");
                        ui.add_class(fname, "cr::file_name");
                        ui.add_class(sub, "cr::file_sub");
                        ui.add_class(ext_ico, "cr::copy_ico");
                        if !target.is_empty() {
                            ui.set_on_press(card, move || {
                                crate::activity_webview::open_external_url(&target);
                            });
                        }
                        ui.append_child(ibox, ico);
                        ui.append_child(meta, fname);
                        ui.append_child(meta, sub);
                        ui.append_child(card, ibox);
                        ui.append_child(card, meta);
                        ui.append_child(card, ext_ico);
                        ui.append_child(root, card);
                    });
                }
            }
        }

        // Fallback if message was constructed directly with only `body` (e.g. unit tests)
        if rich.is_empty() && !msg.body.is_empty() {
            let t = el_text(msg.body.clone());
            with_ui(|ui| {
                ui.add_class(t, "cr::plain_full");
                ui.append_child(root, t);
            });
        }

        root
    }
}

static POLL_SIGNALS: OnceLock<Mutex<HashMap<String, forma_core::Signal<(Vec<u64>, Option<usize>)>>>> =
    OnceLock::new();

fn fetch_and_apply_poll_results(
    message_id: String,
    state_sig: forma_core::Signal<(Vec<u64>, Option<usize>)>,
) {
    if cfg!(test) || message_id.is_empty() || !crate::stack::is_live_api() {
        return;
    }
    forma_core::spawn_bg(move || {
        if let Some(res) = crate::stack::fetch_chat_poll_results(&message_id) {
            let counts: Vec<u64> = res
                .get("counts")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0)).collect())
                .unwrap_or_default();
            let mine = res.get("mine").and_then(|v| v.as_u64()).map(|n| n as usize);
            if !counts.is_empty() {
                forma_core::post_ui_task(move || {
                    if state_sig.try_get().is_some() {
                        state_sig.set((counts, mine));
                    }
                });
            }
        }
    });
}

/// Called from the live websocket `chat_poll` event when anyone votes in a poll.
pub fn notify_poll_updated(message_id: &str) {
    if message_id.is_empty() {
        return;
    }
    let sig_opt = POLL_SIGNALS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()
        .and_then(|g| g.get(message_id).copied());
    if let Some(sig) = sig_opt {
        fetch_and_apply_poll_results(message_id.to_string(), sig);
    }
}

fn mount_special_card(root: NodeId, card: &SpecialCard, message_id: &str) {
    match card {
        SpecialCard::Poll { question, options } => {
            let box_n = el_col();
            let hdr = el_col();
            let eyebrow = el_row();
            let poll_ico = el_icon("chart-bar-big");
            let poll_lbl = el_text("Poll");
            let q = el_text(question.clone());
            let opts_slot = el_col();
            let footer = el_text("0 votes");
            let init_counts: Vec<u64> = options.iter().map(|(_, v)| *v).collect();
            let labels: Vec<String> = options.iter().map(|(l, _)| l.clone()).collect();
            let state_sig = forma_core::create_signal((init_counts, None::<usize>));
            let mid_owned = message_id.to_string();

            if !mid_owned.is_empty() {
                if let Ok(mut g) = POLL_SIGNALS.get_or_init(|| Mutex::new(HashMap::new())).lock() {
                    g.insert(mid_owned.clone(), state_sig);
                }
                fetch_and_apply_poll_results(mid_owned.clone(), state_sig);
            }

            with_ui(|ui| {
                ui.add_class(box_n, "cr::poll_card");
                ui.add_class(hdr, "cr::poll_hdr");
                ui.add_class(eyebrow, "cr::poll_eyebrow");
                ui.add_class(poll_ico, "cr::poll_ico");
                ui.add_class(poll_lbl, "cr::poll_eyebrow_txt");
                ui.add_class(q, "cr::poll_question");
                ui.add_class(opts_slot, "cr::poll_opts");
                ui.add_class(footer, "cr::poll_footer");

                ui.append_child(eyebrow, poll_ico);
                ui.append_child(eyebrow, poll_lbl);
                ui.append_child(hdr, eyebrow);
                ui.append_child(hdr, q);
                ui.append_child(box_n, hdr);
                ui.append_child(box_n, opts_slot);
                ui.append_child(box_n, footer);
                ui.append_child(root, box_n);
            });

            forma_core::create_effect(move || {
                let (counts, mine) = state_sig.get();
                let total: u64 = counts.iter().sum();
                with_ui(|ui| {
                    ui.clear_children(opts_slot);
                    for (idx, lbl) in labels.iter().enumerate() {
                        let votes = counts.get(idx).copied().unwrap_or(0);
                        let picked = mine == Some(idx);
                        let pct = if total > 0 {
                            ((votes as f64 / total as f64) * 100.0).round() as u64
                        } else {
                            0
                        };

                        let row = ui.mk_row();
                        ui.add_class(row, "cr::poll_row");

                        let btn = ui.mk_row();
                        ui.add_class(btn, "cr::poll_opt");
                        if picked {
                            ui.add_class(btn, "cr::poll_opt_mine");
                            let chk = ui.create_node(forma_core::NodeKind::Icon("check".into()));
                            ui.add_class(chk, "cr::poll_check_ico");
                            ui.append_child(btn, chk);
                        }
                        let lt = ui.mk_text(lbl.clone());
                        ui.add_class(
                            lt,
                            if picked {
                                "cr::poll_opt_lbl_mine"
                            } else {
                                "cr::poll_opt_lbl"
                            },
                        );
                        ui.append_child(btn, lt);

                        let mid_click = mid_owned.clone();
                        let n_opts = labels.len();
                        ui.set_on_press(btn, move || {
                            // Optimistic local toggle/vote
                            state_sig.update(|(cs, cur_mine)| {
                                if cs.len() < n_opts {
                                    cs.resize(n_opts, 0);
                                }
                                if let Some(prev) = *cur_mine {
                                    if prev < cs.len() && cs[prev] > 0 {
                                        cs[prev] -= 1;
                                    }
                                }
                                if *cur_mine == Some(idx) {
                                    *cur_mine = None;
                                } else {
                                    cs[idx] += 1;
                                    *cur_mine = Some(idx);
                                }
                            });
                            if !cfg!(test) && !mid_click.is_empty() && crate::stack::is_live_api() {
                                let mid_net = mid_click.clone();
                                forma_core::spawn_bg(move || {
                                    match crate::stack::vote_chat_poll(&mid_net, idx as i32) {
                                        Ok(res) => {
                                            let next_counts: Vec<u64> = res
                                                .get("counts")
                                                .and_then(|v| v.as_array())
                                                .map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0)).collect())
                                                .unwrap_or_default();
                                            let next_mine = res
                                                .get("mine")
                                                .and_then(|v| v.as_u64())
                                                .map(|n| n as usize);
                                            if !next_counts.is_empty() {
                                                forma_core::post_ui_task(move || {
                                                    if state_sig.try_get().is_some() {
                                                        state_sig.set((next_counts, next_mine));
                                                    }
                                                });
                                            }
                                        }
                                        Err(e) => crate::tawks_runtime::toast_error(&format!("Vote failed: {e}")),
                                    }
                                });
                            }
                        });

                        let track = ui.mk_row();
                        ui.add_class(track, "cr::poll_bar_track");
                        if pct > 0 {
                            let fill = ui.mk_row();
                            ui.add_class(fill, "cr::poll_bar_fill");
                            let fill_w = (64.0 * (pct as f32 / 100.0)).clamp(4.0, 64.0);
                            ui.set_w_px(fill, fill_w);
                            ui.append_child(track, fill);
                        }

                        let pct_wrap = ui.mk_row();
                        ui.add_class(pct_wrap, "cr::poll_pct_wrap");
                        let vt = ui.mk_text(format!("{pct}%"));
                        ui.add_class(vt, "cr::poll_pct_txt");
                        ui.append_child(pct_wrap, vt);

                        ui.append_child(row, btn);
                        ui.append_child(row, track);
                        ui.append_child(row, pct_wrap);
                        ui.append_child(opts_slot, row);
                    }
                    ui.set_text(
                        footer,
                        if total == 1 {
                            "1 vote".to_string()
                        } else {
                            format!("{total} votes")
                        },
                    );
                });
            });
        }
        SpecialCard::CallEvent {
            outcome,
            duration_secs,
        } => {
            let row = el_row();
            let ibox = el_row();
            let ico = el_icon("phone");
            let meta = el_col();
            let title = el_text(format!("Call · {outcome}"));
            let sub = el_text(match duration_secs {
                Some(s) if *s > 0 => format_duration_ms(*s * 1000),
                _ => "Voice call".into(),
            });
            with_ui(|ui| {
                ui.add_class(row, "cr::file_card");
                ui.add_class(ibox, "cr::file_ico_box");
                ui.add_class(ico, "cr::file_ico");
                ui.add_class(meta, "cr::file_meta");
                ui.add_class(title, "cr::file_name");
                ui.add_class(sub, "cr::file_sub");
                ui.append_child(ibox, ico);
                ui.append_child(meta, title);
                ui.append_child(meta, sub);
                ui.append_child(row, ibox);
                ui.append_child(row, meta);
                ui.append_child(root, row);
            });
        }
        SpecialCard::BetCard { question } => {
            let row = el_row();
            let ibox = el_row();
            let ico = el_icon("trending-up");
            let meta = el_col();
            let title = el_text(question.clone());
            let sub = el_text("Lobby Prediction");
            with_ui(|ui| {
                ui.add_class(row, "cr::file_card");
                ui.add_class(ibox, "cr::file_ico_box");
                ui.add_class(ico, "cr::file_ico");
                ui.add_class(meta, "cr::file_meta");
                ui.add_class(title, "cr::file_name");
                ui.add_class(sub, "cr::file_sub");
                ui.append_child(ibox, ico);
                ui.append_child(meta, title);
                ui.append_child(meta, sub);
                ui.append_child(row, ibox);
                ui.append_child(row, meta);
                ui.append_child(root, row);
            });
        }
        SpecialCard::TonightPlan => {
            let row = el_row();
            let ibox = el_row();
            let ico = el_icon("calendar");
            let meta = el_col();
            let title = el_text("Tonight's plan");
            let sub = el_text("Shared friend group plan");
            with_ui(|ui| {
                ui.add_class(row, "cr::file_card");
                ui.add_class(ibox, "cr::file_ico_box");
                ui.add_class(ico, "cr::file_ico");
                ui.add_class(meta, "cr::file_meta");
                ui.add_class(title, "cr::file_name");
                ui.add_class(sub, "cr::file_sub");
                ui.append_child(ibox, ico);
                ui.append_child(meta, title);
                ui.append_child(meta, sub);
                ui.append_child(row, ibox);
                ui.append_child(row, meta);
                ui.append_child(root, row);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_klipy_gif_without_duplicating_raw_url_text() {
        let url = "https://static.klipy.com/ii/806058dc2bb1252215f5013346b7dd2c/84/c5/fjyqLchyx9QLu.gif";
        let rich = parse_message_rich(url, None);
        assert_eq!(rich.gif_url.as_deref(), Some(url));
        assert_eq!(rich.gif_provider.as_deref(), Some("Klipy"));
        assert!(rich.blocks.is_empty(), "standalone GIF URL must not duplicate raw URL text");
    }

    #[test]
    fn parses_code_blocks_inline_code_mentions_links_and_attachments() {
        let raw = "Hey @dazed check `cargo test` and **bold**!\n```rust\nfn main() {}\n```\n> quoted line\nhttps://tawks.app/docs";
        let node = json!({
            "attachments": [
                { "filename": "shot.png", "url": "https://cdn.tawks.app/shot.png", "content_type": "image/png", "width": 800, "height": 600 },
                { "filename": "notes.rs", "url": "https://cdn.tawks.app/notes.rs", "content_type": "text/plain", "size": 2048 }
            ],
            "embeddings": [
                { "url": "https://tawks.app/docs", "title": "Tawks Docs", "description": "Build bots & games", "provider": { "name": "Tawks" } }
            ]
        });
        let rich = parse_message_rich(raw, Some(&node));
        assert!(rich.blocks.iter().any(|b| matches!(b, RichBlock::CodeBlock { lang, code } if lang == "rust" && code == "fn main() {}")));
        assert!(rich.blocks.iter().any(|b| matches!(b, RichBlock::Blockquote(q) if q == "quoted line")));
        assert_eq!(rich.attachments.len(), 2);
        assert_eq!(rich.attachments[0].kind, AttachmentKind::Image);
        assert_eq!(rich.attachments[1].kind, AttachmentKind::Code);
        assert_eq!(rich.embeddings.len(), 1);
        assert_eq!(rich.embeddings[0].title, "Tawks Docs");
    }

    #[test]
    fn deduplicates_doubled_reddit_embeddings_and_mounts_inline_video_player() {
        let reddit_url = "https://www.reddit.com/r/singularity/comments/1yjf9oq/gpt_63_astra_figures_out_what_the_user_was_typing/";
        let node = json!({
            "embeddings": [
                { "url": reddit_url, "title": "Reddit", "description": null, "thumbnail": null },
                { "url": reddit_url, "title": "Reddit", "description": null, "thumbnail": null }
            ]
        });
        let rich = parse_message_rich(reddit_url, Some(&node));
        assert_eq!(
            rich.embeddings.len(),
            1,
            "duplicate server embeddings for the same URL must collapse to 1"
        );

        crate::video_player::seed_reddit_meta_for_test(
            reddit_url,
            crate::video_player::RedditPostMeta {
                url: reddit_url.into(),
                subreddit: "r/singularity".into(),
                author: "u/Distinct-Question-16".into(),
                title: "GPT 6.3 Astra figures out what the user was typing".into(),
                description: String::new(),
                thumbnail_url: Some("https://external-preview.redd.it/thumb.png".into()),
                video_url: Some("https://vxreddit.com/redditvideo.mp4?video_url=x".into()),
                video_width: Some(720),
                video_height: Some(1280),
            },
        );

        forma_core::reset_runtime();
        forma_core::reset_ui();
        let msg = ChatMsg {
            id: "m-reddit".into(),
            channel: "Tawksin".into(),
            author_id: "u1".into(),
            author: "dazed".into(),
            avatar_url: String::new(),
            initials: "DZ".into(),
            time: "9:57 AM".into(),
            body: reddit_url.into(),
            code_block: String::new(),
            link_url: reddit_url.into(),
            rich,
            reactions: vec![],
            pinned: false,
            edited: true,
            is_mine: true,
            is_friend: true,
        };
        let root = ChatMessageBody::mount(ChatMessageBodyProps {
            msg: forma_core::Prop::Static(msg),
        });
        with_ui(|ui| {
            ui.root = Some(root);
            forma_core::compute_layout(ui, 800.0, 900.0, &forma_core::ApproxTextMeasurer);
            let texts: Vec<String> = ui
                .nodes
                .values()
                .filter_map(|n| match &n.kind {
                    forma_core::NodeKind::Text(t) => Some(t.clone()),
                    _ => None,
                })
                .collect();
            assert!(
                texts.iter().any(|t| t.contains("r/singularity")),
                "must render subreddit header, got {texts:?}"
            );
            assert!(
                texts.iter().any(|t| t.contains("GPT 6.3 Astra")),
                "must render enriched Reddit title, got {texts:?}"
            );
            let stage_count = ui
                .nodes
                .values()
                .filter(|n| n.classes.iter().any(|&c| c == "vp::stage"))
                .count();
            assert_eq!(stage_count, 1, "must mount exactly one inline video player stage");
        });
    }
}
