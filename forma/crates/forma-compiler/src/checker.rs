use crate::ast::*;
use std::collections::{HashMap, HashSet};
use syn::visit::{self, Visit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub span: Span,
    pub help: Option<String>,
}

pub const KNOWN_TOKENS: &[&str] = &[
    "surface.0",
    "surface.1",
    "surface.2",
    "surface.3",
    "backdrop",
    "border.subtle",
    "border.default",
    "border.focus",
    "text.primary",
    "text.secondary",
    "text.muted",
    "accent.blue",
    "accent.blue_hover",
    "accent.green",
    "accent.green_hover",
    "accent.red",
    "accent.red_hover",
    "amber.400",
    "tawks.black",
    "tawks.bg",
    "tawks.sidebar",
    "tawks.card",
    "tawks.tile",
    "tawks.hover",
    "tawks.active",
    "tawks.border",
    "tawks.border_strong",
    "tawks.primary",
    "tawks.primary_fg",
    "tawks.fg",
    "tawks.muted",
    "tawks.dim",
];

pub const BUILTIN_ELEMENTS: &[&str] = &[
    "Col", "Row", "Stack", "Scroll", "Overlay", "Popover", "Text", "Icon", "Image", "Button",
    "Input", "Slot",
];

pub fn check_forma(file: &FormaFile) -> Vec<Diagnostic> {
    let mut diags = Vec::new();

    let mut declared_classes: HashMap<&str, Span> = HashMap::new();
    let mut class_variants: HashMap<&str, HashSet<&str>> = HashMap::new();
    for rule in &file.styles {
        declared_classes.insert(rule.class.value.as_str(), rule.class.span);
        let mut vars = HashSet::new();
        for (v, vprops) in &rule.variants {
            vars.insert(v.value.as_str());
            for p in vprops {
                check_style_prop(p, &mut diags);
            }
        }
        class_variants.insert(rule.class.value.as_str(), vars);
        for p in &rule.props {
            check_style_prop(p, &mut diags);
        }
        for p in &rule.hover {
            check_style_prop(p, &mut diags);
        }
        for p in &rule.pressed {
            check_style_prop(p, &mut diags);
        }
        for p in &rule.focus {
            check_style_prop(p, &mut diags);
        }
    }

    // `derived` and non-`bind` props are read-only; `bind` props ARE mutable signals!
    let read_only_vars: HashMap<&str, (&str, Span)> = file
        .deriveds
        .iter()
        .map(|d| (d.name.value.as_str(), ("derived", d.name.span)))
        .chain(
            file.props
                .iter()
                .filter(|p| !p.is_bind)
                .map(|p| (p.name.value.as_str(), ("prop", p.name.span))),
        )
        .collect();

    for s in &file.states {
        if let Err(e) = syn::parse_str::<syn::Expr>(&s.init.value) {
            diags.push(Diagnostic {
                code: "F008",
                severity: Severity::Error,
                message: format!("invalid Rust expression in state `{}`: {e}", s.name.value),
                span: s.init.span,
                help: None,
            });
        }
    }
    for d in &file.deriveds {
        if let Err(e) = syn::parse_str::<syn::Expr>(&d.expr.value) {
            diags.push(Diagnostic {
                code: "F008",
                severity: Severity::Error,
                message: format!("invalid Rust expression in derived `{}`: {e}", d.name.value),
                span: d.expr.span,
                help: None,
            });
        }
    }
    for eff in &file.effects {
        let wrapped = format!("{{ {} }}", eff.value);
        match syn::parse_str::<syn::Block>(&wrapped) {
            Ok(block) => {
                check_readonly_mutations_block(&block, eff.span, &read_only_vars, &mut diags)
            }
            Err(e) => diags.push(Diagnostic {
                code: "F008",
                severity: Severity::Error,
                message: format!("invalid Rust in `effect` block: {e}"),
                span: eff.span,
                help: None,
            }),
        }
    }
    for f in &file.fns {
        match syn::parse_str::<syn::ItemFn>(&f.value) {
            Ok(item) => {
                check_readonly_mutations_block(&item.block, f.span, &read_only_vars, &mut diags)
            }
            Err(e) => diags.push(Diagnostic {
                code: "F008",
                severity: Severity::Error,
                message: format!("invalid Rust function: {e}"),
                span: f.span,
                help: None,
            }),
        }
    }

    let mut used_classes: HashSet<&str> = HashSet::new();
    if let Some(view) = &file.view {
        for node in &view.value {
            check_view_node(
                node,
                &declared_classes,
                &class_variants,
                &read_only_vars,
                &mut used_classes,
                &mut diags,
            );
        }
    }

    for rule in &file.styles {
        if !used_classes.contains(rule.class.value.as_str()) {
            diags.push(Diagnostic {
                code: "F002",
                severity: Severity::Warning,
                message: format!("style class `.{}` is never used in `view`", rule.class.value),
                span: rule.class.span,
                help: Some("remove the unused class or apply it to an element in `view`".into()),
            });
        }
    }

    diags
}

