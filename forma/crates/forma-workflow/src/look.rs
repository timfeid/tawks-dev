//! Exact Rust mirror of `open/web/workflow-ui/src/lib/look.ts` (main).
//! Maps semantic `workflow_model::ui` enums (`Tone`, `State`, `TextRole`, `Gap`, `PageWidth`, etc.)
//! directly to Tailwind class strings consumed by `forma-workflow`'s style compiler.

use crate::eval::{interpolate_scope, EvalScope};
use crate::schema::*;

pub fn gap_cls(g: Gap) -> &'static str {
    match g {
        Gap::None => "gap-0",
        Gap::Tight => "gap-1.5",
        Gap::Normal => "gap-3",
        Gap::Loose => "gap-5",
        Gap::Section => "gap-10",
    }
}

pub fn align_cls(a: Align) -> &'static str {
    match a {
        Align::Stretch => "items-stretch",
        Align::Start => "items-start",
        Align::Center => "items-center",
        Align::End => "items-end",
        Align::Baseline => "items-baseline",
    }
}

pub fn justify_cls(j: Justify) -> &'static str {
    match j {
        Justify::Start => "justify-start",
        Justify::Center => "justify-center",
        Justify::End => "justify-end",
        Justify::Between => "justify-between",
    }
}

#[derive(Clone, Copy)]
pub struct Paint {
    pub text: &'static str,
    pub soft: &'static str,
    pub border: &'static str,
    pub solid: &'static str,
}

pub fn paint_for(tone: &str) -> Option<Paint> {
    Some(match tone {
        "Strong" => Paint {
            text: "text-foreground",
            soft: "bg-foreground/[0.05]",
            border: "border-foreground/20",
            solid: "bg-foreground",
        },
        "Muted" => Paint {
            text: "text-muted-foreground",
            soft: "bg-foreground/[0.03]",
            border: "border-foreground/10",
            solid: "bg-muted-foreground",
        },
        "Faint" => Paint {
            text: "text-muted-foreground/80",
            soft: "bg-foreground/[0.02]",
            border: "border-foreground/5",
            solid: "bg-muted-foreground/50",
        },
        "Primary" => Paint {
            text: "text-primary",
            soft: "bg-primary/10",
            border: "border-primary/30",
            solid: "bg-primary",
        },
        "Success" | "Emerald" => Paint {
            text: "text-emerald-400",
            soft: "bg-emerald-400/10",
            border: "border-emerald-400/30",
            solid: "bg-emerald-400",
        },
        "Warning" | "Amber" => Paint {
            text: "text-amber-400",
            soft: "bg-amber-400/10",
            border: "border-amber-400/30",
            solid: "bg-amber-400",
        },
        "Danger" | "Red" => Paint {
            text: "text-red-400",
            soft: "bg-red-400/10",
            border: "border-red-400/30",
            solid: "bg-red-400",
        },
        "Info" | "Sky" => Paint {
            text: "text-sky-400",
            soft: "bg-sky-400/10",
            border: "border-sky-400/30",
            solid: "bg-sky-400",
        },
        "Live" | "Rose" => Paint {
            text: "text-rose-400",
            soft: "bg-rose-400/10",
            border: "border-rose-400/30",
            solid: "bg-rose-400",
        },
        "Orange" => Paint {
            text: "text-orange-400",
            soft: "bg-orange-400/10",
            border: "border-orange-400/30",
            solid: "bg-orange-400",
        },
        "Yellow" => Paint {
            text: "text-yellow-300",
            soft: "bg-yellow-300/10",
            border: "border-yellow-300/30",
            solid: "bg-yellow-300",
        },
        "Lime" => Paint {
            text: "text-lime-400",
            soft: "bg-lime-400/10",
            border: "border-lime-400/30",
            solid: "bg-lime-400",
        },
        "Green" => Paint {
            text: "text-green-400",
            soft: "bg-green-400/10",
            border: "border-green-400/30",
            solid: "bg-green-400",
        },
        "Teal" | "Cyan" => Paint {
            text: "text-cyan-400",
            soft: "bg-cyan-400/10",
            border: "border-cyan-400/30",
            solid: "bg-cyan-400",
        },
        "Blue" => Paint {
            text: "text-blue-400",
            soft: "bg-blue-400/10",
            border: "border-blue-400/30",
            solid: "bg-blue-400",
        },
        "Indigo" => Paint {
            text: "text-indigo-400",
            soft: "bg-indigo-400/10",
            border: "border-indigo-400/30",
            solid: "bg-indigo-400",
        },
        "Violet" | "Purple" => Paint {
            text: "text-violet-400",
            soft: "bg-violet-400/10",
            border: "border-violet-400/30",
            solid: "bg-violet-400",
        },
        "Fuchsia" => Paint {
            text: "text-fuchsia-400",
            soft: "bg-fuchsia-400/10",
            border: "border-fuchsia-400/30",
            solid: "bg-fuchsia-400",
        },
        "Pink" => Paint {
            text: "text-pink-400",
            soft: "bg-pink-400/10",
            border: "border-pink-400/30",
            solid: "bg-pink-400",
        },
        "Gold" => Paint {
            text: "text-[#d6c49a]",
            soft: "bg-[#bcaa87]/10",
            border: "border-[#bcaa87]/40",
            solid: "bg-[#bcaa87]",
        },
        "Slate" => Paint {
            text: "text-slate-300",
            soft: "bg-slate-400/10",
            border: "border-slate-400/30",
            solid: "bg-slate-400",
        },
        _ => return None,
    })
}

