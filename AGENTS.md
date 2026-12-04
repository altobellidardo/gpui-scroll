# `gpui-scroll` Agent Instructions

Project rules for AI coding agents working in this repository. Keep changes minimal, verified, and synchronized across crate, docs, agent skill, and website.

## 1. Change Synchronization Matrix

Whenever you ship a change, update every affected surface in the same task:

| Change Type | Required Updates |
| :--- | :--- |
| New feature or public API change in `src/` | `CHANGELOG.md` (under `[Unreleased]`), `ROADMAP.md` (check off `[x]` if listed), `docs/GUIDE.md`, and `skills/gpui-scroll/SKILL.md`. |
| User-facing highlight or major ergonomics win | Also reflect in `README.md` and `site/src/pages/index.astro`. |
| Benchmark change (`benches/core_bench.rs`) | Update measured numbers in `README.md`, `site/src/pages/benchmarks.astro`, and `site/src/pages/index.astro` (never invent figures). |
| Headless core change used by WASM demos | Rebuild `site/public/wasm/gpui_scroll_wasm.wasm` via `bun run build:wasm` in `site/`. |
| Version bump in `Cargo.toml` | Sync version in `README.md`, `docs/GUIDE.md`, `skills/gpui-scroll/SKILL.md`, `site/package.json`, `site/src/layouts/Layout.astro`, and `site/src/pages/index.astro`. Regenerate `site/public/og-image.png` on minor/major releases. |

## 2. Rust & GPUI Architecture Rules

- Preserve `#![forbid(unsafe_code)]` and zero `clippy::pedantic` warnings.
- Keep the headless core (`physics`, `scrollbar`, `virtual_list`, `state`, `timeline`) at **zero extra dependencies** (`default-features = false`) with no `gpui` imports.
- Gate all GPUI integration strictly behind `#[cfg(feature = "gpui")]`.
- In `examples/*.rs`, use the Warm Graphite palette from `DESIGN.md` (`examples/common/mod.rs`).
- Never recreate `ScrollAreaHandle` or `VirtualListHandle` inside `Render::render`.
- After programmatic handle mutations inside event handlers (`on_click`, `on_key_down`, etc.), call `window.refresh()`, never `window.request_animation_frame()`.

## 3. Website (`site/`) Rules

- Follow `DESIGN.md` (**Warm Graphite**: `#0C0C0B` ground, `#141311` surface, `#090908` well, `#F5F2EC` ink, `#E87B35` accent, `#52B788` signal, `1px` hairlines, no violet accents).
- Keep all public site copy in **English** with a technical-dry voice (exact APIs, real Criterion metrics, no hype or filler adjectives).
- Preserve `CLS = 0.000`: keep `font-size-adjust` rules in `site/src/styles/global.css`, fixed widths on dynamic labels/copy buttons, shared grid slots for tabbed code panels, and `contain: layout style paint` on interactive WASM widgets.
- Treat `docs/GUIDE.md` as the single source of truth for `/guide` (`site/src/pages/guide.astro` renders it directly — do not duplicate recipes).

## 4. Mandatory Pre-Commit Verification Gate

Run the applicable checks before every `git commit` or `git push`:

```bash
# Rust core (always when touching Cargo.toml, src/, benches/, or examples/)
cargo fmt --all -- --check
cargo clippy --all-targets --no-default-features -- -D warnings
cargo test --no-default-features
cargo test --doc --no-default-features

# GPUI integration (when touching GPUI code or examples)
cargo check --all-targets

# Website (when touching site/ or docs/GUIDE.md)
cd site && bun run build
```

## 5. Security, Releases & Git Conventions

- **Confirm first** before running `cargo publish`, `git push --force`, breaking public API changes, or destructive Cloudflare operations. Run `cargo publish --dry-run` before any release publish.
- **GitHub Actions secrets:** Keep `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` scoped strictly to the final deploy step's `env:` (never workflow/job-level `env:`, never interpolated into shell flags, never triggered on `pull_request` or `pull_request_target`, always `permissions: { contents: read }` and `persist-credentials: false`).
- Never commit build artifacts or temp folders (`site/dist/`, `site/node_modules/`, `site/wasm/target/`, `.taste-skill/`).
- Write code, docs, and Conventional Commit messages (`feat:`, `fix:`, `docs:`, `site:`, `perf:`, `style:`, `release:`) in **English**. Communicate with the maintainer in **Spanish** unless asked otherwise.
