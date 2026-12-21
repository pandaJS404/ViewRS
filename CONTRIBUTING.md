# Contributing to ViewRS / 参与贡献

Thanks for your interest in ViewRS! / 感谢你关注并参与 ViewRS！

## Development Setup / 开发环境

1. Install stable Rust (`edition = "2024"`): `rustup update stable`
2. Install platform dependencies listed in [README.md](README.md) / [README.en.md](README.en.md).
3. Clone and run:
   ```bash
   git clone git@github.com:pandaJS404/ViewRS.git
   cd ViewRS
   cargo run
   ```

## Before Submitting a PR / 提交 PR 前请确保

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

### Repository Rules / 代码规范

- **Zero `unsafe` / Zero `catch_unwind` / Zero production `.unwrap()`**
- **No shell string interpolation** in external commands (always pass arguments via `.arg(...)` or `.env(...)`).
- **Keep `gpui` and `gpui_platform` pinned** to exact versions (`=0.3.0`) unless intentionally upgrading and testing across platforms.
- **Keep Windows installers strictly per-user** (`PrivilegesRequired=lowest` in `packaging/windows/ViewRS.iss`, `InstallScope="perUser"` in `packaging/windows/ViewRS.wxs`).
- **Keep version numbers in sync** across `Cargo.toml`, `src/main.rs`, `packaging/windows/ViewRS.iss`, and `CHANGELOG.md` on releases.
- **No build artifacts in Git**: Do not commit `target/`, `dist/`, `*.zip`, `*.msi`, `*.dmg`, `*.deb`, or `Cargo.lock`.
- Follow the checks in [TESTING.md](TESTING.md) when changing UI layout, shortcuts, printing, metadata, editor, updater, or icon assets.

## Commit Style / 提交风格

Use concise Conventional Commits prefixes: `feat:`, `fix:`, `docs:`, `refactor:`, `perf:`, `test:`, `chore:`.

## License / 协议

By submitting a contribution, you agree that it will be licensed under the repository's `LICENSE` (`MITNC-1.0` / `LicenseRef-MITNC-1.0`).
