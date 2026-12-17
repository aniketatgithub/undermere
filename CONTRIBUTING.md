# Contributing

Undermere is a deterministic, headless Rust simulation core
(`crates/core`, zero dependencies), a thin window client
(`crates/game`), and a headless multiplayer server (`crates/server`). What the tests render is what the game renders.

## Setup

```sh
cargo test -p undermere-core        # sim tests, no window needed
cargo test -p undermere-server      # bot clients over real sockets
cargo run --release -p undermere    # play
```

## Ground rules

- Claim an issue before starting (comment on it) so work is not doubled.
- Sim changes need a deterministic test. Gameplay-feel claims need a
  measured number (see GAMEPLAY_QA.md for the audit style), not vibes.
- `cargo fmt` and `cargo clippy --workspace --all-targets -- -D warnings`
  must pass. Old saves must keep loading.
- Original names, art, and text only. No assets or names from other games.
- Sign commits with `git commit -s` (DCO).

Good first issues are labelled `good first issue`.