fn check_view_node<'a>(
    node: &'a ViewNode,
    declared_classes: &HashMap<&str, Span>,
    class_variants: &HashMap<&str, HashSet<&str>>,
    read_only_vars: &HashMap<&str, (&str, Span)>,
    used_classes: &mut HashSet<&'a str>,
    diags: &mut Vec<Diagnostic>,
) {
    match node {
        ViewNode::Element(el) => {
            let tag = el.tag.value.as_str();
            let is_builtin = BUILTIN_ELEMENTS.contains(&tag);
            let is_html_trap = matches!(tag, "div" | "Div" | "span" | "Span" | "p" | "P" | "ul" | "li");
            let is_component = !is_html_trap && tag.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false);

            if !is_builtin && !is_component {
                let help = if is_html_trap {
                    Some(
                        "Forma does not use HTML tags; use `Col`, `Row`, `Stack`, `Scroll`, `Overlay`, `Text`, `Button`, or `Input`"
                            .into(),
                    )
                } else {
                    Some(format!(
                        "built-in primitives: {} (or PascalCase component names)",
                        BUILTIN_ELEMENTS.join(", ")
                    ))
                };
                diags.push(Diagnostic {
                    code: "F007",
                    severity: Severity::Error,
                    message: format!("unknown view element `{tag}`"),
                    span: el.tag.span,
                    help,
                });
            }

            for cls in &el.classes {
                used_classes.insert(cls.value.as_str());
                if !declared_classes.contains_key(cls.value.as_str()) {
                    let suggestion = closest_match(&cls.value, declared_classes.keys().copied());
                    diags.push(Diagnostic {
                        code: "F001",
                        severity: Severity::Error,
                        message: format!("unknown style class `.{}`", cls.value),
                        span: cls.span,
                        help: suggestion.map(|s| format!("did you mean `.{s}`?")),
                    });
                }
            }

            for (vname, vexpr) in &el.variants {
                let exists = el.classes.iter().any(|c| {
                    class_variants
                        .get(c.value.as_str())
                        .map(|set| set.contains(vname.value.as_str()))
                        .unwrap_or(false)
                });
                if !exists {
                    diags.push(Diagnostic {
                        code: "F003",
                        severity: Severity::Error,
                        message: format!(
                            "variant `[{}]` is not declared in `style` for any class on `{}`",
                            vname.value, el.tag.value
                        ),
                        span: vname.span,
                        help: Some(format!(
                            "add `[{}] {{ ... }}` inside one of this element's style classes",
                            vname.value
                        )),
                    });
                }
                if let Err(e) = syn::parse_str::<syn::Expr>(&vexpr.value) {
                    diags.push(Diagnostic {
                        code: "F008",
                        severity: Severity::Error,
                        message: format!(
                            "invalid Rust expression in variant `[{}]`: {e}",
                            vname.value
                        ),
                        span: vexpr.span,
                        help: None,
                    });
                }
            }

            for arg in &el.named_args {
                match syn::parse_str::<syn::Expr>(&arg.value.value) {
                    Ok(expr) => {
                        check_readonly_mutations_expr(&expr, arg.value.span, read_only_vars, diags)
                    }
                    Err(e) => diags.push(Diagnostic {
                        code: "F008",
                        severity: Severity::Error,
                        message: format!("invalid Rust expression in `{}`: {e}", arg.name.value),
                        span: arg.value.span,
                        help: None,
                    }),
                }
            }

            for child in &el.children {
                check_view_node(
                    child,
                    declared_classes,
                    class_variants,
                    read_only_vars,
                    used_classes,
                    diags,
                );
            }
        }
        ViewNode::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            if let Err(e) = syn::parse_str::<syn::Expr>(&cond.value) {
                diags.push(Diagnostic {
                    code: "F008",
                    severity: Severity::Error,
                    message: format!("invalid `if` condition: {e}"),
                    span: cond.span,
                    help: None,
                });
            }
            for c in then_body.iter().chain(else_body.iter()) {
                check_view_node(
                    c,
                    declared_classes,
                    class_variants,
                    read_only_vars,
                    used_classes,
                    diags,
                );
            }
        }
        ViewNode::For { iter, body, .. } => {
            if let Err(e) = syn::parse_str::<syn::Expr>(&iter.value) {
                diags.push(Diagnostic {
                    code: "F008",
                    severity: Severity::Error,
                    message: format!("invalid `for` iterable expression: {e}"),
                    span: iter.span,
                    help: None,
                });
            }
            for c in body {
                check_view_node(
                    c,
                    declared_classes,
                    class_variants,
                    read_only_vars,
                    used_classes,
                    diags,
                );
            }
        }
    }
}