pub fn resolve_tone(raw: &str, scope: &EvalScope<'_>) -> String {
    if raw.is_empty() {
        return "Default".into();
    }
    let s = interpolate_scope(scope, raw);
    if paint_for(&s).is_some() {
        s
    } else {
        "Default".into()
    }
}

pub fn tone_text(tone: &str, fallback: &str) -> &'static str {
    let key = if tone.is_empty() || tone == "Default" {
        fallback
    } else {
        tone
    };
    paint_for(key).map(|p| p.text).unwrap_or("text-foreground")
}

pub fn tone_soft(tone: &str, fallback: &str) -> String {
    let key = if tone.is_empty() || tone == "Default" {
        fallback
    } else {
        tone
    };
    let p = paint_for(key).unwrap_or_else(|| paint_for("Muted").unwrap());
    format!("{} {}", p.soft, p.border)
}

pub fn tone_solid(tone: &str, fallback: &str) -> &'static str {
    let key = if tone.is_empty() || tone == "Default" {
        fallback
    } else {
        tone
    };
    paint_for(key).map(|p| p.solid).unwrap_or("bg-primary")
}

pub fn resolve_state(raw: &str, scope: &EvalScope<'_>) -> String {
    if raw.is_empty() {
        return "Default".into();
    }
    let s = interpolate_scope(scope, raw);
    match s.as_str() {
        "Selected" | "Highlight" | "Muted" | "Disabled" | "Done" | "Success" | "Danger"
        | "Warning" | "Live" | "Pending" => s,
        _ => "Default".into(),
    }
}

pub fn row_state_cls(state: &str) -> &'static str {
    match state {
        "Selected" => "border-primary/50 bg-primary/10",
        "Highlight" => "border-primary/30 bg-primary/[0.06]",
        "Muted" => "border-foreground/5 bg-transparent opacity-50",
        "Disabled" => "border-foreground/5 bg-transparent opacity-40",
        "Done" => "border-foreground/5 bg-transparent",
        "Success" => "border-emerald-400/30 bg-emerald-400/[0.06]",
        "Danger" => "border-red-400/30 bg-red-400/[0.06]",
        "Warning" => "border-amber-400/30 bg-amber-400/[0.06]",
        "Live" => "border-rose-400/30 bg-rose-400/[0.06]",
        "Pending" => "border-foreground/15 bg-transparent",
        _ => "border-foreground/10 bg-foreground/[0.02]",
    }
}

pub fn choice_state_cls(state: &str) -> &'static str {
    match state {
        "Selected" => "transition-all duration-150 border-primary bg-primary/15 text-foreground active:scale-98",
        "Highlight" => "transition-all duration-150 border-primary/40 bg-primary/[0.06] text-foreground hover:bg-primary/10 active:scale-98",
        "Muted" => "transition-all duration-150 border-foreground/5 bg-transparent text-muted-foreground opacity-60",
        "Disabled" => "transition-all duration-150 border-foreground/5 bg-transparent text-muted-foreground opacity-40",
        "Done" => "transition-all duration-150 border-foreground/5 bg-transparent text-muted-foreground line-through",
        "Success" => "transition-all duration-150 border-emerald-400/60 bg-emerald-400/15 text-foreground",
        "Danger" => "transition-all duration-150 border-red-400/60 bg-red-400/15 text-foreground",
        "Warning" => "transition-all duration-150 border-amber-400/60 bg-amber-400/15 text-foreground",
        "Live" => "transition-all duration-150 border-rose-400/60 bg-rose-400/15 text-foreground",
        "Pending" => "transition-all duration-150 border-foreground/20 bg-transparent text-muted-foreground",
        _ => "transition-all duration-150 border-foreground/10 bg-foreground/[0.03] text-foreground hover:border-foreground/25 hover:bg-foreground/[0.06] active:scale-98",
    }
}

