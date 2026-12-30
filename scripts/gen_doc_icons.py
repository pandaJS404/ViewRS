#!/usr/bin/env python3
"""
Generate dual-layer ViewRS file format icons from the original circular gear PNG.
- Small frames (16/24/32px): oversized bold single letter inside the lower orange belly.
- Large frames (48~1024px): bold full extension name inside the lower orange belly.

Dependency:
  pip install pillow
"""

from __future__ import annotations

import argparse
import io
import shutil
import struct
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont


@dataclass(frozen=True)
class FormatSpec:
    slug: str        # Output filename suffix: doc-{slug}.ico / .icns
    full_text: str   # Used on >= 48px frames
    short_char: str  # Used on <= 32px frames
    win_id: int      # Fixed Win32 resource ID (referenced as "viewrs.exe,-<id>")


# Fixed Win32 resource IDs (1 reserved for main app icon / fallback pure gear)
FORMATS: list[FormatSpec] = [
    FormatSpec("jpg",  "JPG",  "J", 101),
    FormatSpec("png",  "PNG",  "P", 102),
    FormatSpec("webp", "WEBP", "W", 103),
    FormatSpec("gif",  "GIF",  "G", 104),
    FormatSpec("svg",  "SVG",  "S", 105),
    FormatSpec("jxl",  "JXL",  "X", 106),
    FormatSpec("avif", "AVIF", "A", 107),
    FormatSpec("tiff", "TIFF", "T", 108),
]

ICO_SIZES = [16, 24, 32, 48, 256]
ICNS_ICONSET_MAP = [
    ("icon_16x16.png",      16),
    ("icon_16x16@2x.png",   32),
    ("icon_32x32.png",      32),
    ("icon_32x32@2x.png",   64),
    ("icon_128x128.png",    128),
    ("icon_128x128@2x.png", 256),
    ("icon_256x256.png",    256),
    ("icon_256x256@2x.png", 512),
    ("icon_512x512.png",    512),
    ("icon_512x512@2x.png", 1024),
]

# ---------- Visual tuning ----------
CANVAS_SIZE = 1024
SMALL_MAX_SIZE = 32

CENTER_X_RATIO = 0.50
LARGE_Y_RATIO = 0.728
SMALL_Y_RATIO = 0.715

FONT_RATIO_3CHAR = 0.158
FONT_RATIO_4CHAR = 0.132
FONT_RATIO_SINGLE = 0.335

TEXT_COLOR = (255, 255, 255, 255)
BELLY_STROKE_COLOR = (210, 83, 47, 255)
SMALL_STROKE_WIDTH = 14
# -----------------------------------

ROOT_DIR = Path(__file__).resolve().parent.parent
DEFAULT_LOGO = ROOT_DIR / "assets" / "icon.png"
WIN_OUT_DIR = ROOT_DIR / "assets" / "icons" / "windows"
MAC_OUT_DIR = ROOT_DIR / "assets" / "icons" / "macos"
PREVIEW_OUT = ROOT_DIR / "assets" / "icons" / "preview.png"

FONT_CANDIDATES = [
    "assets/fonts/Inter-ExtraBold.ttf",
    "assets/fonts/Inter-Bold.ttf",
    r"C:\Windows\Fonts\segoeuib.ttf",
    r"C:\Windows\Fonts\arialbd.ttf",
    "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
    "/System/Library/Fonts/HelveticaNeue.ttc",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
]


def resolve_font_path(custom_font: str | None) -> str:
    candidates = [custom_font] if custom_font else []
    candidates.extend(FONT_CANDIDATES)
    for item in candidates:
        if not item:
            continue
        p = Path(item)
        if not p.is_absolute():
            p = ROOT_DIR / p
        if p.exists():
            return str(p)
    raise SystemExit("No bold font found. Pass --font <path>.")


