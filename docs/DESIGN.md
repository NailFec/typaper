# typaper GUI Design Guidelines

`typaper` follows the same calm desktop design system as nwriter: writing stays the hero, and chrome recedes until invited.

## Layout

- Left: Typst source editor with optional line numbers, monospace type, and syntax highlighting.
- Right: live compiled preview pages, with a draggable split handle.
- Optional outline sidebar and bottom heading breadcrumbs.

## Color Tokens (`theme.rs`)

The same semantic Light/Dark tokens as nwriter: `background`, `surface`, `panel_bg`, `border`, `accent`, `danger`, and search-match colors.

## Typography

- Source: 14 px monospace, 22 px line height by default.
- UI labels: 13 px.
- Preview pages keep Typst's own typesetting.
