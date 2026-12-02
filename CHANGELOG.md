# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- `gpui_ext`: `ScrollArea` GPUI widget, `ScrollAreaHandle`, and `ScrollbarTheme` with presets (`macos`, `windows`, `minimal`, `always_visible`) and full color/geometry customization.
- `examples/scroll_area.rs`: Interactive desktop GPUI showcase with live scrollbar theme switcher, smooth-scroll toggle, programmatic scroll buttons, and nested `ScrollChaining::Contain`.
- Non-finite (`NaN`/`Infinity`) input guards across `physics`, `scrollbar`, and `virtual_list`.

## [0.1.0] - 2026-12-02

### Added
- Initial project scaffold with dual MIT/Apache-2.0 licensing and CI workflow.
- `physics`: Smooth scroll integrator, high-res wheel normalization, and rubber-band overscroll math.
- `scrollbar`: Overlay scrollbar thumb geometry, min-size clamping, drag-to-offset conversion, and auto-hide state machine.
- `virtual_list`: Fenwick-tree backed `VirtualMetrics` for `O(log n)` variable-height virtualization.
- `state`: `ScrollState` with `StickToBottom` tracking and nested scroll chaining helpers.
