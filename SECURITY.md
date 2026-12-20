# Security Policy / 安全政策

## Supported Versions / 支持的版本

| Version | Supported |
| --- | --- |
| `0.2.x` | ✅ |
| `< 0.2.0` | ❌ |

## Security Practices / 安全设计要点

- **No shell command concatenation**: External printing commands in `src/print.rs` pass paths strictly via environment variables (`$env:VIEWRS_PRINT_PATH`) or direct argv (`-- <path>`).
- **Zero `unsafe` code** in ViewRS source files.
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
