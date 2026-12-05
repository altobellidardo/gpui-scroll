# `gpui-scroll` Agent Instructions

Project rules for AI coding agents working in this repository. Keep changes minimal, verified, and synchronized across the Rust crate, docs, agent skill, and website.

## 0. Repository Map

- `src/` — Core crate (`physics`, `scrollbar`, `virtual_list`, `state`, `timeline` = zero-dep headless core; `gpui_ext`, `gpui_native`, `gpui_virtual` gated behind `feature = "gpui"`).
- `examples/` — Runnable GPUI demos sharing Warm Graphite styling from `examples/common/mod.rs`.
- `benches/core_bench.rs` — Criterion benchmarks for the headless core.
- `docs/GUIDE.md` — Single source of truth for usage recipes (rendered directly by `site/src/pages/guide.astro` at `/guide`).
- `skills/gpui-scroll/SKILL.md` — Official Agent Skill for downstream AI coding agents.
- `site/` — Astro website deployed to Cloudflare Workers Static Assets (`gpui-scroll` → `https://gpui-scroll.altobellidardo.workers.dev`).
  - `site/src/lib/version.ts` reads `CRATE_VERSION` from `../Cargo.toml` at build time (do not hardcode crate versions in Astro components).
  - `site/wasm/` holds the WASM wrapper crate; `site/public/wasm/gpui_scroll_wasm.wasm` is its built output (generated via `bun run build:wasm`).
  - `site/scripts/generate-og.mjs` regenerates `site/public/og-image.png` (`bun run build:og`).

## 1. Change Synchronization Matrix

Every task must update all affected surfaces before completion:

| Change Type | Required Updates |
| :--- | :--- |
| Public API or behavior change in `src/` | `CHANGELOG.md` (under `## [Unreleased]` using Keep a Changelog categories `Added` / `Changed` / `Fixed`; never cut a new `[x.y.z]` section unless asked), `ROADMAP.md` (`[x]` if listed), `docs/GUIDE.md`, and `skills/gpui-scroll/SKILL.md`. |
| User-facing highlight or major ergonomics win | Also update `README.md` and `site/src/pages/index.astro`. |
| Benchmark change (`benches/core_bench.rs`) | Re-run Criterion and update exact measured numbers in `README.md`, `site/src/pages/benchmarks.astro`, and `site/src/pages/index.astro` (never estimate or invent figures). |
| Headless core change used by WASM demos | Rebuild WASM via `(cd site && bun run build:wasm)` and commit the updated `site/public/wasm/gpui_scroll_wasm.wasm`. |
| Version bump in `Cargo.toml` | Astro pages read `Cargo.toml` automatically via `site/src/lib/version.ts`. Sync static version strings in `README.md`, `docs/GUIDE.md`, `skills/gpui-scroll/SKILL.md`, and `site/package.json`. On minor/major releases, regenerate the share card via `(cd site && bun run build:og)`. |

## 2. Rust & GPUI Architecture Rules (`src/`, `examples/`, `benches/`)

- **Safety, MSRV & Lints:** Preserve `#![forbid(unsafe_code)]`, Rust edition `2024` / MSRV `1.85`, `missing_docs = "warn"`, and zero `clippy::pedantic` warnings.
- **Headless Isolation:** Keep `physics`, `scrollbar`, `virtual_list`, `state`, and `timeline` at **zero extra dependencies** (`default-features = false`) with zero `gpui` imports.
- **Feature Gating & Doctests:** Gate all GPUI integration strictly behind `#[cfg(feature = "gpui")]`. Because `docs.rs` builds with `no-default-features = true`, core doctests must pass under `--no-default-features`, and GPUI-only doc examples must be marked `rust,ignore` (or gated).
- **Handle Lifecycle:** Never instantiate `ScrollAreaHandle` or `VirtualListHandle` inside `Render::render` (resets state every frame). Store handles on the GPUI view struct.
- **GPUI Repaint Trigger:** After programmatic handle mutations inside event handlers (`on_click`, `on_key_down`, etc.), call `window.refresh()`, never `window.request_animation_frame()` (calling `request_animation_frame` outside `request_layout`/`prepaint`/`paint` panics in GPUI).
- **Example Styling:** In `examples/*.rs`, use the Warm Graphite palette from `DESIGN.md` via `examples/common/mod.rs`.

## 3. Website Rules (`site/`, `docs/GUIDE.md`)

- **Visual System:** Follow `DESIGN.md` (**Warm Graphite**: `#0C0C0B` ground, `#141311` surface, `#090908` well, `#F5F2EC` ink, `#E87B35` accent, `#52B788` signal, `1px` hairlines, no violet/purple accents).
- **Voice & Language:** All site copy, comments, and docs must be in **English** with a technical-dry tone (exact APIs, real Criterion metrics, no marketing fluff).
- **Zero Layout Shift (`CLS = 0.000`):** Keep `font-size-adjust` rules in `site/src/styles/global.css`, fixed dimensions on dynamic labels/copy buttons, shared CSS grid slots for tabbed code panels, and `contain: layout style paint` on interactive WASM containers.
- **Single Source of Truth:** Never duplicate guide recipes inside `site/src/pages/guide.astro`; it renders `docs/GUIDE.md` directly.

## 4. Two-Tier Development & Pre-Commit Verification Gate

Use the **fast loop** during iterative edits to avoid relinking GPUI, examples, or Criterion, and run the **full gate** before every `git commit` or `git push` (using subshells so `cwd` stays at the repo root):

```bash
# Tier 1 — Fast edit loop (< 2s, zero GPUI/Criterion link)
cargo test --lib --no-default-features

# Tier 2 — Full pre-commit gate (always when touching Cargo.toml, src/, benches/, or examples/)
cargo fmt --all -- --check
cargo clippy --all-targets --no-default-features -- -D warnings
cargo test --lib --tests --doc --no-default-features

# When touching GPUI integration or examples/
cargo test --lib
cargo check --examples --benches

# When touching site/ or docs/GUIDE.md
(cd site && bun run build)
```

## 5. Security, Releases & Git Conventions

- **Confirm First:** Stop and ask before running `cargo publish`, `git push --force`, breaking public API changes, or destructive Cloudflare operations. Always run `cargo publish --dry-run` before publishing.
- **GitHub Actions Security:** Keep `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` scoped strictly to the final deploy step's `env:` (never workflow/job-level `env:`, never interpolated into shell arguments, never triggered on `pull_request` or `pull_request_target`). Always set `permissions: { contents: read }` and `persist-credentials: false`.
- **Clean Working Tree:** Never commit build artifacts or local temp folders (`site/dist/`, `site/node_modules/`, `site/wasm/target/`, `.taste-skill/`, `.impeccable/`).
- **Language & Commits:** Write all code, `// TODO`s, doc comments, PRs/issues, docs, and Conventional Commit messages (`feat:`, `fix:`, `docs:`, `site:`, `perf:`, `style:`, `release:`) in **English**. Communicate with the maintainer in **Spanish** unless asked otherwise.
