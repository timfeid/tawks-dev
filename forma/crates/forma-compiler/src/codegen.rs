use crate::ast::*;
use crate::checker::{offset_to_line_col, parse_edges_value, BUILTIN_ELEMENTS};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use std::collections::HashSet;
use syn::visit_mut::{self, VisitMut};

#[derive(Debug, Clone)]
pub struct SourceMapEntry {
    pub generated_label: String,
    pub forma_line: usize,
    pub forma_col: usize,
    pub forma_span: Span,
}

#[derive(Debug, Clone)]
pub struct CompiledOutput {
    pub rust_code: String,
    pub source_map: Vec<SourceMapEntry>,
}

struct ReactiveRewriter {
    /// Mutable signals (`state` + `bind` props)
    states: HashSet<String>,
    /// Read-only reactive memos (`derived`)
    deriveds: HashSet<String>,
    /// Read-only props (`props.<name>.get()`)
    props: HashSet<String>,
    shadowed: Vec<HashSet<String>>,
    saw_reactive: bool,
}

impl ReactiveRewriter {
    fn new(states: HashSet<String>, deriveds: HashSet<String>, props: HashSet<String>) -> Self {
        Self {
            states,
            deriveds,
            props,
            shadowed: Vec::new(),
            saw_reactive: false,
        }
    }

    fn is_shadowed(&self, name: &str) -> bool {
        self.shadowed.iter().any(|s| s.contains(name))
    }

    fn is_state(&self, name: &str) -> bool {
        !self.is_shadowed(name) && self.states.contains(name)
    }

    fn is_reactive(&self, name: &str) -> bool {
        !self.is_shadowed(name) && (self.states.contains(name) || self.deriveds.contains(name))
    }

    fn is_prop(&self, name: &str) -> bool {
        !self.is_shadowed(name) && self.props.contains(name)
    }
}

