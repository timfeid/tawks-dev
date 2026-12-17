# The `.forma` language

A `.forma` file describes one strongly typed Rust UI component. The compiler parses the file, runs static checks (`F000`–`F008`), and emits a Rust struct (`MyComponent` and `MyComponentProps`) with `mount(props)` and `mount_into(parent, props)` methods.

## Top-level blocks

Every block except `view` is optional, and blocks can appear in the standard top-to-bottom order:

| Block | Purpose |
| --- | --- |
| `props { ... }` | Typed inputs accepted by the component (`Prop<T>` for read-only, `bind` for mutable `Signal<T>`) |
| `state { ... }` | Component-local reactive state (`Signal<T>`) initialized on mount |
| `derived { ... }` | Read-only computed values backed by reactive memos (`Memo<T>`) |
| `effect { ... }` | Reactive side-effect blocks that re-run when tracked signals change |
| `fn name(...) { ... }` | Component methods with direct read/write access to state, props and derived values |
| `view { ... }` | Declarative element tree with control flow, interpolation, classes, variants and event handlers |
| `style { ... }` | Component-scoped typed stylesheet with pseudo-states and variants |

### `props` and two-way `bind`

Plain props are read-only and compile to `forma_core::Prop<T>`, accepting either a static value (`Prop::from(...)`) or a reactive signal (`Prop::signal(...)`).

Prefixing a prop with `bind` compiles it to a mutable `forma_core::Signal<T>`, letting the child update state owned by its parent:

```rust
props {
    label: String,
    bind open: bool,
    bind query: String,
}
```

When mounting that component from a parent `.forma` file, pass `bind` props with `bind name: my_state`:

```rust
SearchDialog(
    label: "Find a channel".into(),
    bind open: dialog_open,
    bind query: search_text,
)
```

Attempting to mutate a non-`bind` prop inside `fn`, `effect` or an event handler is rejected at compile time with diagnostic **`F006`**.

### `state`, `derived` and `effect`

Inside `state`, every declaration becomes a `Signal<T>`. The compiler automatically rewrites reads to `.get()` and writes (`count = 0`, `count += 1`, `items.push(x)`) to signal updates:

```rust
state {
    count: i32 = 0,
    filter: String = String::new(),
    items: Vec<String> = Vec::new(),
}

derived {
    total: usize = items.len(),
    has_items: bool = total > 0,
}

effect {
    if count > 100 {
        count = 100;
    }
}
```

Derived values are read-only—assigning to one triggers **`F006`**.

### `fn` helpers

Functions declared in a `.forma` file can read props/derived values, mutate `state` and `bind` props, and call any Rust crate in your binary:

```rust
fn submit_search() {
    let q = filter.trim().to_string();
    if !q.is_empty() {
        crate::search::run(q);
    }
}
```

## Built-in view elements

Forma has **no HTML tags**. Writing `div`, `span`, `p`, `ul` or `li` produces a compile error (`F007`) pointing you to the native layout primitives.

| Element | Description |
| --- | --- |
| `Col` | Vertical flex container |
| `Row` | Horizontal flex container (supports wrapping via `wrap: true` in `style`) |
| `Stack` | Layered container where children overlap inside the same bounds |
| `Scroll` | Scrollable container with smooth mouse wheel / trackpad inertia and scroll clipping |
| `Overlay` | Full-viewport modal / dialog backdrop layer painted above the main scene |
| `Popover` | Floating panel anchored to its parent (`side: "top" \| "bottom" \| "left" \| "right"`, `on_dismiss`) |
| `Text` | Styled text leaf with `{expr}` interpolation |
| `Icon` | Vector Lucide icon rendered crisply at any scale (`Icon("settings")`) |
| `Image` | Async-decoded GPU image (`http://`, `https://`, `data:`, or local asset URI) |
| `Button` | Interactive pressable button (`Button("Save", on_press: ...)`) |
| `Input` | Single- or multi-line text input with native clipboard, drag/double-click/triple-click selection and `on_submit` |
| `Slot` | Placeholder where child nodes passed by a parent component are mounted |

Any **PascalCase** tag not in the table above is compiled as a child component invocation (`MyWidget(prop: expr, bind sig: state_var)`), which works seamlessly for both other `.forma` components and hand-written Rust structs implementing `mount` / `mount_into`.

## Control flow & interpolation

### String interpolation

Inside `Text(...)` and `Button(...)`, string literals support inline `{expr}` interpolation that automatically tracks any signals read inside:

```rust
Text("Online — {count} members ({doubled} slots)") .caption
```

You can also pass any Rust `String` expression directly:

```rust
Text(if is_live { "Live now".into() } else { "Offline".into() }) .badge
```

### Conditionals (`if` / `else`)

```rust
if is_loading {
    Text("Loading...") .muted
} else if items.is_empty() {
    Text("Nothing here yet.") .muted
} else {
    Col .list {
        for item in items.clone() {
            Text(item) .row
        }
    }
}
```

Each branch runs inside its own reactive scope (`mount_if` / `mount_for`), so unmounting a branch automatically disposes its nested effects and `on_cleanup` hooks.

### Lists (`for`)

```rust
for user in members.clone() {
    Row(on_press: || select_user(&user.id)) .member_row [selected: active_id == user.id] {
        Image(user.avatar_url.clone()) .avatar
        Text(user.display_name.clone()) .name
    }
}
```

## Classes, variants & event attributes

Elements accept one or more `.class` names followed by optional `[variant: bool_expr]` bindings:

```rust
Row(on_press: toggle, on_context_menu: open_menu) .tab .compact [active: is_selected, muted: is_dim] {
    Icon("hash") .tab_ico
    Text(channel_name) .tab_lbl
}
```

### Supported view attributes & events

| Attribute | Elements | Signature / Value |
| --- | --- | --- |
| `on_press` | `Button`, `Row`, `Col`, `Stack`, `Icon`, `Text`, `Image` | `fn_name` or `\|\| { ... }` |
| `on_context_menu` | Any container/element | `\|\| { ... }` (right-click handler) |
| `on_pointer` | Any container/element | `\|kind, x, y\| { ... }` (`PointerEventKind`: Down, Move, Up, Enter, Leave) |
| `on_submit` | `Input` | `fn_name` or `\|\| { ... }` (Enter key submit) |
| `on_dismiss` | `Overlay`, `Popover` | `\|\| { ... }` (Escape or outside click) |
| `bind value` | `Input` | Two-way binding to a `String` signal |
| `placeholder` | `Input` | Placeholder string expression |
| `side` | `Popover` | `"top"`, `"bottom"`, `"left"`, or `"right"` |

## Compiler diagnostics reference (`F000`–`F008`)

`forma-compiler` and `forma-check` report precise source-span diagnostics before `rustc` ever runs:

| Code | Severity | Meaning |
| --- | --- | --- |
| `F000` | Error | Lex or syntax parse error in a `.forma` file |
| `F001` | Error | Unknown `.class` referenced in `view` (suggests closest declared class) |
| `F002` | Warning | Style class declared in `style` is never referenced in `view` |
| `F003` | Error | Variant `[name]` used in `view` is not declared on any of that element's classes |
| `F004` | Error | Unknown style property name or invalid value format (with closest-match hint) |
| `F005` | Error | Unknown `@token` name (suggests closest known design token) |
| `F006` | Error | Attempt to assign or mutate a read-only `derived` value or non-`bind` prop |
| `F007` | Error | Unknown view element (catches HTML tags like `div`, `span`, `p`, `ul`, `li`) |
| `F008` | Error | Invalid Rust expression or block in `state`, `derived`, `effect`, `fn`, or `view` |
