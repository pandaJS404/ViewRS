#!/usr/bin/env python3
"""Generate structured GitHub Release notes from CHANGELOG.md."""

from __future__ import annotations

import pathlib
import sys


def extract_changelog_section(changelog: str, tag: str) -> str:
    ver = tag.strip().lstrip("vV")
    if not ver:
        return ""
    target_v = f"## [v{ver}]"
    target_plain = f"## [{ver}]"
    collecting = False
    lines: list[str] = []
    for line in changelog.splitlines():
        stripped = line.strip()
        if not collecting:
            if stripped.startswith(target_v) or stripped.startswith(target_plain):
                collecting = True
            continue
        if stripped.startswith("## ["):
            break
        lines.append(line)
    return "\n".join(lines).strip()


def build_notes(tag: str, repo: str, changelog_text: str) -> str:
    base = f"https://github.com/{repo}/releases/download/{tag}"
    section = extract_changelog_section(changelog_text, tag)
    if not section:
        section = f"本次版本 `{tag}` 的详细更新记录请查看仓库 [CHANGELOG.md](https://github.com/{repo}/blob/{tag}/CHANGELOG.md)。"

    return "\n".join(
        [
            "### 推荐下载",
            "",
            "| 平台 | 安装包（推荐） | 便携版 / 其他 |",
            "| --- | --- | --- |",
            f"| **Windows (x64)** | [安装版 setup.exe]({base}/ViewRS-{tag}-windows-x64-setup.exe) | [便携版 .zip]({base}/ViewRS-{tag}-windows-x64.zip) · [MSI 安装包]({base}/ViewRS-{tag}-windows-x64.msi) |",
            f"| **macOS (Apple Silicon)** | [arm64 .dmg]({base}/ViewRS-{tag}-macos-arm64.dmg) | [arm64 .tar.gz]({base}/ViewRS-{tag}-macos-arm64.tar.gz) |",
            f"| **macOS (Intel)** | [x64 .dmg]({base}/ViewRS-{tag}-macos-x64.dmg) | [x64 .tar.gz]({base}/ViewRS-{tag}-macos-x64.tar.gz) |",
            f"| **Linux (x64)** | [amd64 .deb]({base}/ViewRS-{tag}-linux-x64.deb) | [x64 .tar.gz]({base}/ViewRS-{tag}-linux-x64.tar.gz) |",
            "",
            "> **首次启动提示（暂未完成商业代码签名）**",
            "> - **Windows SmartScreen**：点击弹窗中的 **「更多信息」→「仍要运行」** 即可。",
            "> - **macOS Gatekeeper**：若提示“已损坏”或无法打开，请在终端执行：",
            ">   `xattr -cr /Applications/ViewRS.app`",
            "> - 所有安装包均附带同名 `.sha256` 校验文件，可用于完整性校验。",
            "",
            "---",
            "",
            f"## {tag} 更新内容",
            "",
            section,
            "",
            f"**完整变更记录**：https://github.com/{repo}/releases/tag/{tag}",
            "",
        ]
    )


def main() -> int:
    if len(sys.argv) < 4:
        print(
            "Usage: build_release_notes.py <tag> <repo> <output_path> [changelog_path]",
            file=sys.stderr,
        )
        return 1
    tag = sys.argv[1]
    repo = sys.argv[2]
    output_path = pathlib.Path(sys.argv[3])
    changelog_path = pathlib.Path(sys.argv[4] if len(sys.argv) > 4 else "CHANGELOG.md")
    changelog_text = (
        changelog_path.read_text(encoding="utf-8") if changelog_path.is_file() else ""
    )
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(build_notes(tag, repo, changelog_text), encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
