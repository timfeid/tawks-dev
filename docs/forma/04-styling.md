# Styling, tokens & GPU effects

Forma replaces CSS with a typed, component-scoped `style { ... }` block. Every property is validated at compile time (`F004` / `F005`) and lowered into static `StyleSheet` structs—zero runtime CSS parsing, zero specificity wars, and zero cascade leaks between components.

## Layout properties

| Property | Values | Example |
| --- | --- | --- |
| `w`, `h` | `fit`, `fill`, `<n>%`, or logical px | `w: fill`, `w: 320`, `w: 50%`, `h: fit` |
| `min_w`, `max_w`, `min_h`, `max_h` | logical px | `min_w: 240`, `max_w: 720` |
| `pad` | `<all>`, `(<y>, <x>)`, or `(<t>, <r>, <b>, <l>)` | `pad: 16`, `pad: (8, 14)` |
| `gap` | logical px between flex children | `gap: 12` |
| `align` | `start`, `center`, `end`, `stretch` | `align: center` |
| `justify` | `start`, `center`, `end`, `between` | `justify: between` |
| `wrap` | `true`, `false` | `wrap: true` |
| `overflow` | `visible`, `clip` | `overflow: clip` |

## Surface & border properties

| Property | Values | Example |
| --- | --- | --- |
| `bg` | `transparent`, `#RRGGBB`, `#RRGGBBAA`, or `@token` | `bg: @tawks.card`, `bg: #18181bcc` |
| `radius` | `<all>` or `(<tl>, <tr >, <br>, <bl>)` | `radius: 12`, `radius: (8, 8, 0, 0)` |
| `border` | `<width> [solid\|dashed] <color>` | `border: 1 @border.subtle`, `border: 1 dashed #ffffff33` |
| `border_t`, `border_r`, `border_b`, `border_l` | Per-side border `<width> [solid\|dashed] <color>` | `border_b: 1 @tawks.border` |
| `opacity` | `0.0`–`1.0` | `opacity: 0.65` |

## Typography properties

| Property | Values | Example |
| --- | --- | --- |
| `color` | `transparent`, `#RRGGBB`, `#RRGGBBAA`, or `@token` | `color: @text.primary` |
| `font` | `sans`, `mono`, `brand` | `font: mono` |
| `size` | logical px | `size: 14` |
| `weight` | numeric weight (`400`, `500`, `600`, `700`, `800`) | `weight: 600` |
| `line_height` | multiplier or px | `line_height: 1.4` |
| `tracking` | letter spacing in px | `tracking: 0.6` |
| `max_lines` | integer line clamp with ellipsis | `max_lines: 2` |
| `underline`, `strikethrough`, `italic` | `true`, `false` | `italic: true` |

## Pseudo-states & named variants

Interactive states (`:hover`, `:pressed`, `:focus`) and named boolean variants (`[active]`, `[danger]`, `[collapsed]`) nest directly inside a class rule:

```rust
style {
    .nav_item {
        w: fill
        pad: (7, 10)
        radius: 8
        bg: transparent
        color: @tawks.muted
        animate: 120ms

        :hover {
            bg: @tawks.hover
            color: @tawks.fg
        }

        :pressed {
            scale: 0.98
        }

        :focus {
            border: 1 @border.focus
        }

        [active] {
            bg: @tawks.active
            color: @tawks.primary
            weight: 600
        }
    }
}
```

In `view`, bind variants with `[active: current_tab == tab.id]`. Because variant toggles only flip a class flag on the existing node, switching active tabs never rebuilds the subtree.

## Design tokens (`@token`)

Tokens resolve at runtime through `forma_core::resolve_token` and are validated at compile time against the token table (`F005`):

### Core surface & accent tokens

| Token | Role |
| --- | --- |
| `@surface.0`, `@surface.1`, `@surface.2`, `@surface.3` | Layered dark background surfaces |
| `@backdrop` | Modal/overlay scrim tint |
| `@border.subtle`, `@border.default`, `@border.focus` | Hairline, default and keyboard focus borders |
| `@text.primary`, `@text.secondary`, `@text.muted` | Text hierarchy |
| `@accent.blue`, `@accent.blue_hover` | Primary blue action & hover |
| `@accent.green`, `@accent.green_hover` | Positive/confirm action & hover |
| `@accent.red`, `@accent.red_hover` | Destructive action & hover |
| `@amber.400` | Highlight / warning amber |

### Tawks theme tokens & dynamic channel accents

| Token | Role |
| --- | --- |
| `@tawks.black`, `@tawks.bg`, `@tawks.sidebar`, `@tawks.card`, `@tawks.tile` | App shell and card surfaces |
| `@tawks.hover`, `@tawks.active` | Interactive row hover & active states |
| `@tawks.border`, `@tawks.border_strong` | Subtle and emphasized dividers |
| `@tawks.primary`, `@tawks.primary_fg` | Brand accent (or active team/channel accent) and contrast-checked foreground |
| `@tawks.fg`, `@tawks.muted`, `@tawks.dim` | Primary, secondary and dim text |

When a user enters a team or themed channel, calling `forma_core::set_active_channel_accent(Some("#CE1126"))` dynamically computes accessible dark-mode accent shades (`accent_tokens_dark` + `wcag_contrast`) so `@tawks.primary` and active highlights adapt cleanly to the team's color.

## GPU transforms, animations & shaders

Forma includes first-class GPU motion and shader effects right inside `style`:

| Property | Values | Purpose |
| --- | --- | --- |
| `animate` | `<ms>` (e.g. `140ms`) | Smoothly interpolates `bg`, `color`, `opacity`, `scale`, `rotate`, and layout/color transitions on the GPU |
| `scale` | float (e.g. `0.96`, `1.04`) | GPU scale transform around node center |
| `rotate` | `<deg>` or `<rad>` (e.g. `90deg`, `-90deg`) | GPU rotation transform |
| `glow` | `none` or `<radius> <color>` (e.g. `14 @tawks.primary`) | Soft outer GPU glow |
| `effect` | `none`, `holo`, `flames`, `frost`, `shimmer`, `glitch` | Built-in WGSL procedural shader effects (used for holographic badges, live banners, skeleton shimmer, frost/flame cosmetics) |
| `loop` | `none`, `pulse`, `spin`, `ping`, `wiggle`, `bounce`, `bounce <ms>` | Continuous GPU keyframe animations (spinners, live indicators, typing dots) |
| `enter` | `none`, `pop`, `slide_up`, `slide_down`, `slide_left`, `slide_right` | One-shot mount transition when a node enters the tree |

```rust
style {
    .live_dot {
        w: 8
        h: 8
        radius: 999
        bg: @tawks.primary
        glow: 10 @tawks.primary
        loop: pulse
    }

    .foil_card {
        pad: 16
        radius: 12
        bg: @tawks.card
        border: 1 @tawks.border_strong
        effect: holo
        enter: pop
    }
}
```

For celebrations, `forma_core::trigger_confetti()` and `forma_core::trigger_fireworks()` spawn GPU particle bursts directly over the viewport, automatically respecting `forma_core::set_reduced_motion(true)`.
