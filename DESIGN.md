---
name: Warm Graphite
colors:
  ground: "#0C0C0B"
  surface: "#141311"
  well: "#090908"
  primary: "#F5F2EC"
  secondary: "#A69F95"
  muted: "#706A61"
  accent: "#E87B35"
  accent-hover: "#F28D4B"
  signal: "#52B788"
  border-hairline: "rgba(245, 242, 236, 0.09)"
  border-strong: "rgba(245, 242, 236, 0.18)"
typography:
  h1:
    fontFamily: Space Grotesk
    fontSize: 3rem
    letterSpacing: "-0.03em"
  h2:
    fontFamily: Space Grotesk
    fontSize: 1.5rem
    letterSpacing: "-0.02em"
  body-md:
    fontFamily: Inter
    fontSize: 0.9375rem
  code-mono:
    fontFamily: JetBrains Mono
    fontSize: 0.8125rem
rounded:
  sm: 8px
  md: 12px
  lg: 16px
  pill: 999px
spacing:
  sm: 8px
  md: 16px
  lg: 24px
  xl: 48px
---

## Overview

Dark-only Precision Instrument meets Rust Metallurgy. Warm graphite surfaces paired with tinted cream typography and a single copper-amber signal accent — tactile, quiet, and built for high-frequency desktop UI without cold pure-black glare or generic indigo/violet accents.

## Colors

Rooted in warm charcoal surfaces, alabaster ink, and a single interactive signal color.

- **Ground (#0C0C0B):** Warm deep obsidian canvas, softer and richer than pure `#000000`.
- **Surface (#141311):** Elevated instrument housing for panels, bezels, and controls.
- **Well (#090908):** Recessed dark well for scrollable viewports, code blocks, and data tracks.
- **Primary (#F5F2EC):** Warm alabaster ink for headlines, active labels, and high-contrast text.
- **Secondary (#A69F95):** Warm taupe-stone tinted from the foreground for body copy and inactive controls.
- **Muted (#706A61):** Low-emphasis metadata, pixel units, and subtle dividers.
- **Accent (#E87B35):** "Signal Amber" — primary CTA, active scrollbar thumb drag, sticky headers, and progress indicators.
- **Accent Hover (#F28D4B):** Brightened amber state for interactive hover feedback.
- **Signal (#52B788):** Muted instrument sage-emerald reserved strictly for live/idle telemetry status.
- **Borders:** `rgba(245, 242, 236, 0.09)` for structural hairlines; `rgba(245, 242, 236, 0.18)` for active control rings.

## Typography

Clear role separation — never use monospace as a blanket costume.

- **Display (`Space Grotesk`):** Headlines (`h1`, `h2`), panel titles, and brand wordmark with tight negative tracking (`-0.02em` to `-0.03em`).
- **Body (`Inter`):** Prose, descriptions, and UI controls capped around `54–65ch` measure.
- **Code & Telemetry (`JetBrains Mono`):** Exclusively for Rust code (`vesper` theme), CLI commands, and `tabular-nums` offsets/timings.

## Surfaces & Motion

- **Single elevation cue:** Use crisp `1px` warm hairlines instead of heavy drop shadows; avoid nested cards.
- **Radii:** `12px–16px` for outer housings and viewports; `999px` pills for tabs, presets, and action buttons.
- **Scrollbars:** Rest at `rgba(245, 242, 236, 0.30)`, brighten on hover (`0.58`), and lock to Signal Amber (`#E87B35`) while dragging.
- **Motion:** Exponential ease-out (`cubic-bezier(0.16, 1, 0.3, 1)`), respecting `prefers-reduced-motion`.

## GPUI Hex Palette (for `examples/*.rs`)

```rust
const BG_GROUND: u32   = 0x0c0c0b;
const BG_SURFACE: u32  = 0x141311;
const BG_WELL: u32     = 0x090908;
const INK_PRIMARY: u32 = 0xf5f2ec;
const INK_SECOND: u32  = 0xa69f95;
const INK_MUTED: u32   = 0x706a61;
const ACCENT: u32      = 0xe87b35;
const SIGNAL: u32      = 0x52b788;
```