pub fn segment_state_cls(state: &str) -> &'static str {
    match state {
        "Selected" => "bg-primary",
        "Highlight" => "bg-primary/60",
        "Muted" | "Disabled" => "bg-foreground/5",
        "Done" => "bg-foreground/30",
        "Success" => "bg-emerald-400",
        "Danger" => "bg-red-400",
        "Warning" => "bg-amber-400",
        "Live" => "bg-rose-400",
        "Pending" => "bg-foreground/20",
        _ => "bg-foreground/10",
    }
}

pub fn text_cls(role: TextRole, tone: &str, style: &TextStyle) -> String {
    let (base, default_tone) = match role {
        TextRole::Display => ("text-3xl font-bold tracking-tight leading-9 sm:text-4xl sm:leading-10", "Strong"),
        TextRole::Title => ("text-2xl font-bold tracking-tight sm:text-3xl", "Strong"),
        TextRole::Heading => ("text-xl font-bold tracking-tight leading-7", "Strong"),
        TextRole::Subheading => ("text-sm font-semibold", "Strong"),
        TextRole::Headline => ("text-base font-semibold sm:text-lg", "Strong"),
        TextRole::Lead => ("max-w-2xl text-base leading-[26px]", "Muted"),
        TextRole::Body => ("text-sm leading-[22px]", "Muted"),
        TextRole::Fine => ("text-xs", "Faint"),
        TextRole::Eyebrow => ("text-xs font-semibold uppercase tracking-wider leading-4", "Primary"),
        TextRole::Code => ("rounded-lg bg-black/30 px-3 py-2 font-mono text-sm", "Strong"),
        TextRole::Stat => ("text-xl font-bold", "Strong"),
    };
    let mut parts = vec![base, tone_text(tone, default_tone)];
    if style.numeric {
        parts.push("whitespace-nowrap");
    }
    if style.struck {
        parts.push("line-through");
    }
    match style.clamp {
        1 => parts.push("line-clamp-1"),
        2 => parts.push("line-clamp-2"),
        3 => parts.push("line-clamp-3"),
        4 => parts.push("line-clamp-4"),
        5 => parts.push("line-clamp-5"),
        6 => parts.push("line-clamp-6"),
        _ => {}
    }
    match style.align {
        TextAlign::Center => parts.push("text-center"),
        TextAlign::End => parts.push("text-right"),
        TextAlign::Start => {}
    }
    parts.join(" ")
}

pub fn panel_cls(tone: &str) -> String {
    match tone {
        "" | "Default" => {
            "rounded-2xl border border-foreground/10 bg-foreground/[0.03] p-5".into()
        }
        "Primary" => "rounded-2xl border border-primary/25 bg-primary/5 p-6".into(),
        other => format!("rounded-2xl border p-5 {}", tone_soft(other, "Muted")),
    }
}

pub fn page_cls(width: PageWidth, backdrop: BackdropTone) -> String {
    let max_w = match width {
        PageWidth::Narrow => "mx-auto w-full max-w-2xl",
        PageWidth::Normal => "mx-auto w-full max-w-4xl",
        PageWidth::Wide => "mx-auto w-full max-w-6xl",
        PageWidth::Full => "w-full",
    };
    let bg = match backdrop {
        BackdropTone::Default => "",
        BackdropTone::Dark => "bg-zinc-950",
        BackdropTone::Black => "bg-black",
    };
    let pad = if forma_core::is_mobile_viewport() {
        "p-4"
    } else {
        "p-6"
    };
    format!("{max_w} flex flex-col gap-8 {pad} {bg}")
}

pub fn action_cls(look: ActionLook, full_width: bool) -> String {
    let base = match look {
        ActionLook::Primary => {
            "inline-flex h-10 items-center justify-center gap-2 rounded-full bg-primary px-5 text-sm font-semibold text-primary-foreground transition-all duration-150 hover:opacity-90 active:scale-97"
        }
        ActionLook::Secondary => {
            "inline-flex h-[42px] items-center justify-center gap-2 rounded-full border border-foreground/20 px-5 text-sm font-semibold text-foreground transition-all duration-150 hover:bg-foreground/5 active:scale-97"
        }
        ActionLook::Ghost => {
            "inline-flex h-10 items-center justify-center gap-2 rounded-full px-5 text-sm font-semibold text-muted-foreground transition-all duration-150 hover:bg-foreground/5 hover:text-foreground active:scale-97"
        }
        ActionLook::Danger => {
            "inline-flex h-10 items-center justify-center gap-2 rounded-full bg-red-500/90 px-5 text-sm font-semibold text-white transition-all duration-150 hover:bg-red-500 active:scale-97"
        }
        ActionLook::Icon => {
            "inline-flex size-9 shrink-0 items-center justify-center rounded-full border border-foreground/15 text-foreground transition-all duration-150 hover:bg-foreground/5 active:scale-95"
        }
        ActionLook::Link => {
            "inline-flex items-center gap-1.5 text-sm font-semibold text-muted-foreground transition-colors duration-150 hover:text-foreground"
        }
    };
    if full_width {
        format!("{base} w-full")
    } else {
        base.into()
    }
}

