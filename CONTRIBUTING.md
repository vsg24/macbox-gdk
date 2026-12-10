# Contributing to MacBox GDK

## Core Rules

1. **GTA 6 compatibility.** This fork welcomes clean-room fixes and workarounds specific to GTA 6, along with improvements to the shared compatibility layer that support the game. Follow the [asset policy](docs/asset-policy.md) for all contributions.
2. **Pass the asset policy:** Run `cargo xtask policy` and `cargo test --workspace` before opening a PR. Install hooks with `cargo xtask install-hooks`.
3. **Tests required:** Bug fixes and new platform features must include synthetic unit tests (or synthetic Metal/DXIL shader tests) that do not rely on external commercial game files.
4. **License compatibility:** This project is licensed under **GPL-3.0-or-later**. Only contribute code you authored or that is compatible with GPL-3.0-or-later, and never copy proprietary SDK headers or binaries.

## Verification Checklist

- `cargo xtask policy` passes with 0 violations
- `cargo test --workspace` passes
- `cargo clippy --workspace --all-targets -- -D warnings` passes
- For Metal backend changes: `sh tools/macos/metal-bridge.sh target/metal tools/macos/gnullvm-cc.sh` builds with zero warnings and `tools/macos/test-wine.sh -p gdk-gpu --lib metal::` passes
