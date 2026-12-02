# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.1] - 2026-12-02

### Added
- Direct `ScrollState::scroll_to`, `ScrollState::jump_to`, `ScrollState::settle_scroll`, `ScrollState::tick_visibility`, and `ScrollState::set_chaining` methods.
- Runnable rustdoc doctest example in `src/lib.rs`.

### Fixed
- Thumb dragging, track click, and `ScrollAreaHandle::scroll_to`/`jump_to` now bypass `pixel_multiplier` and target offsets directly for true 1:1 interruptible manipulation.
- `ScrollArea::smooth(false)` now settles scroll physics without advancing the scrollbar auto-hide fade timer.
- Eliminated per-frame `ScrollState` clone when `.chaining(...)` is configured on `ScrollArea`.

## [0.2.0] - 2026-12-02

### Added
- `gpui_ext`: `ScrollArea` GPUI widget, `ScrollAreaHandle`, and `ScrollbarTheme` with presets (`macos`, `windows`, `minimal`, `always_visible`) and full color/geometry customization.
- Smooth hover-thickness interpolation (~100ms) on the overlay scrollbar thumb.
- Optional top/bottom GPU linear-gradient scroll edge shadows (`.scroll_shadows(true)`, `.shadow_color(...)`, `.shadow_height(...)`).
- Position helpers on `ScrollAreaHandle`: `is_at_top()`, `is_at_bottom()`, `distance_from_bottom()`, and `progress()`.
- `examples/scroll_area.rs`: Interactive desktop GPUI showcase with live scrollbar theme switcher, smooth-scroll toggle, edge shadows, programmatic scroll buttons, and nested `ScrollChaining::Contain`.
- Non-finite (`NaN`/`Infinity`) input guards across `physics`, `scrollbar`, and `virtual_list`.

### Fixed
- Intercept wheel events before GPUI's built-in `overflow_y_scroll()` listener so smooth physics never fights raw wheel jumps.
- Preserve `.relative().overflow_hidden().min_h_0().min_w_0()` on `ScrollArea` so `.flex_1()` containers scroll out of the box.

## [0.1.0] - 2026-12-02

### Added
- Initial project scaffold with dual MIT/Apache-2.0 licensing and CI workflow.
- `physics`: Smooth scroll integrator, high-res wheel normalization, and rubber-band overscroll math.
- `scrollbar`: Overlay scrollbar thumb geometry, min-size clamping, drag-to-offset conversion, and auto-hide state machine.
- `virtual_list`: Fenwick-tree backed `VirtualMetrics` for `O(log n)` variable-height virtualization.
- `state`: `ScrollState` with `StickToBottom` tracking and nested scroll chaining helpers.