pub fn link_cls(style: LinkStyle) -> &'static str {
    match style {
        LinkStyle::Plain => "",
        LinkStyle::Inline => "text-primary transition-colors duration-150",
        LinkStyle::Primary => {
            "inline-flex items-center justify-center gap-2 rounded-full bg-primary px-5 py-2.5 text-sm font-semibold text-primary-foreground transition-all duration-150 hover:opacity-90 active:scale-97"
        }
        LinkStyle::Secondary => {
            "inline-flex items-center justify-center gap-2 rounded-full border border-foreground/20 px-5 py-2.5 text-sm font-semibold text-foreground transition-all duration-150 hover:bg-foreground/5 active:scale-97"
        }
        LinkStyle::Card => {
            "flex flex-col rounded-2xl border border-foreground/10 bg-foreground/[0.03] p-5 transition-all duration-150 hover:border-foreground/20 hover:bg-foreground/[0.06]"
        }
        LinkStyle::Entry => "flex flex-col rounded-xl px-3 py-3 transition-colors duration-150 hover:bg-foreground/[0.04]",
    }
}

pub fn icon_size_cls(sz: IconSize) -> &'static str {
    match sz {
        IconSize::Inherit => "size-4",
        IconSize::Small => "size-4",
        IconSize::Medium => "size-5",
        IconSize::Large => "size-6",
    }
}

pub fn media_box_cls(size: UiSize, aspect: Aspect) -> &'static str {
    match (size, aspect) {
        (UiSize::ExtraSmall, _) => "size-5",
        (UiSize::Small, Aspect::Poster | Aspect::Portrait) => "w-24 h-36",
        (UiSize::Small, Aspect::Video | Aspect::Wide) => "w-32 h-20",
        (UiSize::Small, _) => "size-8",
        (UiSize::Medium, Aspect::Auto | Aspect::Square) => "size-12",
        (UiSize::Medium, Aspect::Poster | Aspect::Portrait) => "w-32 h-48",
        (UiSize::Large, Aspect::Auto | Aspect::Square) => "size-20",
        (UiSize::Large, Aspect::Poster | Aspect::Portrait) => "w-44 h-64",
        (UiSize::ExtraLarge, Aspect::Auto | Aspect::Square) => "size-28",
        (UiSize::Medium, _) => "w-40 h-28",
        (UiSize::Large, _) => "w-64 h-40",
        (UiSize::ExtraLarge, _) => "w-96 h-56",
        (UiSize::Fill, Aspect::Square) => "w-full h-52",
        (UiSize::Fill, Aspect::Video) => "w-full h-44",
        (UiSize::Fill, Aspect::Wide) => "w-full h-52",
        (UiSize::Fill, Aspect::Poster | Aspect::Portrait | Aspect::Card) => "w-full h-64",
        (UiSize::Fill, Aspect::Auto) => "w-full h-52",
    }
}

pub fn badge_tone_cls(tone: &str) -> &'static str {
    match tone {
        "Primary" => "rounded-full bg-primary px-2.5 py-0.5 text-xs font-semibold text-primary-foreground",
        "Success" | "Lime" | "Green" | "Emerald" | "Teal" => {
            "rounded-full border border-emerald-400/30 bg-emerald-400/15 px-2.5 py-0.5 text-xs font-semibold text-emerald-400"
        }
        "Warning" | "Orange" | "Amber" | "Yellow" | "Gold" => {
            "rounded-full border border-amber-400/30 bg-amber-400/15 px-2.5 py-0.5 text-xs font-semibold text-amber-400"
        }
        "Danger" | "Live" | "Red" | "Rose" | "Pink" => {
            "rounded-full border border-rose-400/30 bg-rose-400/15 px-2.5 py-0.5 text-xs font-semibold text-rose-400"
        }
        "Info" | "Cyan" | "Sky" | "Blue" => {
            "rounded-full border border-sky-400/30 bg-sky-400/15 px-2.5 py-0.5 text-xs font-semibold text-sky-400"
        }
        "Indigo" | "Violet" | "Purple" | "Fuchsia" => {
            "rounded-full border border-violet-400/30 bg-violet-400/15 px-2.5 py-0.5 text-xs font-semibold text-violet-400"
        }
        _ => "rounded-full bg-foreground/10 px-2.5 py-0.5 text-xs font-medium text-zinc-200",
    }
}

pub fn person_avatar_size(sz: UiSize) -> &'static str {
    match sz {
        UiSize::ExtraSmall => "size-5",
        UiSize::Small => "size-6",
        UiSize::Medium | UiSize::Fill => "size-8",
        UiSize::Large => "size-12",
        UiSize::ExtraLarge => "size-16",
    }
}
