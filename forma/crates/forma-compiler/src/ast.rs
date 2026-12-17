#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
}

#[derive(Debug, Clone)]
pub struct Spanned<T> {
    pub value: T,
    pub span: Span,
}

impl<T> Spanned<T> {
    pub fn new(value: T, span: Span) -> Self {
        Self { value, span }
    }
}

#[derive(Debug, Clone)]
pub struct FormaFile {
    pub uses: Vec<Spanned<String>>,
    pub props: Vec<PropDecl>,
    pub states: Vec<StateDecl>,
    pub deriveds: Vec<DerivedDecl>,
    pub effects: Vec<Spanned<String>>,
    pub fns: Vec<Spanned<String>>,
    pub view: Option<Spanned<Vec<ViewNode>>>,
    pub styles: Vec<StyleRuleAst>,
}

#[derive(Debug, Clone)]
pub struct PropDecl {
    pub is_bind: bool,
    pub name: Spanned<String>,
    pub ty: Spanned<String>,
    pub default: Option<Spanned<String>>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct StateDecl {
    pub name: Spanned<String>,
    pub ty: Spanned<String>,
    pub init: Spanned<String>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct DerivedDecl {
    pub name: Spanned<String>,
    pub ty: Spanned<String>,
    pub expr: Spanned<String>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum ViewNode {
    Element(ElementAst),
    If {
        cond: Spanned<String>,
        then_body: Vec<ViewNode>,
        else_body: Vec<ViewNode>,
        span: Span,
    },
    For {
        binding: Spanned<String>,
        iter: Spanned<String>,
        body: Vec<ViewNode>,
        span: Span,
    },
}

#[derive(Debug, Clone)]
pub struct NamedArg {
    pub is_bind: bool,
    pub name: Spanned<String>,
    pub value: Spanned<String>,
}

#[derive(Debug, Clone)]
pub struct ElementAst {
    pub tag: Spanned<String>,
    pub positional_arg: Option<Spanned<ArgValue>>,
    pub named_args: Vec<NamedArg>,
    pub classes: Vec<Spanned<String>>,
    pub variants: Vec<(Spanned<String>, Spanned<String>)>,
    pub children: Vec<ViewNode>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum ArgValue {
    StringLit(String),
    Expr(String),
}

#[derive(Debug, Clone)]
pub struct StyleRuleAst {
    pub class: Spanned<String>,
    pub props: Vec<StylePropAst>,
    pub hover: Vec<StylePropAst>,
    pub pressed: Vec<StylePropAst>,
    pub focus: Vec<StylePropAst>,
    pub variants: Vec<(Spanned<String>, Vec<StylePropAst>)>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct StylePropAst {
    pub name: Spanned<String>,
    pub value: Spanned<String>,
    pub span: Span,
}