fn check_style_prop(prop: &StylePropAst, diags: &mut Vec<Diagnostic>) {
    let val = prop.value.value.trim();
    match prop.name.value.as_str() {
        "w" | "h" => {
            let ok_pct = val.strip_suffix('%').is_some_and(|n| n.parse::<f32>().is_ok());
            if val != "fit" && val != "fill" && !ok_pct && val.parse::<f32>().is_err() {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid size `{val}` for `{}`", prop.name.value),
                    span: prop.value.span,
                    help: Some("expected `fit`, `fill`, a percentage (`50%`), or a number (logical px, e.g. `360`)".into()),
                });
            }
        }
        "wrap" | "underline" | "strikethrough" | "italic" => {
            if !matches!(val, "true" | "false") {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid {} `{val}`", prop.name.value),
                    span: prop.value.span,
                    help: Some("expected `true` or `false`".into()),
                });
            }
        }
        "max_lines" => {
            if val.parse::<u8>().is_err() {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid max_lines `{val}`"),
                    span: prop.value.span,
                    help: Some("expected an integer (e.g. `1`, `2`, `3`)".into()),
                });
            }
        }
        "min_w" | "max_w" | "min_h" | "max_h" | "gap" | "size" | "line_height" | "tracking" | "opacity" | "scale" => {
            if val.parse::<f32>().is_err() {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("expected numeric value for `{}`, found `{val}`", prop.name.value),
                    span: prop.value.span,
                    help: Some("expected a number (e.g. `12`, `0.8`, `0.96`)".into()),
                });
            }
        }
        "animate" => {
            let num = val.strip_suffix("ms").unwrap_or(val);
            if num.parse::<f32>().is_err() {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid animation duration `{val}`"),
                    span: prop.value.span,
                    help: Some("expected milliseconds (e.g. `140ms` or `140`)".into()),
                });
            }
        }
        "rotate" => {
            let num = val
                .strip_suffix("deg")
                .or_else(|| val.strip_suffix("rad"))
                .unwrap_or(val);
            if num.parse::<f32>().is_err() {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid rotation `{val}`"),
                    span: prop.value.span,
                    help: Some("expected degrees or radians (e.g. `90deg`, `-90deg`, `0deg`)".into()),
                });
            }
        }
        "loop" => {
            let parts: Vec<&str> = val.split_whitespace().collect();
            let ok = match parts.as_slice() {
                ["none" | "pulse" | "spin" | "ping" | "bounce" | "wiggle"] => true,
                ["bounce", d] => d.strip_suffix("ms").unwrap_or(d).parse::<u16>().is_ok(),
                _ => false,
            };
            if !ok {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid loop animation `{val}`"),
                    span: prop.value.span,
                    help: Some("expected `none`, `pulse`, `spin`, `ping`, `wiggle`, `bounce`, or `bounce <ms>`".into()),
                });
            }
        }
        "enter" => {
            if !matches!(
                val,
                "none" | "pop" | "slide_up" | "slide_down" | "slide_left" | "slide_right"
            ) {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid enter animation `{val}`"),
                    span: prop.value.span,
                    help: Some(
                        "expected `none`, `pop`, `slide_up`, `slide_down`, `slide_left`, or `slide_right`"
                            .into(),
                    ),
                });
            }
        }
        "effect" => {
            if !matches!(val, "none" | "holo" | "flames" | "frost" | "shimmer" | "glitch") {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("unknown GPU effect `{val}`"),
                    span: prop.value.span,
                    help: Some("expected `none`, `holo`, `flames`, `frost`, `shimmer`, or `glitch`".into()),
                });
            }
        }
        "glow" => {
            if val != "none" {
                let parts: Vec<&str> = val.split_whitespace().collect();
                if parts.len() != 2 || parts[0].parse::<f32>().is_err() {
                    diags.push(Diagnostic {
                        code: "F004",
                        severity: Severity::Error,
                        message: format!("invalid glow `{val}`"),
                        span: prop.value.span,
                        help: Some("expected `none` or `<radius> <color>` (e.g. `14 @tawks.primary`)".into()),
                    });
                } else {
                    check_color_value(parts[1], prop.value.span, diags);
                }
            }
        }
        "font" => {
            if !matches!(val, "sans" | "mono" | "brand") {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid font `{val}`"),
                    span: prop.value.span,
                    help: Some("expected `sans`, `mono`, or `brand`".into()),
                });
            }
        }
        "radius" => {
            if parse_edges_value(val).is_none() {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid radius `{val}`"),
                    span: prop.value.span,
                    help: Some("expected a number (`8`) or `(tl, tr, br, bl)` tuple (`(8, 0, 0, 0)`)".into()),
                });
            }
        }
        "pad" => {
            if parse_edges_value(val).is_none() {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid padding `{val}`"),
                    span: prop.value.span,
                    help: Some("expected a number (`16`) or `(y, x)` tuple (`(8, 16)`)".into()),
                });
            }
        }
        "weight" => {
            if val.parse::<u16>().is_err() {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!(
                        "expected numeric font weight (e.g. `400`, `600`, `700`), found `{val}`"
                    ),
                    span: prop.value.span,
                    help: None,
                });
            }
        }
        "bg" | "color" => check_color_value(val, prop.value.span, diags),
        "border" | "border_t" | "border_r" | "border_b" | "border_l" => {
            let parts: Vec<&str> = val.split_whitespace().collect();
            let ok = match parts.as_slice() {
                [w, c] if w.parse::<f32>().is_ok() => {
                    check_color_value(c, prop.value.span, diags);
                    true
                }
                [w, style, c] if w.parse::<f32>().is_ok() && matches!(*style, "solid" | "dashed") => {
                    check_color_value(c, prop.value.span, diags);
                    true
                }
                _ => false,
            };
            if !ok {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid border `{val}`"),
                    span: prop.value.span,
                    help: Some("expected `<width> [dashed] <color>` (e.g. `1 @border.subtle` or `1 dashed #ffffff33`)".into()),
                });
            }
        }
        "align" => {
            if !matches!(val, "start" | "center" | "end" | "stretch") {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid align `{val}`"),
                    span: prop.value.span,
                    help: Some("expected `start`, `center`, `end`, or `stretch`".into()),
                });
            }
        }
        "justify" => {
            if !matches!(val, "start" | "center" | "end" | "between") {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid justify `{val}`"),
                    span: prop.value.span,
                    help: Some("expected `start`, `center`, `end`, or `between`".into()),
                });
            }
        }
        "overflow" => {
            if !matches!(val, "visible" | "clip") {
                diags.push(Diagnostic {
                    code: "F004",
                    severity: Severity::Error,
                    message: format!("invalid overflow `{val}`"),
                    span: prop.value.span,
                    help: Some("expected `visible` or `clip`".into()),
                });
            }
        }
        other => {
            const KNOWN_PROPS: &[&str] = &[
                "w", "h", "min_w", "max_w", "min_h", "max_h", "pad", "gap", "bg", "color",
                "radius", "border", "border_t", "border_r", "border_b", "border_l",
                "size", "line_height", "weight", "font", "tracking", "underline",
                "strikethrough", "italic", "max_lines", "align", "justify",
                "overflow", "opacity", "scale", "rotate", "glow", "effect", "loop", "enter",
                "animate",
            ];
            let suggestion = closest_match(other, KNOWN_PROPS.iter().copied());
            diags.push(Diagnostic {
                code: "F004",
                severity: Severity::Error,
                message: format!("unknown style property `{other}`"),
                span: prop.name.span,
                help: suggestion.map(|s| format!("did you mean `{s}`?")).or_else(|| {
                    Some("Forma styles are typed, not CSS (e.g. use `bg`, `pad`, `radius`, `size`)".into())
                }),
            });
        }
    }
}