def render_small_badge_master(base_logo: Image.Image, font_path: str, letter: str) -> Image.Image:
    """方案 A：16~32px 小图保留 ViewRS 齿轮，右下角叠加高对比圆角实心徽标 + 超大粗体单字母。"""
    img = base_logo.copy()
    draw = ImageDraw.Draw(img)

    # 右下角圆角徽标（1024px 画布下足够大，缩到 16px 约 10x9px，字母极清晰锐利）
    bx0, by0, bx1, by1 = 408, 416, 1004, 1004
    radius = 152

    # 极细白边隔开底层齿轮，保证在浅/深色资源管理器列表底色上都干净利落
    outline_pad = 36
    draw.rounded_rectangle(
        [bx0 - outline_pad, by0 - outline_pad, bx1 + outline_pad, by1 + outline_pad],
        radius=radius + outline_pad // 2,
        fill=(255, 255, 255, 255),
    )
    # 同色系深暖锈橙底牌（与齿轮橙色浑然一体，白字对比度清晰不突兀）
    draw.rounded_rectangle(
        [bx0, by0, bx1, by1],
        radius=radius,
        fill=(178, 60, 32, 255),
    )

    cx = (bx0 + bx1) // 2
    cy = (by0 + by1) // 2 + 4
    font_px = 500
    font = ImageFont.truetype(font_path, font_px)
    draw.text((cx, cy), letter, font=font, fill=TEXT_COLOR, anchor="mm")
    return img


def render_master(base_logo: Image.Image, font_path: str, text: str, is_small: bool) -> Image.Image:
    if is_small:
        return render_small_badge_master(base_logo, font_path, text)

    img = base_logo.copy()
    draw = ImageDraw.Draw(img)
    ratio = FONT_RATIO_3CHAR if len(text) <= 3 else FONT_RATIO_4CHAR
    font_px = int(CANVAS_SIZE * ratio)
    center_y = int(CANVAS_SIZE * LARGE_Y_RATIO)
    font = ImageFont.truetype(font_path, font_px)
    center_x = int(CANVAS_SIZE * CENTER_X_RATIO)
    draw.text(
        (center_x, center_y),
        text,
        font=font,
        fill=TEXT_COLOR,
        anchor="mm",
    )
    return img


def resize_frame(master: Image.Image, size: int) -> Image.Image:
    return master.resize((size, size), Image.Resampling.LANCZOS)


def write_png_ico(frames: dict[int, Image.Image], out_ico: Path) -> None:
    ordered_sizes = sorted(frames.keys())
    encoded: list[tuple[int, bytes]] = []
    for size in ordered_sizes:
        buf = io.BytesIO()
        frames[size].save(buf, format="PNG", optimize=True)
        encoded.append((size, buf.getvalue()))

    header = struct.pack("<HHH", 0, 1, len(encoded))
    offset = 6 + 16 * len(encoded)
    entries = bytearray()
    payloads = bytearray()

    for size, data in encoded:
        dim = 0 if size >= 256 else size
        entries.extend(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset))
        payloads.extend(data)
        offset += len(data)

    out_ico.write_bytes(header + bytes(entries) + bytes(payloads))


def write_icns(frames: dict[int, Image.Image], out_icns: Path, tmp_dir: Path, slug: str) -> None:
    iconutil = shutil.which("iconutil")
    if iconutil:
        iconset_dir = tmp_dir / f"doc-{slug}.iconset"
        iconset_dir.mkdir(parents=True, exist_ok=True)
        for filename, size in ICNS_ICONSET_MAP:
            frames[size].save(iconset_dir / filename, format="PNG")
        subprocess.run([iconutil, "-c", "icns", str(iconset_dir), "-o", str(out_icns)], check=True)
        return

    icns_sizes = [16, 32, 64, 128, 256, 512, 1024]
    frames[1024].save(
        out_icns,
        format="ICNS",
        append_images=[frames[s] for s in icns_sizes if s != 1024],
    )


def write_windows_rc(out_rc: Path) -> None:
    lines = [
        "// Auto-generated by scripts/gen_doc_icons.py. Do not edit manually.",
        "// ID 1 is the main application icon AND fallback icon for unlisted image formats.",
        '1 ICON "app.ico"',
        "",
    ]
    for spec in FORMATS:
        lines.append(f'{spec.win_id} ICON "doc-{spec.slug}.ico"')
    lines.append("")
    out_rc.write_text("\n".join(lines), encoding="utf-8")


