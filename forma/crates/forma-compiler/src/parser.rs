use crate::ast::*;

#[derive(Debug, Clone)]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn starts_with(&self, s: &str) -> bool {
        self.bytes
            .get(self.pos..)
            .is_some_and(|b| b.starts_with(s.as_bytes()))
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            while let Some(b) = self.peek() {
                if b.is_ascii_whitespace() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.starts_with("//") {
                while let Some(b) = self.peek() {
                    self.pos += 1;
                    if b == b'\n' {
                        break;
                    }
                }
            } else if self.starts_with("/*") {
                self.pos += 2;
                while !self.eof() && !self.starts_with("*/") {
                    self.pos += 1;
                }
                if self.starts_with("*/") {
                    self.pos += 2;
                }
            } else {
                break;
            }
        }
    }

    fn skip_inline_ws(&mut self) {
        while let Some(b) = self.peek() {
            if b == b' ' || b == b'\t' || b == b'\r' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn err(&self, start: usize, msg: impl Into<String>) -> ParseError {
        let end = (self.pos).max(start + 1).min(self.bytes.len());
        ParseError {
            message: msg.into(),
            span: Span::new(start, end),
        }
    }

    fn expect_char(&mut self, ch: char) -> Result<(), ParseError> {
        self.skip_ws_and_comments();
        let start = self.pos;
        if self.peek() == Some(ch as u8) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.err(start, format!("expected `{ch}`")))
        }
    }

    fn parse_ident(&mut self) -> Result<Spanned<String>, ParseError> {
        self.skip_ws_and_comments();
        let start = self.pos;
        if let Some(b) = self.peek() {
            if b.is_ascii_alphabetic() || b == b'_' {
                self.pos += 1;
                while let Some(c) = self.peek() {
                    if c.is_ascii_alphanumeric() || c == b'_' {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                return Ok(Spanned::new(
                    self.src[start..self.pos].to_string(),
                    Span::new(start, self.pos),
                ));
            }
        }
        Err(self.err(start, "expected identifier"))
    }

    fn read_braced_raw(&mut self) -> Result<Spanned<String>, ParseError> {
        self.skip_ws_and_comments();
        let start = self.pos;
        self.expect_char('{')?;
        let inner_start = self.pos;
        let mut depth = 1usize;
        while !self.eof() && depth > 0 {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.skip_string_lit()?;
                continue;
            }
            if self.starts_with("//") {
                while !self.eof() && self.bytes[self.pos] != b'\n' {
                    self.pos += 1;
                }
                continue;
            }
            if b == b'{' {
                depth += 1;
            } else if b == b'}' {
                depth -= 1;
                if depth == 0 {
                    let inner_end = self.pos;
                    self.pos += 1;
                    return Ok(Spanned::new(
                        self.src[inner_start..inner_end].to_string(),
                        Span::new(start, self.pos),
                    ));
                }
            }
            self.pos += 1;
        }
        Err(self.err(start, "unclosed `{`"))
    }

    fn skip_string_lit(&mut self) -> Result<String, ParseError> {
        let start = self.pos;
        if self.peek() != Some(b'"') {
            return Err(self.err(start, "expected string literal"));
        }
        self.pos += 1;
        let mut out = String::new();
        while !self.eof() {
            let Some(ch) = self.src[self.pos..].chars().next() else {
                break;
            };
            self.pos += ch.len_utf8();
            if ch == '\\' {
                let Some(esc) = self.src[self.pos..].chars().next() else {
                    break;
                };
                self.pos += esc.len_utf8();
                match esc {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
            } else if ch == '"' {
                return Ok(out);
            } else {
                out.push(ch);
            }
        }
        Err(self.err(start, "unterminated string literal"))
    }

    fn read_balanced_until(&mut self, stops: &[u8]) -> Result<Spanned<String>, ParseError> {
        self.skip_ws_and_comments();
        let start = self.pos;
        let mut paren = 0usize;
        let mut bracket = 0usize;
        let mut brace = 0usize;
        let mut angle = 0usize;
        let mut in_closure_params = false;

        while !self.eof() {
            let b = self.bytes[self.pos];
            if paren == 0
                && bracket == 0
                && brace == 0
                && angle == 0
                && !in_closure_params
                && stops.contains(&b)
            {
                break;
            }
            if b == b'"' {
                self.skip_string_lit()?;
                continue;
            }
            if self.starts_with("//") {
                while !self.eof() && self.bytes[self.pos] != b'\n' {
                    self.pos += 1;
                }
                continue;
            }
            if b == b'|' && paren == 0 && bracket == 0 && brace == 0 && angle == 0 {
                if self.starts_with("||") {
                    self.pos += 2;
                    continue;
                }
                in_closure_params = !in_closure_params;
                self.pos += 1;
                continue;
            }
            match b {
                b'(' => paren += 1,
                b')' => {
                    if paren == 0 {
                        break;
                    }
                    paren -= 1;
                }
                b'[' => bracket += 1,
                b']' => {
                    if bracket == 0 {
                        break;
                    }
                    bracket -= 1;
                }
                b'{' => brace += 1,
                b'}' => {
                    if brace == 0 {
                        break;
                    }
                    brace -= 1;
                }
                b'<' if stops == &[b'=', b',', b'}'] => {
                    angle += 1;
                }
                b'>' if angle > 0 => {
                    angle -= 1;
                }
                _ => {}
            }
            self.pos += 1;
        }

        let raw = self.src[start..self.pos].trim();
        let trim_start =
            start + (self.src[start..self.pos].len() - self.src[start..self.pos].trim_start().len());
        let trim_end = trim_start + raw.len();
        Ok(Spanned::new(raw.to_string(), Span::new(trim_start, trim_end)))
    }

    fn parse_file(&mut self) -> Result<FormaFile, ParseError> {
        let mut file = FormaFile {
            uses: Vec::new(),
            props: Vec::new(),
            states: Vec::new(),
            deriveds: Vec::new(),
            effects: Vec::new(),
            fns: Vec::new(),
            view: None,
            styles: Vec::new(),
        };

        loop {
            self.skip_ws_and_comments();
            if self.eof() {
                break;
            }
            let kw = self.parse_ident()?;
            match kw.value.as_str() {
                "use" => {
                    let item = self.read_balanced_until(&[b';'])?;
                    self.expect_char(';')?;
                    file.uses.push(Spanned::new(
                        format!("use {};", item.value),
                        Span::new(kw.span.start, self.pos),
                    ));
                }
                "props" => {
                    self.expect_char('{')?;
                    loop {
                        self.skip_ws_and_comments();
                        if self.peek() == Some(b'}') {
                            self.pos += 1;
                            break;
                        }
                        let first = self.parse_ident()?;
                        let (is_bind, name, decl_start) = if first.value == "bind" {
                            let n = self.parse_ident()?;
                            (true, n, first.span.start)
                        } else {
                            let s = first.span.start;
                            (false, first, s)
                        };
                        self.expect_char(':')?;
                        let ty = self.read_balanced_until(&[b'=', b',', b'}'])?;
                        let default = if self.peek() == Some(b'=') {
                            self.pos += 1;
                            Some(self.read_balanced_until(&[b',', b'}'])?)
                        } else {
                            None
                        };
                        let end = self.pos;
                        if self.peek() == Some(b',') {
                            self.pos += 1;
                        }
                        file.props.push(PropDecl {
                            is_bind,
                            span: Span::new(decl_start, end),
                            name,
                            ty,
                            default,
                        });
                    }
                }
                "state" => {
                    self.expect_char('{')?;
                    loop {
                        self.skip_ws_and_comments();
                        if self.peek() == Some(b'}') {
                            self.pos += 1;
                            break;
                        }
                        let name = self.parse_ident()?;
                        self.expect_char(':')?;
                        let ty = self.read_balanced_until(&[b'=', b',', b'}'])?;
                        self.expect_char('=')?;
                        let init = self.read_balanced_until(&[b',', b'}'])?;
                        let end = self.pos;
                        if self.peek() == Some(b',') {
                            self.pos += 1;
                        }
                        file.states.push(StateDecl {
                            span: Span::new(name.span.start, end),
                            name,
                            ty,
                            init,
                        });
                    }
                }
                "derived" => {
                    self.expect_char('{')?;
                    loop {
                        self.skip_ws_and_comments();
                        if self.peek() == Some(b'}') {
                            self.pos += 1;
                            break;
                        }
                        let name = self.parse_ident()?;
                        self.expect_char(':')?;
                        let ty = self.read_balanced_until(&[b'=', b',', b'}'])?;
                        self.expect_char('=')?;
                        let expr = self.read_balanced_until(&[b',', b'}'])?;
                        let end = self.pos;
                        if self.peek() == Some(b',') {
                            self.pos += 1;
                        }
                        file.deriveds.push(DerivedDecl {
                            span: Span::new(name.span.start, end),
                            name,
                            ty,
                            expr,
                        });
                    }
                }
                "effect" => {
                    let body = self.read_braced_raw()?;
                    file.effects.push(body);
                }
                "fn" => {
                    let sig_start = kw.span.start;
                    let sig = self.read_balanced_until(&[b'{'])?;
                    let body = self.read_braced_raw()?;
                    let full = format!("fn {} {{ {} }}", sig.value, body.value);
                    file.fns
                        .push(Spanned::new(full, Span::new(sig_start, body.span.end)));
                }
                "view" => {
                    let start = kw.span.start;
                    self.expect_char('{')?;
                    let nodes = self.parse_view_children()?;
                    file.view = Some(Spanned::new(nodes, Span::new(start, self.pos)));
                }
                "style" => {
                    self.expect_char('{')?;
                    loop {
                        self.skip_ws_and_comments();
                        if self.peek() == Some(b'}') {
                            self.pos += 1;
                            break;
                        }
                        file.styles.push(self.parse_style_rule()?);
                    }
                }
                other => {
                    return Err(ParseError {
                        message: format!(
                            "unknown top-level section `{other}` (expected `use`, `props`, `state`, `derived`, `effect`, `fn`, `view`, or `style`)"
                        ),
                        span: kw.span,
                    });
                }
            }
        }

        Ok(file)
    }

    fn parse_view_children(&mut self) -> Result<Vec<ViewNode>, ParseError> {
        let mut nodes = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                break;
            }
            if self.eof() {
                return Err(self.err(self.pos, "unclosed `view` block"));
            }
            nodes.push(self.parse_view_node()?);
        }
        Ok(nodes)
    }

    fn parse_view_node(&mut self) -> Result<ViewNode, ParseError> {
        let ident = self.parse_ident()?;
        match ident.value.as_str() {
            "if" => {
                let cond = self.read_balanced_until(&[b'{'])?;
                self.expect_char('{')?;
                let then_body = self.parse_view_children()?;
                self.skip_ws_and_comments();
                let else_body = if self.starts_with("else") {
                    let save = self.pos;
                    let maybe = self.parse_ident()?;
                    if maybe.value == "else" {
                        self.expect_char('{')?;
                        self.parse_view_children()?
                    } else {
                        self.pos = save;
                        Vec::new()
                    }
                } else {
                    Vec::new()
                };
                Ok(ViewNode::If {
                    cond,
                    then_body,
                    else_body,
                    span: Span::new(ident.span.start, self.pos),
                })
            }
            "for" => {
                let binding = self.parse_ident()?;
                let in_kw = self.parse_ident()?;
                if in_kw.value != "in" {
                    return Err(ParseError {
                        message: "expected `in` after loop binding".into(),
                        span: in_kw.span,
                    });
                }
                let iter = self.read_balanced_until(&[b'{'])?;
                self.expect_char('{')?;
                let body = self.parse_view_children()?;
                Ok(ViewNode::For {
                    binding,
                    iter,
                    body,
                    span: Span::new(ident.span.start, self.pos),
                })
            }
            _ => {
                let start = ident.span.start;
                let mut positional_arg = None;
                let mut named_args = Vec::new();

                self.skip_inline_ws();
                if self.peek() == Some(b'(') {
                    self.pos += 1;
                    loop {
                        self.skip_ws_and_comments();
                        if self.peek() == Some(b')') {
                            self.pos += 1;
                            break;
                        }
                        // Check for `bind name: expr` or `name: expr`
                        let save = self.pos;
                        let is_named = if let Ok(first) = self.parse_ident() {
                            if first.value == "bind" {
                                if let Ok(k) = self.parse_ident() {
                                    self.skip_ws_and_comments();
                                    if self.peek() == Some(b':') && !self.starts_with("::") {
                                        self.pos += 1;
                                        let val = self.read_balanced_until(&[b',', b')'])?;
                                        named_args.push(NamedArg {
                                            is_bind: true,
                                            name: k,
                                            value: val,
                                        });
                                        true
                                    } else {
                                        self.pos = save;
                                        false
                                    }
                                } else {
                                    self.pos = save;
                                    false
                                }
                            } else {
                                self.skip_ws_and_comments();
                                if self.peek() == Some(b':') && !self.starts_with("::") {
                                    self.pos += 1;
                                    let val = self.read_balanced_until(&[b',', b')'])?;
                                    named_args.push(NamedArg {
                                        is_bind: false,
                                        name: first,
                                        value: val,
                                    });
                                    true
                                } else {
                                    self.pos = save;
                                    false
                                }
                            }
                        } else {
                            self.pos = save;
                            false
                        };

                        if !is_named {
                            let arg_start = self.pos;
                            if self.peek() == Some(b'"') {
                                let s = self.skip_string_lit()?;
                                positional_arg = Some(Spanned::new(
                                    ArgValue::StringLit(s),
                                    Span::new(arg_start, self.pos),
                                ));
                            } else {
                                let expr = self.read_balanced_until(&[b',', b')'])?;
                                positional_arg =
                                    Some(Spanned::new(ArgValue::Expr(expr.value), expr.span));
                            }
                        }

                        self.skip_ws_and_comments();
                        if self.peek() == Some(b',') {
                            self.pos += 1;
                        }
                    }
                }

                let mut classes = Vec::new();
                let mut variants = Vec::new();
                loop {
                    let save = self.pos;
                    self.skip_ws_and_comments();
                    if self.peek() == Some(b'.') {
                        self.pos += 1;
                        classes.push(self.parse_ident()?);
                    } else if self.peek() == Some(b'[') {
                        self.pos += 1;
                        let vname = self.parse_ident()?;
                        self.expect_char(':')?;
                        let vexpr = self.read_balanced_until(&[b']'])?;
                        self.expect_char(']')?;
                        variants.push((vname, vexpr));
                    } else {
                        self.pos = save;
                        break;
                    }
                }

                let save_brace = self.pos;
                self.skip_ws_and_comments();
                let children = if self.peek() == Some(b'{') {
                    self.pos += 1;
                    self.parse_view_children()?
                } else {
                    self.pos = save_brace;
                    Vec::new()
                };

                Ok(ViewNode::Element(ElementAst {
                    tag: ident,
                    positional_arg,
                    named_args,
                    classes,
                    variants,
                    children,
                    span: Span::new(start, self.pos),
                }))
            }
        }
    }

    fn parse_style_rule(&mut self) -> Result<StyleRuleAst, ParseError> {
        self.skip_ws_and_comments();
        let start = self.pos;
        self.expect_char('.')?;
        let class = self.parse_ident()?;
        self.expect_char('{')?;

        let mut props = Vec::new();
        let mut hover = Vec::new();
        let mut pressed = Vec::new();
        let mut focus = Vec::new();
        let mut variants = Vec::new();

        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                break;
            }
            if self.peek() == Some(b':') {
                self.pos += 1;
                let state_name = self.parse_ident()?;
                self.expect_char('{')?;
                let block_props = self.parse_style_props_block()?;
                match state_name.value.as_str() {
                    "hover" => hover.extend(block_props),
                    "pressed" => pressed.extend(block_props),
                    "focus" => focus.extend(block_props),
                    other => {
                        return Err(ParseError {
                            message: format!(
                                "unknown style state `:{other}` (expected `:hover`, `:pressed`, or `:focus`)"
                            ),
                            span: state_name.span,
                        });
                    }
                }
            } else if self.peek() == Some(b'[') {
                self.pos += 1;
                let vname = self.parse_ident()?;
                self.expect_char(']')?;
                self.expect_char('{')?;
                let block_props = self.parse_style_props_block()?;
                variants.push((vname, block_props));
            } else {
                props.push(self.parse_style_prop()?);
            }
        }

        Ok(StyleRuleAst {
            class,
            props,
            hover,
            pressed,
            focus,
            variants,
            span: Span::new(start, self.pos),
        })
    }

    fn parse_style_props_block(&mut self) -> Result<Vec<StylePropAst>, ParseError> {
        let mut out = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                break;
            }
            out.push(self.parse_style_prop()?);
        }
        Ok(out)
    }

    fn parse_style_prop(&mut self) -> Result<StylePropAst, ParseError> {
        let name = self.parse_ident()?;
        self.expect_char(':')?;
        self.skip_inline_ws();
        let val_start = self.pos;
        while !self.eof() {
            let b = self.bytes[self.pos];
            if b == b'\n' || b == b';' || b == b'}' {
                break;
            }
            if self.starts_with("//") {
                break;
            }
            self.pos += 1;
        }
        let raw = self.src[val_start..self.pos].trim();
        let val_end = val_start + raw.len();
        if self.peek() == Some(b';') {
            self.pos += 1;
        }
        Ok(StylePropAst {
            span: Span::new(name.span.start, val_end),
            name,
            value: Spanned::new(raw.to_string(), Span::new(val_start, val_end)),
        })
    }
}

pub fn parse_forma(src: &str) -> Result<FormaFile, ParseError> {
    Parser::new(src).parse_file()
}