fn check_color_value(val: &str, span: Span, diags: &mut Vec<Diagnostic>) {
    if val == "transparent" {
        return;
    }
    if let Some(tok) = val.strip_prefix('@') {
        if !KNOWN_TOKENS.contains(&tok) {
            let suggestion = closest_match(tok, KNOWN_TOKENS.iter().copied());
            diags.push(Diagnostic {
                code: "F005",
                severity: Severity::Error,
                message: format!("unknown theme token `@{tok}`"),
                span,
                help: suggestion.map(|s| format!("did you mean `@{s}`?")),
            });
        }
        return;
    }
    if let Some(hex) = val.strip_prefix('#') {
        if (hex.len() == 6 || hex.len() == 8) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return;
        }
    }
    diags.push(Diagnostic {
        code: "F004",
        severity: Severity::Error,
        message: format!("invalid color `{val}`"),
        span,
        help: Some("expected `#rrggbb`, `#rrggbbaa`, `transparent`, or a `@theme.token`".into()),
    });
}

pub fn parse_edges_value(val: &str) -> Option<(f32, f32, f32, f32)> {
    let val = val.trim();
    if let Ok(n) = val.parse::<f32>() {
        return Some((n, n, n, n));
    }
    if let Some(inner) = val.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').map(|s| s.trim()).collect();
        if parts.len() == 2 {
            if let (Ok(y), Ok(x)) = (parts[0].parse::<f32>(), parts[1].parse::<f32>()) {
                return Some((y, x, y, x));
            }
        } else if parts.len() == 4 {
            if let (Ok(t), Ok(r), Ok(b), Ok(l)) = (
                parts[0].parse::<f32>(),
                parts[1].parse::<f32>(),
                parts[2].parse::<f32>(),
                parts[3].parse::<f32>(),
            ) {
                return Some((t, r, b, l));
            }
        }
    }
    None
}