impl VisitMut for ReactiveRewriter {
    fn visit_expr_mut(&mut self, expr: &mut syn::Expr) {
        match expr {
            syn::Expr::Assign(assign) => {
                if let syn::Expr::Path(p) = &*assign.left {
                    if let Some(ident) = p.path.get_ident() {
                        let name = ident.to_string();
                        if self.is_state(&name) {
                            self.saw_reactive = true;
                            self.visit_expr_mut(&mut assign.right);
                            let rhs = &assign.right;
                            *expr = syn::parse_quote!(forma_core::forma_assign(&#ident, #rhs));
                            return;
                        }
                    }
                }
                visit_mut::visit_expr_assign_mut(self, assign);
            }
            syn::Expr::Binary(bin) => {
                let is_compound = matches!(
                    bin.op,
                    syn::BinOp::AddAssign(_)
                        | syn::BinOp::SubAssign(_)
                        | syn::BinOp::MulAssign(_)
                        | syn::BinOp::DivAssign(_)
                        | syn::BinOp::RemAssign(_)
                );
                if is_compound {
                    if let syn::Expr::Path(p) = &*bin.left {
                        if let Some(ident) = p.path.get_ident() {
                            let name = ident.to_string();
                            if self.is_state(&name) {
                                self.saw_reactive = true;
                                self.visit_expr_mut(&mut bin.right);
                                let op = &bin.op;
                                let rhs = &bin.right;
                                *expr = syn::parse_quote!(#ident.update(|__v| *__v #op #rhs));
                                return;
                            }
                        }
                    }
                }
                visit_mut::visit_expr_binary_mut(self, bin);
            }
            syn::Expr::MethodCall(mc) => {
                // Find the root receiver of a method-call chain (e.g. `draft.trim().to_string()`).
                if let Some((root_ident, first_method)) = method_chain_root(mc) {
                    let name = root_ident.to_string();
                    // Allow explicit Signal API calls directly (`messages.update(...)`, `sig.set(...)`, etc.)
                    if self.is_state(&name)
                        && matches!(
                            first_method.as_str(),
                            "update" | "set" | "with" | "get" | "get_untracked" | "try_get" | "is_alive"
                        )
                    {
                        self.saw_reactive = true;
                        rewrite_chain_args(mc, self);
                        return;
                    }
                    if self.is_reactive(&name) && first_method != "into_iter" {
                        self.saw_reactive = true;
                        // Visit all arguments in the chain, then replace the root receiver with `__v`
                        let mut chain = mc.clone();
                        rewrite_chain_args(&mut chain, self);
                        replace_chain_root(&mut chain, syn::parse_quote!(__v));
                        *expr = syn::parse_quote!(#root_ident.with(|__v| #chain));
                        return;
                    }
                }
                visit_mut::visit_expr_method_call_mut(self, mc);
            }
            syn::Expr::Path(p) => {
                if let Some(ident) = p.path.get_ident() {
                    let name = ident.to_string();
                    if self.is_reactive(&name) {
                        self.saw_reactive = true;
                        *expr = syn::parse_quote!(#ident.get());
                        return;
                    } else if self.is_prop(&name) {
                        self.saw_reactive = true;
                        *expr = syn::parse_quote!(props.#ident.get());
                        return;
                    }
                }
                visit_mut::visit_expr_path_mut(self, p);
            }
            syn::Expr::Closure(cl) => {
                let mut locals = HashSet::new();
                for input in &cl.inputs {
                    if let syn::Pat::Ident(pi) = input {
                        locals.insert(pi.ident.to_string());
                    }
                }
                self.shadowed.push(locals);
                self.visit_expr_mut(&mut cl.body);
                self.shadowed.pop();
            }
            syn::Expr::Macro(em) => {
                if em.mac.path.is_ident("format") || em.mac.path.is_ident("vec") {
                    if let Ok(mut args) = em
                        .mac
                        .parse_body_with(
                            syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated,
                        )
                    {
                        for arg in args.iter_mut() {
                            self.visit_expr_mut(arg);
                        }
                        em.mac.tokens = quote!(#args);
                    }
                }
            }
            _ => visit_mut::visit_expr_mut(self, expr),
        }
    }
}

fn method_chain_root(mc: &syn::ExprMethodCall) -> Option<(syn::Ident, String)> {
    match &*mc.receiver {
        syn::Expr::Path(p) => p
            .path
            .get_ident()
            .cloned()
            .map(|id| (id, mc.method.to_string())),
        syn::Expr::MethodCall(inner) => method_chain_root(inner),
        _ => None,
    }
}

fn rewrite_chain_args(mc: &mut syn::ExprMethodCall, rw: &mut ReactiveRewriter) {
    for arg in mc.args.iter_mut() {
        rw.visit_expr_mut(arg);
    }
    if let syn::Expr::MethodCall(inner) = &mut *mc.receiver {
        rewrite_chain_args(inner, rw);
    }
}

fn replace_chain_root(mc: &mut syn::ExprMethodCall, replacement: syn::Expr) {
    match &mut *mc.receiver {
        syn::Expr::Path(_) => *mc.receiver = replacement,
        syn::Expr::MethodCall(inner) => replace_chain_root(inner, replacement),
        _ => {}
    }
}

fn view_uses_slot(nodes: &[ViewNode]) -> bool {
    for n in nodes {
        match n {
            ViewNode::Element(el) => {
                if el.tag.value == "Slot" || view_uses_slot(&el.children) {
                    return true;
                }
            }
            ViewNode::If {
                then_body,
                else_body,
                ..
            } => {
                if view_uses_slot(then_body) || view_uses_slot(else_body) {
                    return true;
                }
            }
            ViewNode::For { body, .. } => {
                if view_uses_slot(body) {
                    return true;
                }
            }
        }
    }
    false
}

pub fn generate_rust(component_name: &str, src: &str, file: &FormaFile) -> CompiledOutput {
    let mut source_map = Vec::new();

    // `bind` props behave identically to `state` signals inside the component!
    let mut state_names: HashSet<String> =
        file.states.iter().map(|s| s.name.value.clone()).collect();
    let mut prop_names: HashSet<String> = HashSet::new();
    for p in &file.props {
        if p.is_bind {
            state_names.insert(p.name.value.clone());
        } else {
            prop_names.insert(p.name.value.clone());
        }
    }
    let derived_names: HashSet<String> =
        file.deriveds.iter().map(|d| d.name.value.clone()).collect();

    let comp_ident = format_ident!("{}", component_name);
    let props_struct_ident = format_ident!("{}Props", component_name);
    let has_slot = file
        .view
        .as_ref()
        .map(|v| view_uses_slot(&v.value))
        .unwrap_or(false);

    // 1. `use` statements
    let uses_ts: Vec<TokenStream> = file
        .uses
        .iter()
        .filter_map(|u| u.value.parse::<TokenStream>().ok())
        .collect();

    // 2. Props struct (`bind` props are `Signal<T>`, normal props are `Prop<T>`, optional `children` slot)
    let mut prop_fields: Vec<TokenStream> = file
        .props
        .iter()
        .map(|p| {
            let name = format_ident!("{}", p.name.value);
            let ty: TokenStream = p.ty.value.parse().unwrap_or_else(|_| quote!(String));
            if p.is_bind {
                quote!(pub #name: forma_core::Signal<#ty>)
            } else {
                quote!(pub #name: forma_core::Prop<#ty>)
            }
        })
        .collect();
    if has_slot {
        prop_fields.push(quote!(pub children: Option<std::rc::Rc<dyn Fn(forma_core::NodeId)>>));
    }

    // 3. Setup statements: unwrap `bind` props into local `Copy` Signal vars first
    let mut setup_stmts: Vec<TokenStream> = Vec::new();
    for p in &file.props {
        if p.is_bind {
            let name = format_ident!("{}", p.name.value);
            setup_stmts.push(quote!(let #name = props.#name;));
        }
    }
    if has_slot {
        setup_stmts.push(quote!(let __slot_children = props.children.clone();));
    }

    for s in &file.states {
        let (line, col, _) = offset_to_line_col(src, s.span.start);
        source_map.push(SourceMapEntry {
            generated_label: format!("state:{}", s.name.value),
            forma_line: line,
            forma_col: col,
            forma_span: s.span,
        });
        let name = format_ident!("{}", s.name.value);
        let ty: TokenStream = s.ty.value.parse().unwrap_or_else(|_| quote!(_));
        let mut init: syn::Expr = syn::parse_str(&s.init.value).expect("checked state init");
        let mut rw =
            ReactiveRewriter::new(state_names.clone(), derived_names.clone(), prop_names.clone());
        rw.visit_expr_mut(&mut init);
        setup_stmts.push(quote!(
            let #name: forma_core::Signal<#ty> = forma_core::create_signal(#init);
        ));
    }

    for d in &file.deriveds {
        let (line, col, _) = offset_to_line_col(src, d.span.start);
        source_map.push(SourceMapEntry {
            generated_label: format!("derived:{}", d.name.value),
            forma_line: line,
            forma_col: col,
            forma_span: d.span,
        });
        let name = format_ident!("{}", d.name.value);
        let ty: TokenStream = d.ty.value.parse().unwrap_or_else(|_| quote!(_));
        let mut expr: syn::Expr = syn::parse_str(&d.expr.value).expect("checked derived expr");
        let mut rw =
            ReactiveRewriter::new(state_names.clone(), derived_names.clone(), prop_names.clone());
        rw.visit_expr_mut(&mut expr);
        let clone_props = if !prop_names.is_empty() {
            quote!(let props = props.clone();)
        } else {
            quote!()
        };
        setup_stmts.push(quote!(
            let #name: forma_core::Memo<#ty> = {
                #clone_props
                forma_core::create_memo(move || -> #ty { #expr })
            };
        ));
    }

    let mut fn_names: HashSet<String> = HashSet::new();
    for f in &file.fns {
        let (line, col, _) = offset_to_line_col(src, f.span.start);
        let mut item: syn::ItemFn = syn::parse_str(&f.value).expect("checked fn");
        let fname = item.sig.ident.clone();
        let prev_fn_clones: Vec<TokenStream> = fn_names
            .iter()
            .map(|n| {
                let id = format_ident!("{}", n);
                quote!(let #id = #id.clone();)
            })
            .collect();
        fn_names.insert(fname.to_string());
        source_map.push(SourceMapEntry {
            generated_label: format!("fn:{fname}"),
            forma_line: line,
            forma_col: col,
            forma_span: f.span,
        });
        let mut rw =
            ReactiveRewriter::new(state_names.clone(), derived_names.clone(), prop_names.clone());
        rw.visit_block_mut(&mut item.block);
        let inputs = &item.sig.inputs;
        let output = &item.sig.output;
        let body = &item.block;
        let clone_props = if !prop_names.is_empty() {
            quote!(let props = props.clone();)
        } else {
            quote!()
        };
        setup_stmts.push(quote!(
            let #fname = {
                #clone_props
                #(#prev_fn_clones)*
                move |#inputs| #output #body
            };
        ));
    }

    for (idx, eff) in file.effects.iter().enumerate() {
        let (line, col, _) = offset_to_line_col(src, eff.span.start);
        source_map.push(SourceMapEntry {
            generated_label: format!("effect:{idx}"),
            forma_line: line,
            forma_col: col,
            forma_span: eff.span,
        });
        let wrapped = format!("{{ {} }}", eff.value);
        let mut block: syn::Block = syn::parse_str(&wrapped).expect("checked effect block");
        let mut rw =
            ReactiveRewriter::new(state_names.clone(), derived_names.clone(), prop_names.clone());
        rw.visit_block_mut(&mut block);
        let clone_props = if !prop_names.is_empty() {
            quote!(let props = props.clone();)
        } else {
            quote!()
        };
        let fn_clones: Vec<TokenStream> = fn_names
            .iter()
            .map(|n| {
                let id = format_ident!("{}", n);
                quote!(let #id = #id.clone();)
            })
            .collect();
        setup_stmts.push(quote!({
            #clone_props
            #(#fn_clones)*
            forma_core::create_effect(move || #block);
        }));
    }

    // 7. Scoped StyleSheet generation (classes scoped as `"Component::class"`!)
    let style_rules_ts: Vec<TokenStream> = file
        .styles
        .iter()
        .map(|rule| {
            let scoped_cls = format!("{}::{}", component_name, rule.class.value);
            let base = gen_style_patch(&rule.props);
            let hover = if rule.hover.is_empty() {
                quote!(None)
            } else {
                let p = gen_style_patch(&rule.hover);
                quote!(Some(#p))
            };
            let pressed = if rule.pressed.is_empty() {
                quote!(None)
            } else {
                let p = gen_style_patch(&rule.pressed);
                quote!(Some(#p))
            };
            let focus = if rule.focus.is_empty() {
                quote!(None)
            } else {
                let p = gen_style_patch(&rule.focus);
                quote!(Some(#p))
            };
            let variants: Vec<TokenStream> = rule
                .variants
                .iter()
                .map(|(vname, vprops)| {
                    let vn = &vname.value;
                    let vp = gen_style_patch(vprops);
                    quote!(forma_core::VariantBlock { name: #vn, patch: #vp })
                })
                .collect();
            quote!(
                forma_core::StyleRule {
                    class: #scoped_cls,
                    base: #base,
                    hover: #hover,
                    pressed: #pressed,
                    focus: #focus,
                    variants: vec![#(#variants),*],
                }
            )
        })
        .collect();

    // 8. View generation
    let mut counter = 0usize;
    let ctx = ViewGenCtx {
        component_name,
        states: &state_names,
        deriveds: &derived_names,
        props: &prop_names,
        fns: &fn_names,
    };

    let parent_param = format_ident!("__parent");
    let mut view_stmts = Vec::new();
    let root_ident = if let Some(view) = &file.view {
        if view.value.len() == 1 && !matches!(view.value[0], ViewNode::If { .. } | ViewNode::For { .. })
        {
            gen_view_node(
                &view.value[0],
                Some(parent_param.clone()),
                &ctx,
                &HashSet::new(),
                &mut counter,
                &mut view_stmts,
            )
        } else {
            let anchor = format_ident!("__comp_root");
            view_stmts.push(quote!(let #anchor = forma_core::el_slot();));
            view_stmts.push(quote!(
                if let Some(__p) = #parent_param {
                    forma_core::with_ui(|ui| ui.append_child(__p, #anchor));
                }
            ));
            for n in &view.value {
                gen_view_node(
                    n,
                    Some(format_ident!("__comp_root_opt")),
                    &ctx,
                    &HashSet::new(),
                    &mut counter,
                    &mut view_stmts,
                );
            }
            // Inject `__comp_root_opt` right after creating `__comp_root`
            view_stmts.insert(2, quote!(let __comp_root_opt = Some(#anchor);));
            anchor
        }
    } else {
        view_stmts.push(quote!(let __root = forma_core::el_col();));
        format_ident!("__root")
    };

    let has_props = !file.props.is_empty() || has_slot;
    let props_param = if has_props {
        quote!(props: #props_struct_ident)
    } else {
        quote!(_props: #props_struct_ident)
    };
    let props_rc = if has_props {
        quote!(let props = std::rc::Rc::new(props);)
    } else {
        quote!()
    };

    let tokens = quote! {
        // Generated by forma-compiler — do not edit directly.
        #(#uses_ts)*

        #[allow(dead_code)]
        pub struct #comp_ident;

        #[allow(dead_code)]
        pub struct #props_struct_ident {
            #(#prop_fields),*
        }

        #[allow(dead_code)]
        pub type Props = #props_struct_ident;

        #[allow(dead_code)]
        pub fn stylesheet() -> forma_core::StyleSheet {
            forma_core::StyleSheet {
                rules: vec![#(#style_rules_ts),*],
            }
        }

        #[allow(unused_variables, unused_mut, unused_braces, dead_code, clippy::all)]
        pub fn mount_into(__parent: Option<forma_core::NodeId>, #props_param) -> forma_core::NodeId {
            forma_core::with_ui(|ui| ui.register_sheet(stylesheet()));
            #props_rc
            #(#setup_stmts)*
            #(#view_stmts)*
            #root_ident
        }

        #[allow(dead_code)]
        pub fn mount(props: #props_struct_ident) -> forma_core::NodeId {
            let root = mount_into(None, props);
            forma_core::with_ui(|ui| ui.root = Some(root));
            root
        }

        #[allow(dead_code)]
        impl #comp_ident {
            pub fn mount(props: #props_struct_ident) -> forma_core::NodeId {
                mount(props)
            }
            pub fn mount_into(parent: forma_core::NodeId, props: #props_struct_ident) -> forma_core::NodeId {
                mount_into(Some(parent), props)
            }
        }
    };

    CompiledOutput {
        rust_code: tokens.to_string(),
        source_map,
    }
}

struct ViewGenCtx<'a> {
    component_name: &'a str,
    states: &'a HashSet<String>,
    deriveds: &'a HashSet<String>,
    props: &'a HashSet<String>,
    fns: &'a HashSet<String>,
}

fn gen_view_node(
    node: &ViewNode,
    parent: Option<syn::Ident>,
    ctx: &ViewGenCtx<'_>,
    loop_vars: &HashSet<String>,
    counter: &mut usize,
    out: &mut Vec<TokenStream>,
) -> syn::Ident {
    *counter += 1;
    let id = format_ident!("__n{}", *counter);

    match node {
        ViewNode::Element(el) => {
            let tag = el.tag.value.as_str();
            let is_builtin = BUILTIN_ELEMENTS.contains(&tag);

            // Handle child component instantiation (e.g., `Modal(bind open: open, title: "Settings") { ... }`)
            if !is_builtin {
                let comp_ident = format_ident!("{}", tag);
                let props_ident = format_ident!("{}Props", tag);
                let mut field_inits: Vec<TokenStream> = Vec::new();

                for arg in &el.named_args {
                    let fname = format_ident!("{}", arg.name.value);
                    if arg.is_bind {
                        // Pass raw `Signal<T>` handle directly without `.get()`!
                        let expr: syn::Expr =
                            syn::parse_str(&arg.value.value).expect("checked bind arg");
                        field_inits.push(quote!(#fname: #expr));
                    } else {
                        let mut expr: syn::Expr =
                            syn::parse_str(&arg.value.value).expect("checked prop arg");
                        let mut rw = ReactiveRewriter::new(
                            ctx.states.clone(),
                            ctx.deriveds.clone(),
                            ctx.props.clone(),
                        );
                        rw.shadowed.push(loop_vars.clone());
                        rw.visit_expr_mut(&mut expr);
                        if rw.saw_reactive {
                            let clone_props = if !ctx.props.is_empty() {
                                quote!(let props = props.clone();)
                            } else {
                                quote!()
                            };
                            field_inits.push(quote!(
                                #fname: {
                                    #clone_props
                                    forma_core::Prop::Dynamic(std::rc::Rc::new(move || #expr))
                                }
                            ));
                        } else {
                            field_inits.push(quote!(#fname: forma_core::Prop::from(#expr)));
                        }
                    }
                }

                if !el.children.is_empty() {
                    let mut slot_stmts = Vec::new();
                    let slot_parent = format_ident!("__slot_parent_opt");
                    for child in &el.children {
                        gen_view_node(
                            child,
                            Some(slot_parent.clone()),
                            ctx,
                            loop_vars,
                            counter,
                            &mut slot_stmts,
                        );
                    }
                    let clone_props = if !ctx.props.is_empty() {
                        quote!(let props = props.clone();)
                    } else {
                        quote!()
                    };
                    let fn_clones: Vec<TokenStream> = ctx
                        .fns
                        .iter()
                        .map(|fn_name| {
                            let fi = format_ident!("{}", fn_name);
                            quote!(let #fi = #fi.clone();)
                        })
                        .collect();
                    field_inits.push(quote!(
                        children: Some({
                            #clone_props
                            #(#fn_clones)*
                            std::rc::Rc::new(move |__slot_parent: forma_core::NodeId| {
                                let __slot_parent_opt = Some(__slot_parent);
                                #(#slot_stmts)*
                            })
                        })
                    ));
                }

                let p = parent.expect("component must be mounted inside a parent");
                out.push(quote!(
                    let #id = if let Some(__p) = #p {
                        #comp_ident::mount_into(__p, #props_ident { #(#field_inits,)* })
                    } else {
                        #comp_ident::mount(#props_ident { #(#field_inits,)* })
                    };
                ));
                return id;
            }

            // Built-in elements
            match tag {
                "Col" => out.push(quote!(let #id = forma_core::el_col();)),
                "Row" => out.push(quote!(let #id = forma_core::el_row();)),
                "Stack" => out.push(quote!(let #id = forma_core::el_stack();)),
                "Scroll" => out.push(quote!(let #id = forma_core::el_scroll();)),
                "Overlay" => out.push(quote!(let #id = forma_core::el_overlay();)),
                "Popover" => out.push(quote!(let #id = forma_core::el_popover();)),
                "Slot" => {
                    out.push(quote!(let #id = forma_core::el_slot();));
                    if let Some(p) = &parent {
                        out.push(quote!(
                            if let Some(__p) = #p {
                                forma_core::with_ui(|ui| ui.append_child(__p, #id));
                            }
                        ));
                    }
                    out.push(quote!(
                        if let Some(ref __render_children) = __slot_children {
                            __render_children(#id);
                        }
                    ));
                    return id;
                }
                "Text" => {
                    out.push(quote!(let #id = forma_core::el_text("");));
                    if let Some(arg) = &el.positional_arg {
                        emit_text_binding(&id, &arg.value, ctx, loop_vars, out);
                    }
                }
                "Icon" => {
                    out.push(quote!(let #id = forma_core::el_icon("");));
                    if let Some(arg) = &el.positional_arg {
                        emit_text_binding(&id, &arg.value, ctx, loop_vars, out);
                    }
                }
                "Image" => {
                    out.push(quote!(let #id = forma_core::el_image("");));
                    if let Some(arg) = &el.positional_arg {
                        emit_text_binding(&id, &arg.value, ctx, loop_vars, out);
                    }
                }
                "Button" => {
                    out.push(quote!(let #id = forma_core::el_button("");));
                    if let Some(arg) = &el.positional_arg {
                        emit_text_binding(&id, &arg.value, ctx, loop_vars, out);
                    }
                }
                "Input" => {
                    out.push(quote!(let #id = forma_core::el_input();));
                }
                _ => out.push(quote!(let #id = forma_core::el_col();)),
            }

            // Apply scoped classes (`"ComponentName::class"`)
            for cls in &el.classes {
                let scoped = format!("{}::{}", ctx.component_name, cls.value);
                out.push(quote!(forma_core::with_ui(|ui| ui.add_class(#id, #scoped));));
            }

            // Apply reactive variants `[high: is_high]`
            for (vname, vexpr) in &el.variants {
                let vn = &vname.value;
                let mut expr: syn::Expr =
                    syn::parse_str(&vexpr.value).expect("checked variant expr");
                let mut rw = ReactiveRewriter::new(
                    ctx.states.clone(),
                    ctx.deriveds.clone(),
                    ctx.props.clone(),
                );
                rw.shadowed.push(loop_vars.clone());
                rw.visit_expr_mut(&mut expr);
                if rw.saw_reactive {
                    let clone_props = if !ctx.props.is_empty() {
                        quote!(let props = props.clone();)
                    } else {
                        quote!()
                    };
                    let loop_clones: Vec<TokenStream> = loop_vars
                        .iter()
                        .map(|lv| {
                            let li = format_ident!("{}", lv);
                            quote!(let #li = #li.clone();)
                        })
                        .collect();
                    out.push(quote!({
                        #clone_props
                        #(#loop_clones)*
                        forma_core::create_effect(move || {
                            let __active: bool = #expr;
                            forma_core::with_ui(|ui| ui.set_variant(#id, #vn, __active));
                        });
                    }));
                } else {
                    out.push(quote!(
                        forma_core::with_ui(|ui| ui.set_variant(#id, #vn, #expr));
                    ));
                }
            }

            // Apply built-in named args
            for arg in &el.named_args {
                match arg.name.value.as_str() {
                    "on_press" => {
                        emit_callback_arg(&id, &arg.value.value, "set_on_press", ctx, loop_vars, out);
                    }
                    "on_context_menu" => {
                        emit_callback_arg(&id, &arg.value.value, "set_on_context_menu", ctx, loop_vars, out);
                    }
                    "on_pointer" => {
                        emit_callback_arg(&id, &arg.value.value, "set_on_pointer", ctx, loop_vars, out);
                    }
                    "on_submit" => {
                        emit_callback_arg(&id, &arg.value.value, "set_on_submit", ctx, loop_vars, out);
                    }
                    "on_dismiss" => {
                        emit_callback_arg(&id, &arg.value.value, "set_on_dismiss", ctx, loop_vars, out);
                    }
                    "auto_focus" => {
                        let expr: syn::Expr =
                            syn::parse_str(&arg.value.value).expect("checked auto_focus");
                        out.push(quote!(
                            if #expr {
                                forma_core::with_ui(|ui| ui.set_focus(Some(#id)));
                            }
                        ));
                    }
                    "pin_bottom" => {
                        let expr: syn::Expr =
                            syn::parse_str(&arg.value.value).expect("checked pin_bottom");
                        out.push(quote!(forma_core::with_ui(|ui| ui.set_pin_bottom(#id, #expr));));
                    }
                    "side" => {
                        let expr: syn::Expr =
                            syn::parse_str(&arg.value.value).expect("checked side");
                        out.push(quote!(forma_core::with_ui(|ui| ui.set_popover_side(#id, #expr));));
                    }
                    "w_pct" | "h_pct" => {
                        let setter = if arg.name.value == "w_pct" {
                            format_ident!("set_w_pct")
                        } else {
                            format_ident!("set_h_pct")
                        };
                        let mut expr: syn::Expr =
                            syn::parse_str(&arg.value.value).expect("checked pct arg");
                        let mut rw = ReactiveRewriter::new(
                            ctx.states.clone(),
                            ctx.deriveds.clone(),
                            ctx.props.clone(),
                        );
                        rw.shadowed.push(loop_vars.clone());
                        rw.visit_expr_mut(&mut expr);
                        if rw.saw_reactive {
                            let clone_props = if !ctx.props.is_empty() {
                                quote!(let props = props.clone();)
                            } else {
                                quote!()
                            };
                            let loop_clones: Vec<TokenStream> = loop_vars
                                .iter()
                                .map(|lv| {
                                    let li = format_ident!("{}", lv);
                                    quote!(let #li = #li.clone();)
                                })
                                .collect();
                            out.push(quote!({
                                #clone_props
                                #(#loop_clones)*
                                forma_core::create_effect(move || {
                                    let __pct: f32 = (#expr) as f32;
                                    forma_core::with_ui(|ui| ui.#setter(#id, __pct));
                                });
                            }));
                        } else {
                            out.push(quote!(
                                forma_core::with_ui(|ui| ui.#setter(#id, (#expr) as f32));
                            ));
                        }
                    }
                    "placeholder" => {
                        if arg.value.value.starts_with('"') && arg.value.value.ends_with('"') {
                            let s: syn::LitStr =
                                syn::parse_str(&arg.value.value).expect("checked placeholder");
                            let raw = s.value();
                            emit_placeholder_binding(&id, &raw, ctx, loop_vars, out);
                        } else {
                            let mut expr: syn::Expr =
                                syn::parse_str(&arg.value.value).expect("checked placeholder");
                            let mut rw = ReactiveRewriter::new(
                                ctx.states.clone(),
                                ctx.deriveds.clone(),
                                ctx.props.clone(),
                            );
                            rw.shadowed.push(loop_vars.clone());
                            rw.visit_expr_mut(&mut expr);
                            if rw.saw_reactive {
                                out.push(quote!(
                                    forma_core::create_effect(move || {
                                        let __ph = format!("{}", #expr);
                                        forma_core::with_ui(|ui| ui.set_placeholder(#id, __ph));
                                    });
                                ));
                            } else {
                                out.push(quote!(
                                    forma_core::with_ui(|ui| ui.set_placeholder(#id, format!("{}", #expr)));
                                ));
                            }
                        }
                    }
                    "value" if arg.is_bind => {
                        let sig: syn::Expr =
                            syn::parse_str(&arg.value.value).expect("checked bind value");
                        out.push(quote!(
                            forma_core::with_ui(|ui| ui.bind_input(#id, #sig));
                            forma_core::create_effect(move || {
                                let __val = #sig.get();
                                forma_core::with_ui(|ui| ui.set_text(#id, __val));
                            });
                        ));
                    }
                    _ => {}
                }
            }

            if let Some(p) = parent {
                out.push(quote!(
                    if let Some(__p) = #p {
                        forma_core::with_ui(|ui| ui.append_child(__p, #id));
                    }
                ));
            }

            let child_parent = format_ident!("__p_{}", *counter);
            if !el.children.is_empty() {
                out.push(quote!(let #child_parent = Some(#id);));
                for child in &el.children {
                    gen_view_node(child, Some(child_parent.clone()), ctx, loop_vars, counter, out);
                }
            }
        }
        ViewNode::If {
            cond,
            then_body,
            else_body,
            ..
        } => {
            let p = parent.expect("`if` must be inside a parent element");
            let mut cond_expr: syn::Expr = syn::parse_str(&cond.value).expect("checked if cond");
            let mut rw = ReactiveRewriter::new(
                ctx.states.clone(),
                ctx.deriveds.clone(),
                ctx.props.clone(),
            );
            rw.shadowed.push(loop_vars.clone());
            rw.visit_expr_mut(&mut cond_expr);

            let anchor_opt = format_ident!("__anchor_opt");
            let mut then_stmts = Vec::new();
            for child in then_body {
                gen_view_node(child, Some(anchor_opt.clone()), ctx, loop_vars, counter, &mut then_stmts);
            }

            let clone_props = if !ctx.props.is_empty() {
                quote!(let props = props.clone();)
            } else {
                quote!()
            };
            let clone_slot = if view_uses_slot(then_body) || view_uses_slot(else_body) {
                quote!(let __slot_children = __slot_children.clone();)
            } else {
                quote!()
            };
            let fn_clones: Vec<TokenStream> = ctx
                .fns
                .iter()
                .map(|fn_name| {
                    let fi = format_ident!("{}", fn_name);
                    quote!(#[allow(unused_variables)] let #fi = #fi.clone();)
                })
                .collect();
            let mut sorted_loop_vars: Vec<&String> = loop_vars.iter().collect();
            sorted_loop_vars.sort();
            let loop_clones: Vec<TokenStream> = sorted_loop_vars
                .iter()
                .map(|lv| {
                    let li = format_ident!("{}", lv);
                    quote!(#[allow(unused_variables)] let #li = #li.clone();)
                })
                .collect();

            let else_ts = if else_body.is_empty() {
                quote!(None)
            } else {
                let mut else_stmts = Vec::new();
                for child in else_body {
                    gen_view_node(
                        child,
                        Some(anchor_opt.clone()),
                        ctx,
                        loop_vars,
                        counter,
                        &mut else_stmts,
                    );
                }
                quote!(Some({
                    #clone_props
                    #clone_slot
                    #(#fn_clones)*
                    #(#loop_clones)*
                    Box::new(move |__anchor| {
                        let #anchor_opt = Some(__anchor);
                        #(#else_stmts)*
                    })
                }))
            };

            out.push(quote!(
                let #id = {
                    let __parent_id = #p.expect("`if` requires parent");
                    let __cond = {
                        #clone_props
                        #(#fn_clones)*
                        #(#loop_clones)*
                        move || -> bool { #cond_expr }
                    };
                    let __then = {
                        #clone_props
                        #clone_slot
                        #(#fn_clones)*
                        #(#loop_clones)*
                        move |__anchor: forma_core::NodeId| {
                            let #anchor_opt = Some(__anchor);
                            #(#then_stmts)*
                        }
                    };
                    forma_core::mount_if(__parent_id, __cond, __then, #else_ts)
                };
            ));
        }
        ViewNode::For {
            binding,
            iter,
            body,
            ..
        } => {
            let p = parent.expect("`for` must be inside a parent element");
            let bind_ident = format_ident!("{}", binding.value);
            let mut iter_expr: syn::Expr = syn::parse_str(&iter.value).expect("checked for iter");
            let mut rw = ReactiveRewriter::new(
                ctx.states.clone(),
                ctx.deriveds.clone(),
                ctx.props.clone(),
            );
            rw.shadowed.push(loop_vars.clone());
            rw.visit_expr_mut(&mut iter_expr);

            let mut inner_loop_vars = loop_vars.clone();
            inner_loop_vars.insert(binding.value.clone());

            let anchor_opt = format_ident!("__anchor_opt");
            let mut body_stmts = Vec::new();
            for child in body {
                gen_view_node(
                    child,
                    Some(anchor_opt.clone()),
                    ctx,
                    &inner_loop_vars,
                    counter,
                    &mut body_stmts,
                );
            }

            let clone_props = if !ctx.props.is_empty() {
                quote!(let props = props.clone();)
            } else {
                quote!()
            };
            let fn_clones: Vec<TokenStream> = ctx
                .fns
                .iter()
                .map(|fn_name| {
                    let fi = format_ident!("{}", fn_name);
                    quote!(#[allow(unused_variables)] let #fi = #fi.clone();)
                })
                .collect();
            let mut sorted_loop_vars: Vec<&String> = loop_vars.iter().collect();
            sorted_loop_vars.sort();
            let loop_clones: Vec<TokenStream> = sorted_loop_vars
                .iter()
                .map(|lv| {
                    let li = format_ident!("{}", lv);
                    quote!(#[allow(unused_variables)] let #li = #li.clone();)
                })
                .collect();

            out.push(quote!(
                let #id = {
                    let __parent_id = #p.expect("`for` requires parent");
                    let __items_props = {
                        #clone_props
                        #(#fn_clones)*
                        #(#loop_clones)*
                        move || (#iter_expr).into_iter().collect::<Vec<_>>()
                    };
                    #clone_props
                    #(#fn_clones)*
                    #(#loop_clones)*
                    forma_core::mount_for(
                        __parent_id,
                        __items_props,
                        move |__anchor: forma_core::NodeId, #bind_ident| {
                            let #anchor_opt = Some(__anchor);
                            #(#body_stmts)*
                        },
                    )
                };
            ));
        }
    }

    id
}

fn emit_callback_arg(
    id: &syn::Ident,
    raw: &str,
    method: &str,
    ctx: &ViewGenCtx<'_>,
    loop_vars: &HashSet<String>,
    out: &mut Vec<TokenStream>,
) {
    let method_ident = format_ident!("{}", method);
    let mut expr: syn::Expr = syn::parse_str(raw).expect("checked callback expr");
    let is_local_fn = matches!(
        &expr,
        syn::Expr::Path(p)
            if p.path
                .get_ident()
                .map(|i| ctx.fns.contains(&i.to_string()))
                .unwrap_or(false)
    );
    if is_local_fn {
        out.push(quote!({
            let __cb = #expr.clone();
            forma_core::with_ui(|ui| ui.#method_ident(#id, __cb));
        }));
    } else {
        let mut rw = ReactiveRewriter::new(
            ctx.states.clone(),
            ctx.deriveds.clone(),
            ctx.props.clone(),
        );
        rw.shadowed.push(loop_vars.clone());
        rw.visit_expr_mut(&mut expr);
        if let syn::Expr::Closure(cl) = &mut expr {
            cl.capture = Some(Default::default());
        }
        let loop_clones: Vec<TokenStream> = loop_vars
            .iter()
            .map(|lv| {
                let li = format_ident!("{}", lv);
                quote!(let #li = #li.clone();)
            })
            .collect();
        let clone_props = if !ctx.props.is_empty() {
            quote!(let props = props.clone();)
        } else {
            quote!()
        };
        out.push(quote!({
            #clone_props
            #(#loop_clones)*
            forma_core::with_ui(|ui| ui.#method_ident(#id, #expr));
        }));
    }
}

fn emit_placeholder_binding(
    node_id: &syn::Ident,
    template: &str,
    ctx: &ViewGenCtx<'_>,
    loop_vars: &HashSet<String>,
    out: &mut Vec<TokenStream>,
) {
    let parts = parse_interpolation(template);
    if parts.iter().all(|p| matches!(p, InterpPart::Literal(_))) {
        out.push(quote!(forma_core::with_ui(|ui| ui.set_placeholder(#node_id, #template.to_string()));));
        return;
    }
    let (fmt_str, fmt_args, any_reactive) = lower_interp(parts, ctx, loop_vars);
    if any_reactive {
        let clone_props = if !ctx.props.is_empty() {
            quote!(let props = props.clone();)
        } else {
            quote!()
        };
        out.push(quote!({
            #clone_props
            forma_core::create_effect(move || {
                let __ph = format!(#fmt_str, #(#fmt_args),*);
                forma_core::with_ui(|ui| ui.set_placeholder(#node_id, __ph));
            });
        }));
    } else {
        out.push(quote!(
            forma_core::with_ui(|ui| ui.set_placeholder(#node_id, format!(#fmt_str, #(#fmt_args),*)));
        ));
    }
}

fn emit_text_binding(
    node_id: &syn::Ident,
    arg: &ArgValue,
    ctx: &ViewGenCtx<'_>,
    loop_vars: &HashSet<String>,
    out: &mut Vec<TokenStream>,
) {
    match arg {
        ArgValue::StringLit(template) => {
            let parts = parse_interpolation(template);
            if parts.iter().all(|p| matches!(p, InterpPart::Literal(_))) {
                out.push(quote!(forma_core::with_ui(|ui| ui.set_text(#node_id, #template.to_string()));));
                return;
            }
            let (fmt_str, fmt_args, any_reactive) = lower_interp(parts, ctx, loop_vars);

            if any_reactive {
                let clone_props = if !ctx.props.is_empty() {
                    quote!(let props = props.clone();)
                } else {
                    quote!()
                };
                let loop_clones: Vec<TokenStream> = loop_vars
                    .iter()
                    .map(|lv| {
                        let li = format_ident!("{}", lv);
                        quote!(let #li = #li.clone();)
                    })
                    .collect();
                out.push(quote!({
                    #clone_props
                    #(#loop_clones)*
                    forma_core::create_effect(move || {
                        let __txt = format!(#fmt_str, #(#fmt_args),*);
                        forma_core::with_ui(|ui| ui.set_text(#node_id, __txt));
                    });
                }));
            } else {
                out.push(quote!(
                    forma_core::with_ui(|ui| ui.set_text(#node_id, format!(#fmt_str, #(#fmt_args),*)));
                ));
            }
        }
        ArgValue::Expr(raw) => {
            let mut expr: syn::Expr = syn::parse_str(raw).expect("checked text expr");
            let mut rw = ReactiveRewriter::new(
                ctx.states.clone(),
                ctx.deriveds.clone(),
                ctx.props.clone(),
            );
            rw.shadowed.push(loop_vars.clone());
            rw.visit_expr_mut(&mut expr);
            if rw.saw_reactive {
                let clone_props = if !ctx.props.is_empty() {
                    quote!(let props = props.clone();)
                } else {
                    quote!()
                };
                let loop_clones: Vec<TokenStream> = loop_vars
                    .iter()
                    .map(|lv| {
                        let li = format_ident!("{}", lv);
                        quote!(let #li = #li.clone();)
                    })
                    .collect();
                out.push(quote!({
                    #clone_props
                    #(#loop_clones)*
                    forma_core::create_effect(move || {
                        let __txt = format!("{}", #expr);
                        forma_core::with_ui(|ui| ui.set_text(#node_id, __txt));
                    });
                }));
            } else {
                out.push(quote!(
                    forma_core::with_ui(|ui| ui.set_text(#node_id, format!("{}", #expr)));
                ));
            }
        }
    }
}

fn lower_interp(
    parts: Vec<InterpPart>,
    ctx: &ViewGenCtx<'_>,
    loop_vars: &HashSet<String>,
) -> (String, Vec<TokenStream>, bool) {
    let mut fmt_str = String::new();
    let mut fmt_args: Vec<TokenStream> = Vec::new();
    let mut any_reactive = false;

    for part in parts {
        match part {
            InterpPart::Literal(s) => {
                fmt_str.push_str(&s.replace('{', "{{").replace('}', "}}"));
            }
            InterpPart::Expr(raw) => {
                fmt_str.push_str("{}");
                let mut expr: syn::Expr = syn::parse_str(&raw).expect("checked interp expr");
                let mut rw = ReactiveRewriter::new(
                    ctx.states.clone(),
                    ctx.deriveds.clone(),
                    ctx.props.clone(),
                );
                rw.shadowed.push(loop_vars.clone());
                if let syn::Expr::Path(p) = &expr {
                    if let Some(ident) = p.path.get_ident() {
                        let name = ident.to_string();
                        if rw.is_reactive(&name) {
                            any_reactive = true;
                            fmt_args.push(quote!(#ident.with(|__v| format!("{}", __v))));
                            continue;
                        }
                    }
                }
                rw.visit_expr_mut(&mut expr);
                if rw.saw_reactive {
                    any_reactive = true;
                }
                fmt_args.push(quote!(#expr));
            }
        }
    }
    (fmt_str, fmt_args, any_reactive)
}

enum InterpPart {
    Literal(String),
    Expr(String),
}

fn parse_interpolation(s: &str) -> Vec<InterpPart> {
    let mut parts = Vec::new();
    let mut lit = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            if !lit.is_empty() {
                parts.push(InterpPart::Literal(std::mem::take(&mut lit)));
            }
            let mut expr = String::new();
            let mut depth = 1usize;
            for ec in chars.by_ref() {
                if ec == '{' {
                    depth += 1;
                    expr.push(ec);
                } else if ec == '}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    expr.push(ec);
                } else {
                    expr.push(ec);
                }
            }
            parts.push(InterpPart::Expr(expr.trim().to_string()));
        } else {
            lit.push(c);
        }
    }
    if !lit.is_empty() {
        parts.push(InterpPart::Literal(lit));
    }
    parts
}

fn gen_style_patch(props: &[StylePropAst]) -> TokenStream {
    let mut fields: Vec<TokenStream> = Vec::new();
    for p in props {
        let v = p.value.value.trim();
        match p.name.value.as_str() {
            "w" => {
                let sz = gen_size(v);
                fields.push(quote!(w: Some(#sz)));
            }
            "h" => {
                let sz = gen_size(v);
                fields.push(quote!(h: Some(#sz)));
            }
            "min_w" => {
                if let Ok(n) = v.parse::<f32>() {
                    fields.push(quote!(min_w: Some(#n)));
                }
            }
            "max_w" => {
                if let Ok(n) = v.parse::<f32>() {
                    fields.push(quote!(max_w: Some(#n)));
                }
            }
            "min_h" => {
                if let Ok(n) = v.parse::<f32>() {
                    fields.push(quote!(min_h: Some(#n)));
                }
            }
            "max_h" => {
                if let Ok(n) = v.parse::<f32>() {
                    fields.push(quote!(max_h: Some(#n)));
                }
            }
            "pad" => {
                if let Some((t, r, b, l)) = parse_edges_value(v) {
                    fields.push(quote!(pad: Some(forma_core::Edges::trbl(#t, #r, #b, #l))));
                }
            }
            "gap" => {
                if let Ok(n) = v.parse::<f32>() {
                    fields.push(quote!(gap: Some(#n)));
                }
            }
            "radius" => {
                if let Some((tl, tr, br, bl)) = parse_edges_value(v) {
                    fields.push(quote!(radius: Some(forma_core::Corners::new(#tl, #tr, #br, #bl))));
                }
            }
            "size" => {
                if let Ok(n) = v.parse::<f32>() {
                    fields.push(quote!(font_size: Some(#n)));
                }
            }
            "weight" => {
                if let Ok(n) = v.parse::<u16>() {
                    fields.push(quote!(font_weight: Some(#n)));
                }
            }
            "font" => {
                let fam = match v {
                    "mono" => quote!(forma_core::FontFamily::Mono),
                    "brand" => quote!(forma_core::FontFamily::Brand),
                    _ => quote!(forma_core::FontFamily::Sans),
                };
                fields.push(quote!(font_family: Some(#fam)));
            }
            "line_height" => {
                if let Ok(n) = v.parse::<f32>() {
                    fields.push(quote!(line_height: Some(#n)));
                }
            }
            "tracking" => {
                if let Ok(n) = v.parse::<f32>() {
                    fields.push(quote!(tracking: Some(#n)));
                }
            }
            "underline" => {
                let b = v == "true";
                fields.push(quote!(underline: Some(#b)));
            }
            "strikethrough" => {
                let b = v == "true";
                fields.push(quote!(strikethrough: Some(#b)));
            }
            "italic" => {
                let b = v == "true";
                fields.push(quote!(italic: Some(#b)));
            }
            "max_lines" => {
                if let Ok(n) = v.parse::<u8>() {
                    fields.push(quote!(max_lines: Some(#n)));
                }
            }
            "bg" => {
                let c = gen_color(v);
                fields.push(quote!(bg: Some(#c)));
            }
            "color" => {
                let c = gen_color(v);
                fields.push(quote!(color: Some(#c)));
            }
            side @ ("border_t" | "border_r" | "border_b" | "border_l") => {
                let parts: Vec<&str> = v.split_whitespace().collect();
                let (w_s, c_s, dashed) = match parts.as_slice() {
                    [w, c] => (*w, *c, false),
                    [w, s, c] => (*w, *c, *s == "dashed"),
                    _ => continue,
                };
                if let Ok(w) = w_s.parse::<f32>() {
                    let c = gen_color(c_s);
                    let edges = match side {
                        "border_t" => quote!(forma_core::Edges::trbl(#w, 0.0, 0.0, 0.0)),
                        "border_r" => quote!(forma_core::Edges::trbl(0.0, #w, 0.0, 0.0)),
                        "border_b" => quote!(forma_core::Edges::trbl(0.0, 0.0, #w, 0.0)),
                        _ => quote!(forma_core::Edges::trbl(0.0, 0.0, 0.0, #w)),
                    };
                    fields.push(quote!(border_widths: Some(#edges)));
                    fields.push(quote!(border_color: Some(#c)));
                    fields.push(quote!(border_dashed: Some(#dashed)));
                }
            }
            "border" => {
                let parts: Vec<&str> = v.split_whitespace().collect();
                match parts.as_slice() {
                    [w_s, c_s] => {
                        if let Ok(w) = w_s.parse::<f32>() {
                            let c = gen_color(c_s);
                            fields.push(quote!(border_width: Some(#w)));
                            fields.push(quote!(border_color: Some(#c)));
                            fields.push(quote!(border_dashed: Some(false)));
                        }
                    }
                    [w_s, style_s, c_s] => {
                        if let Ok(w) = w_s.parse::<f32>() {
                            let c = gen_color(c_s);
                            let dashed = *style_s == "dashed";
                            fields.push(quote!(border_width: Some(#w)));
                            fields.push(quote!(border_color: Some(#c)));
                            fields.push(quote!(border_dashed: Some(#dashed)));
                        }
                    }
                    _ => {}
                }
            }
            "align" => {
                let a = match v {
                    "center" => quote!(forma_core::Align::Center),
                    "end" => quote!(forma_core::Align::End),
                    "stretch" => quote!(forma_core::Align::Stretch),
                    _ => quote!(forma_core::Align::Start),
                };
                fields.push(quote!(align: Some(#a)));
            }
            "justify" => {
                let j = match v {
                    "center" => quote!(forma_core::Justify::Center),
                    "end" => quote!(forma_core::Justify::End),
                    "between" => quote!(forma_core::Justify::Between),
                    _ => quote!(forma_core::Justify::Start),
                };
                fields.push(quote!(justify: Some(#j)));
            }
            "wrap" => {
                let b = v == "true";
                fields.push(quote!(wrap: Some(#b)));
            }
            "overflow" => {
                let o = match v {
                    "clip" => quote!(forma_core::Overflow::Clip),
                    _ => quote!(forma_core::Overflow::Visible),
                };
                fields.push(quote!(overflow: Some(#o)));
            }
            "opacity" => {
                if let Ok(n) = v.parse::<f32>() {
                    fields.push(quote!(opacity: Some(#n)));
                }
            }
            "scale" => {
                if let Ok(n) = v.parse::<f32>() {
                    fields.push(quote!(scale: Some(#n)));
                }
            }
            "animate" => {
                let num = v.strip_suffix("ms").unwrap_or(v);
                if let Ok(ms) = num.parse::<f32>() {
                    fields.push(quote!(animate_ms: Some(#ms)));
                }
            }
            "rotate" => {
                if let Some(deg_s) = v.strip_suffix("deg") {
                    if let Ok(deg) = deg_s.parse::<f32>() {
                        let rad = deg.to_radians();
                        fields.push(quote!(rotation: Some(#rad)));
                    }
                } else {
                    let rad_s = v.strip_suffix("rad").unwrap_or(v);
                    if let Ok(rad) = rad_s.parse::<f32>() {
                        fields.push(quote!(rotation: Some(#rad)));
                    }
                }
            }
            "loop" => {
                let parts: Vec<&str> = v.split_whitespace().collect();
                let la = match parts.as_slice() {
                    ["pulse"] => quote!(forma_core::LoopAnim::Pulse),
                    ["spin"] => quote!(forma_core::LoopAnim::Spin),
                    ["ping"] => quote!(forma_core::LoopAnim::Ping),
                    ["wiggle"] => quote!(forma_core::LoopAnim::Wiggle),
                    ["bounce"] => quote!(forma_core::LoopAnim::Bounce(0)),
                    ["bounce", d] => {
                        let ms = d.strip_suffix("ms").unwrap_or(d).parse::<u16>().unwrap_or(0);
                        quote!(forma_core::LoopAnim::Bounce(#ms))
                    }
                    _ => quote!(forma_core::LoopAnim::None),
                };
                fields.push(quote!(loop_anim: Some(#la)));
            }
            "enter" => {
                let ea = match v {
                    "pop" => quote!(forma_core::EnterAnim::Pop),
                    "slide_up" => quote!(forma_core::EnterAnim::SlideUp),
                    "slide_down" => quote!(forma_core::EnterAnim::SlideDown),
                    "slide_left" => quote!(forma_core::EnterAnim::SlideLeft),
                    "slide_right" => quote!(forma_core::EnterAnim::SlideRight),
                    _ => quote!(forma_core::EnterAnim::None),
                };
                fields.push(quote!(enter_anim: Some(#ea)));
            }
            "effect" => {
                let fx = match v {
                    "holo" => quote!(forma_core::FxKind::Holo),
                    "flames" => quote!(forma_core::FxKind::Flames),
                    "frost" => quote!(forma_core::FxKind::Frost),
                    "shimmer" => quote!(forma_core::FxKind::Shimmer),
                    "glitch" => quote!(forma_core::FxKind::Glitch),
                    _ => quote!(forma_core::FxKind::None),
                };
                fields.push(quote!(effect: Some(#fx)));
            }
            "glow" => {
                if v == "none" {
                    fields.push(quote!(glow_radius: Some(0.0)));
                    fields.push(quote!(glow_color: Some(forma_core::Color::TRANSPARENT)));
                } else {
                    let parts: Vec<&str> = v.split_whitespace().collect();
                    if parts.len() == 2 {
                        if let Ok(r) = parts[0].parse::<f32>() {
                            let c = gen_color(parts[1]);
                            fields.push(quote!(glow_radius: Some(#r)));
                            fields.push(quote!(glow_color: Some(#c)));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    quote!(forma_core::StylePatch { #(#fields,)* ..Default::default() })
}

fn gen_size(v: &str) -> TokenStream {
    match v {
        "fit" => quote!(forma_core::Size::Fit),
        "fill" => quote!(forma_core::Size::Fill),
        _ => {
            if let Some(pct) = v.strip_suffix('%') {
                let n: f32 = pct.parse().unwrap_or(0.0);
                quote!(forma_core::Size::Pct(#n))
            } else {
                let n: f32 = v.parse().unwrap_or(0.0);
                quote!(forma_core::Size::Px(#n))
            }
        }
    }
}

fn gen_color(v: &str) -> TokenStream {
    if v == "transparent" {
        return quote!(forma_core::Color::TRANSPARENT);
    }
    if let Some(tok) = v.strip_prefix('@') {
        return quote!(forma_core::resolve_token(#tok).expect("checked token"));
    }
    if let Some(hex) = v.strip_prefix('#') {
        let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0);
        let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0);
        let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0);
        let a = if hex.len() == 8 {
            u8::from_str_radix(&hex[6..8], 16).unwrap_or(255)
        } else {
            255
        };
        return quote!(forma_core::Color::rgba(#r, #g, #b, #a));
    }
    quote!(forma_core::Color::WHITE)
}
