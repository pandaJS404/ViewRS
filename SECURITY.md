# Security Policy / 安全政策

## Supported Versions / 支持的版本

| Version | Supported |
| --- | --- |
| `0.2.x` | ✅ |
| `< 0.2.0` | ❌ |

## Security Practices / 安全设计要点

- **No shell command concatenation**: External printing and update commands in `src/print.rs` and `src/updater.rs` pass paths and URLs strictly via environment variables or direct argv.
- **Zero `unsafe` code** in ViewRS source files.
- **Zero startup network activity**: Update checks run strictly on explicit user action, enforce `https://`, and verify **SHA-256** checksums before executing any downloaded Windows installer.
- **Bounded decompression & decoding**: Compressed PNG metadata chunks (`zTXt` / `iTXt`) are capped at `8 MiB`, and animated GIF/WebP decoding enforces frame and memory caps.
- **Safe external map links**: EXIF GPS map links are strictly validated to `https://` before launching the OS browser via direct argv.
- **Trash instead of hard delete**: `Delete` moves files to the OS Recycle Bin / Trash via the `trash` crate.

## Reporting a Vulnerability / 报告安全漏洞

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report them privately via GitHub Security Advisories:
<https://github.com/pandaJS404/ViewRS/security/advisories/new>

Include:
1. Affected version and OS.
2. Minimal reproduction steps or proof of concept.
3. Expected security impact.

We aim to acknowledge reports within 72 hours.
