# Contributing to `gpui-scroll`

Thank you for your interest in contributing to `gpui-scroll`!

## Getting Started

1. Fork the repository and create a branch from `main`.
2. Ensure you have a recent Rust toolchain (`rust-version` is specified in `Cargo.toml`).
3. Run the fast test suite:
   ```bash
   cargo test --no-default-features
   ```
4. Check formatting and lints before opening a PR:
   ```bash
   cargo fmt --check
   cargo clippy --all-targets --no-default-features -- -D warnings
   ```

## Design Principles

- **Zero `unsafe` code** (`unsafe_code = "forbid"`).
- **Testable core:** Keep layout math, physics, and virtualization logic decoupled from windowing so they can be verified deterministically in milliseconds.
- **Idiomatic GPUI ergonomics:** Match GPUI's builder/fluent style wherever GPUI widgets are exposed.

## Commit & PR Guidelines

- Keep PRs focused on a single bug fix or feature.
- Add unit tests for any new math, edge case, or state machine transition.
- Update `CHANGELOG.md` under `[Unreleased]` for user-facing changes.

### PR Review Checklist

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --all-targets --no-default-features -- -D warnings` passes
- [ ] `cargo test --no-default-features` passes (including edge cases like `NaN`/`0`/empty bounds)
- [ ] No `unsafe` code introduced (`#![forbid(unsafe_code)]`)

## License

By contributing, you agree that your contributions will be dual-licensed under MIT and Apache-2.0.