struct ReadOnlyMutationChecker<'a> {
    read_only: &'a HashMap<&'a str, (&'a str, Span)>,
    host_span: Span,
    diags: &'a mut Vec<Diagnostic>,
}

impl<'a, 'ast> Visit<'ast> for ReadOnlyMutationChecker<'a> {
    fn visit_expr_assign(&mut self, node: &'ast syn::ExprAssign) {
        if let syn::Expr::Path(p) = &*node.left {
            if let Some(ident) = p.path.get_ident() {
                let name = ident.to_string();
                if let Some(&(kind, _)) = self.read_only.get(name.as_str()) {
                    self.diags.push(Diagnostic {
                        code: "F006",
                        severity: Severity::Error,
                        message: format!("cannot assign to `{kind}` variable `{name}`"),
                        span: self.host_span,
                        help: Some(
                            "only variables declared in `state { ... }` or `bind` props can be mutated"
                                .into(),
                        ),
                    });
                }
            }
        }
        visit::visit_expr_assign(self, node);
    }

    fn visit_expr_binary(&mut self, node: &'ast syn::ExprBinary) {
        let is_compound = matches!(
            node.op,
            syn::BinOp::AddAssign(_)
                | syn::BinOp::SubAssign(_)
                | syn::BinOp::MulAssign(_)
                | syn::BinOp::DivAssign(_)
                | syn::BinOp::RemAssign(_)
        );
        if is_compound {
            if let syn::Expr::Path(p) = &*node.left {
                if let Some(ident) = p.path.get_ident() {
                    let name = ident.to_string();
                    if let Some(&(kind, _)) = self.read_only.get(name.as_str()) {
                        self.diags.push(Diagnostic {
                            code: "F006",
                            severity: Severity::Error,
                            message: format!("cannot mutate `{kind}` variable `{name}`"),
                            span: self.host_span,
                            help: Some(
                                "only variables declared in `state { ... }` or `bind` props can be mutated"
                                    .into(),
                            ),
                        });
                    }
                }
            }
        }
        visit::visit_expr_binary(self, node);
    }
}