def write_preview_sheet(all_frames: list[tuple[FormatSpec, dict[int, Image.Image]]], out_path: Path) -> None:
    cols = 4
    cell_w, cell_h = 260, 290
    pad = 24
    rows = (len(all_frames) + cols - 1) // cols
    sheet = Image.new("RGBA", (cols * cell_w + pad * 2, rows * cell_h + pad * 2), (245, 246, 248, 255))
    draw = ImageDraw.Draw(sheet)

    for idx, (spec, frames) in enumerate(all_frames):
        r, c = divmod(idx, cols)
        x0 = pad + c * cell_w
        y0 = pad + r * cell_h

        big = frames[256].resize((160, 160), Image.Resampling.LANCZOS)
        sheet.alpha_composite(big, (x0 + 40, y0 + 12))

        cursor_x = x0 + 24
        for sz in (48, 32, 24, 16):
            sheet.alpha_composite(frames[sz], (cursor_x, y0 + 190 + (48 - sz)))
            cursor_x += sz + 18

        draw.text(
            (x0 + 24, y0 + 252),
            f"{spec.full_text} / {spec.short_char}  (ID {spec.win_id})",
            fill=(40, 45, 55, 255),
        )

    sheet.save(out_path, format="PNG")


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate ViewRS dual-layer document icons.")
    parser.add_argument("--logo", type=Path, default=DEFAULT_LOGO, help="Path to source icon.png")
    parser.add_argument("--font", type=str, default=None, help="Path to a bold/extrabold .ttf/.otf font")
    args = parser.parse_args()

    if not args.logo.exists():
        raise SystemExit(f"Source logo not found: {args.logo}")

    font_path = resolve_font_path(args.font)
    print(f"Source logo: {args.logo}")
    print(f"Using font:  {font_path}")

    WIN_OUT_DIR.mkdir(parents=True, exist_ok=True)
    MAC_OUT_DIR.mkdir(parents=True, exist_ok=True)

    base_logo = Image.open(args.logo).convert("RGBA").resize(
        (CANVAS_SIZE, CANVAS_SIZE), Image.Resampling.LANCZOS
    )

    app_frames = {s: resize_frame(base_logo, s) for s in ICO_SIZES}
    write_png_ico(app_frames, WIN_OUT_DIR / "app.ico")

    all_needed_sizes = sorted(set(ICO_SIZES) | {s for _, s in ICNS_ICONSET_MAP})
    preview_records: list[tuple[FormatSpec, dict[int, Image.Image]]] = []

    with tempfile.TemporaryDirectory(prefix="viewrs-icons-") as tmp:
        tmp_dir = Path(tmp)
        for spec in FORMATS:
            large_master = render_master(base_logo, font_path, spec.full_text, is_small=False)
            small_master = render_master(base_logo, font_path, spec.short_char, is_small=True)

            frames: dict[int, Image.Image] = {}
            for size in all_needed_sizes:
                src = small_master if size <= SMALL_MAX_SIZE else large_master
                frames[size] = resize_frame(src, size)

            ico_path = WIN_OUT_DIR / f"doc-{spec.slug}.ico"
            icns_path = MAC_OUT_DIR / f"doc-{spec.slug}.icns"

            write_png_ico({s: frames[s] for s in ICO_SIZES}, ico_path)
            write_icns(frames, icns_path, tmp_dir, spec.slug)
            preview_records.append((spec, frames))
            print(f"  [OK] {spec.full_text:<4} (small: {spec.short_char}) -> {ico_path.name} (ID {spec.win_id})")

    rc_path = WIN_OUT_DIR / "app_icons.rc"
    write_windows_rc(rc_path)
    write_preview_sheet(preview_records, PREVIEW_OUT)

    print(f"\nDone! Preview saved to: {PREVIEW_OUT}")


if __name__ == "__main__":
    main()