fn check_readonly_mutations_block(
    block: &syn::Block,
    span: Span,
    read_only: &HashMap<&str, (&str, Span)>,
    diags: &mut Vec<Diagnostic>,
) {
    let mut v = ReadOnlyMutationChecker {
        read_only,
        host_span: span,
        diags,
    };
    v.visit_block(block);
}

fn check_readonly_mutations_expr(
    expr: &syn::Expr,
    span: Span,
    read_only: &HashMap<&str, (&str, Span)>,
    diags: &mut Vec<Diagnostic>,
) {
    let mut v = ReadOnlyMutationChecker {
        read_only,
        host_span: span,
        diags,
    };
    v.visit_expr(expr);
}

fn closest_match<'a>(needle: &str, candidates: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let mut best: Option<(&'a str, usize)> = None;
    for cand in candidates {
        let d = levenshtein(needle, cand);
        if d <= 2 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((cand, d));
        }
    }
    best.map(|(s, _)| s)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut dp = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        dp[i][0] = i;
    }
    for j in 0..=b.len() {
        dp[0][j] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            dp[i][j] = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
        }
    }
    dp[a.len()][b.len()]
}

pub fn format_diagnostic(filename: &str, src: &str, diag: &Diagnostic) -> String {
    let (line, col, line_text) = offset_to_line_col(src, diag.span.start);
    let sev = match diag.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
    };
    let span_len = (diag.span.end.saturating_sub(diag.span.start))
        .max(1)
        .min(line_text.len().saturating_sub(col.saturating_sub(1)).max(1));
    let gutter = line.to_string();
    let pad = " ".repeat(gutter.len());
    let caret_pad = " ".repeat(col.saturating_sub(1));
    let carets = "^".repeat(span_len);

    let mut out = format!(
        "{sev}[{}]: {}\n{pad} --> {filename}:{line}:{col}\n{pad} |\n{gutter} | {line_text}\n{pad} | {caret_pad}{carets}\n",
        diag.code, diag.message
    );
    if let Some(help) = &diag.help {
        out.push_str(&format!("{pad} = help: {help}\n"));
    }
    out
}

pub fn offset_to_line_col(src: &str, offset: usize) -> (usize, usize, &str) {
    let clamped = offset.min(src.len());
    let before = &src[..clamped];
    let line = before.bytes().filter(|&b| b == b'\n').count() + 1;
    let line_start = before.rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = src[line_start..]
        .find('\n')
        .map(|i| line_start + i)
        .unwrap_or(src.len());
    let col = clamped - line_start + 1;
    (line, col, &src[line_start..line_end])
}
