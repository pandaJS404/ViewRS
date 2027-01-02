#!/usr/bin/env python3
"""Generate the local 6-folder ViewRS 'Hell Test Suite' in ./tests_hell/."""

import gzip
import io
import os
import struct
import zlib
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent / "tests_hell"


def load_font(size: int):
    for candidate in [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ]:
        if os.path.exists(candidate):
            try:
                return ImageFont.truetype(candidate, size)
            except Exception:
                pass
    return ImageFont.load_default()


def png_chunk(chunk_type: bytes, data: bytes) -> bytes:
    crc = zlib.crc32(chunk_type + data) & 0xFFFFFFFF
    return struct.pack(">I", len(data)) + chunk_type + data + struct.pack(">I", crc)


def write_streaming_rgb_png(path: Path, width: int, height: int, stripe_height: int = 512):
    """Stream a huge valid RGB PNG directly to disk with minimal RAM."""
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    compressor = zlib.compressobj(level=1)
    idat_parts = []
    # Prebuild a few colorful scanlines so the scroll has clear visual markers every 512px
    band_colors = [
        (36, 72, 130),
        (58, 120, 140),
        (110, 62, 140),
        (150, 74, 96),
        (46, 130, 92),
    ]
    row_cache = {}
    for idx, (r, g, b) in enumerate(band_colors):
        row = bytearray(1 + width * 3)
        row[0] = 0  # filter None
        px = bytes([r, g, b])
        row[1:] = px * width
        # Add crisp horizontal white gridline every band start
        row_cache[idx] = bytes(row)
    white_row = b"\x00" + (b"\xf0\xf0\xf0" * width)

    for y in range(height):
        if y % stripe_height == 0 or y % stripe_height == 1:
            line = white_row
        else:
            line = row_cache[(y // stripe_height) % len(band_colors)]
        chunk = compressor.compress(line)
        if chunk:
            idat_parts.append(chunk)
    tail = compressor.flush()
    if tail:
        idat_parts.append(tail)

    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(png_chunk(b"IHDR", ihdr))
        f.write(png_chunk(b"IDAT", b"".join(idat_parts)))
        f.write(png_chunk(b"IEND", b""))


def write_solid_bomb_png(path: Path, width: int, height: int):
    """Create a tiny-on-disk, massive-uncompressed RGB PNG compression bomb."""
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    compressor = zlib.compressobj(level=6)
    row = b"\x00" + (b"\x20\x60\xb0" * width)
    idat_parts = []
    for _ in range(height):
        chunk = compressor.compress(row)
        if chunk:
            idat_parts.append(chunk)
    tail = compressor.flush()
    if tail:
        idat_parts.append(tail)
    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(png_chunk(b"IHDR", ihdr))
        f.write(png_chunk(b"IDAT", b"".join(idat_parts)))
        f.write(png_chunk(b"IEND", b""))


def s15fixed16(val: float) -> bytes:
    return struct.pack(">i", int(round(val * 65536.0)))


def u8fixed8(val: float) -> bytes:
    return struct.pack(">H", int(round(val * 256.0)))


def build_icc_v2_rgb(
    desc: str,
    r_xyz: tuple[float, float, float],
    g_xyz: tuple[float, float, float],
    b_xyz: tuple[float, float, float],
    gamma: float = 2.2,
) -> bytes:
    """Build a minimal, strictly valid ICC v2.1 RGB Matrix-TRC profile."""
    def xyz_tag(xyz):
        return b"XYZ " + b"\x00\x00\x00\x00" + s15fixed16(xyz[0]) + s15fixed16(xyz[1]) + s15fixed16(xyz[2])

    def curv_tag(g):
        return b"curv" + b"\x00\x00\x00\x00" + struct.pack(">I", 1) + u8fixed8(g) + b"\x00\x00"

    desc_ascii = desc.encode("ascii", "replace") + b"\x00"
    desc_body = (
        b"desc"
        + b"\x00\x00\x00\x00"
        + struct.pack(">I", len(desc_ascii))
        + desc_ascii
        + b"\x00" * 12
    )
    cprt_ascii = b"ViewRS Test Suite\x00"
    cprt_body = b"text" + b"\x00\x00\x00\x00" + cprt_ascii

    tags = [
        (b"desc", desc_body),
        (b"cprt", cprt_body),
        (b"wtpt", xyz_tag((0.9642, 1.0000, 0.8249))),
        (b"rXYZ", xyz_tag(r_xyz)),
        (b"gXYZ", xyz_tag(g_xyz)),
        (b"bXYZ", xyz_tag(b_xyz)),
        (b"rTRC", curv_tag(gamma)),
        (b"gTRC", curv_tag(gamma)),
        (b"bTRC", curv_tag(gamma)),
    ]

    header_size = 128
    table_size = 4 + len(tags) * 12
    offset = header_size + table_size
    if offset % 4:
        offset += 4 - (offset % 4)

    table = bytearray(struct.pack(">I", len(tags)))
    body = bytearray()
    for sig, data in tags:
        padded = data + (b"\x00" * ((4 - len(data) % 4) % 4))
        table += sig + struct.pack(">II", offset, len(data))
        body += padded
        offset += len(padded)

    total_size = header_size + len(table) + len(body)
    header = bytearray(128)
    header[0:4] = struct.pack(">I", total_size)
    header[8:12] = struct.pack(">I", 0x02100000)  # v2.1
    header[12:16] = b"mntr"
    header[16:20] = b"RGB "
    header[20:24] = b"XYZ "
    header[36:40] = b"acsp"
    # D50 illuminant in header (bytes 68..80)
    header[68:80] = s15fixed16(0.9642) + s15fixed16(1.0000) + s15fixed16(0.8249)
    return bytes(header) + bytes(table) + bytes(body)


def make_exif_orientation_sample(orientation: int) -> tuple[Image.Image, bytes]:
    """Create a clear upright image, inversely transform it, and tag with EXIF Orientation 1..8."""
    w, h = 640, 480
    upright = Image.new("RGB", (w, h), (26, 30, 42))
    draw = ImageDraw.Draw(upright)
    # Top bright green bar + bottom red bar + arrow pointing UP + crisp text
    draw.rectangle([0, 0, w, 64], fill=(46, 170, 96))
    draw.rectangle([0, h - 48, w, h], fill=(190, 56, 68))
    draw.polygon([(w // 2, 100), (w // 2 - 70, 210), (w // 2 + 70, 210)], fill=(250, 210, 70))
    draw.rectangle([w // 2 - 22, 210, w // 2 + 22, 330], fill=(250, 210, 70))
    font_big = load_font(42)
    font_sm = load_font(24)
    draw.text((28, 12), f"TOP  |  EXIF Orientation = {orientation}", fill=(255, 255, 255), font=font_sm)
    draw.text((190, 355), f"UP  #{orientation}", fill=(240, 244, 255), font=font_big)
    draw.text((28, h - 38), "BOTTOM (Should read upright left-to-right)", fill=(255, 255, 255), font=font_sm)

    # Apply the INVERSE of EXIF orientation so correct decoders recover `upright`
    if orientation == 1:
        stored = upright
    elif orientation == 2:
        stored = upright.transpose(Image.Transpose.FLIP_LEFT_RIGHT)
    elif orientation == 3:
        stored = upright.transpose(Image.Transpose.ROTATE_180)
    elif orientation == 4:
        stored = upright.transpose(Image.Transpose.FLIP_TOP_BOTTOM)
    elif orientation == 5:
        stored = upright.transpose(Image.Transpose.TRANSPOSE)
    elif orientation == 6:
        # Decoder does rotate90 CW (Pillow ROTATE_270), so inverse is rotate90 CCW (Pillow ROTATE_90)
        stored = upright.transpose(Image.Transpose.ROTATE_90)
    elif orientation == 7:
        stored = upright.transpose(Image.Transpose.TRANSVERSE)
    elif orientation == 8:
        # Decoder does rotate270 CW (Pillow ROTATE_90), so inverse is rotate90 CW (Pillow ROTATE_270)
        stored = upright.transpose(Image.Transpose.ROTATE_270)
    else:
        stored = upright

    exif = Image.Exif()
    exif[0x0112] = orientation
    return stored, exif.tobytes()


def generate_01_limits():
    d = ROOT / "01_极限尺寸与比例"
    d.mkdir(parents=True, exist_ok=True)
    print("[01] Generating extreme dimensions & ratios...")

    Image.new("RGB", (1, 1), (255, 64, 64)).save(d / "01_1x1.png")
    img_line = Image.new("RGB", (1, 200), (64, 180, 255))
    img_line.save(d / "02_1x200_vertical_line.png")

    px = Image.new("RGBA", (16, 16), (0, 0, 0, 0))
    draw = ImageDraw.Draw(px)
    draw.rectangle([2, 2, 13, 13], fill=(255, 140, 40, 255))
    draw.rectangle([5, 5, 10, 10], fill=(40, 180, 255, 255))
    px.save(d / "03_16x16_pixel_art.png")

    write_streaming_rgb_png(d / "04_1080x50000_long_scroll.png", 1080, 50000)
    write_streaming_rgb_png(d / "05_1080x262144_ultra_scroll.png", 1080, 262144, stripe_height=2048)

    # 30,000 x 2,000 panorama JPEG (built fast via tiling a 1000x2000 strip)
    strip = Image.new("RGB", (1000, 2000), (30, 80, 130))
    sdraw = ImageDraw.Draw(strip)
    sdraw.rectangle([0, 0, 1000, 600], fill=(45, 110, 175))
    sdraw.rectangle([0, 1400, 1000, 2000], fill=(35, 65, 55))
    sdraw.line([(0, 0), (0, 2000)], fill=(230, 230, 230), width=4)
    pano = Image.new("RGB", (30000, 2000))
    for x in range(0, 30000, 1000):
        pano.paste(strip, (x, 0))
    pano.save(d / "06_30000x2000_panorama.jpg", quality=80)
    del pano

    # 120 MP aerial-scale JPEG (12,000 x 10,000)
    tile = Image.new("RGB", (1000, 1000), (42, 92, 72))
    tdraw = ImageDraw.Draw(tile)
    tdraw.rectangle([10, 10, 990, 990], outline=(200, 220, 190), width=4)
    tdraw.ellipse([250, 250, 750, 750], fill=(60, 130, 160))
    big = Image.new("RGB", (12000, 10000))
    for y in range(0, 10000, 1000):
        for x in range(0, 12000, 1000):
            big.paste(tile, (x, y))
    big.save(d / "07_12000x10000_120mp.jpg", quality=82)
    del big

    # 20,000 x 20,000 solid PNG compression bomb (400 MP, < 500 KB on disk!)
    write_solid_bomb_png(d / "08_20000x20000_bomb.png", 20000, 20000)


def generate_02_color_meta():
    d = ROOT / "02_色彩与元数据"
    d.mkdir(parents=True, exist_ok=True)
    print("[02] Generating EXIF 1-8, CMYK, ICC (Display P3 / Adobe RGB / R<->B swap), 16-bit & Alpha...")

    for ori in range(1, 9):
        img, exif_bytes = make_exif_orientation_sample(ori)
        img.save(d / f"01_exif_orientation_{ori}.jpg", quality=92, exif=exif_bytes)

    # CMYK JPEG with color patches (pure Cyan, Magenta, Yellow, Key, Red, Green, Blue, White)
    cmyk = Image.new("CMYK", (800, 400), (0, 0, 0, 0))
    cd = ImageDraw.Draw(cmyk)
    patches = [
        (0, 255, 255, 0),    # Red
        (255, 0, 255, 0),    # Green
        (255, 255, 0, 0),    # Blue
        (255, 0, 0, 0),      # Cyan
        (0, 255, 0, 0),      # Magenta
        (0, 0, 255, 0),      # Yellow
        (0, 0, 0, 0),        # White
        (0, 0, 0, 255),      # Black
    ]
    for i, col in enumerate(patches):
        cd.rectangle([i * 100, 0, (i + 1) * 100, 400], fill=col)
    cmyk.save(d / "02_cmyk_patches.jpg", quality=95)

    # Swapped R<->B ICC profile (sRGB primaries with rXYZ & bXYZ swapped!)
    # Raw pixel = BLUE (0, 0, 255). With ICC color management ON -> displays RED! Without ICC -> BLUE!
    srgb_r = (0.43607, 0.22250, 0.01393)
    srgb_g = (0.38506, 0.71688, 0.09710)
    srgb_b = (0.14308, 0.06062, 0.71417)
    swapped_icc = build_icc_v2_rgb("Swapped R-B Test Profile", srgb_b, srgb_g, srgb_r, gamma=2.2)
    swap_img = Image.new("RGB", (640, 360), (20, 40, 235))
    sd = ImageDraw.Draw(swap_img)
    sd.text((40, 140), "ICC OK = RED  |  NO ICC = BLUE", fill=(255, 255, 255), font=load_font(32))
    swap_img.save(d / "03_icc_swapped_rb_must_be_red.png", icc_profile=swapped_icc)
    swap_img.save(d / "04_icc_swapped_rb_must_be_red.jpg", quality=95, icc_profile=swapped_icc)

    # Display P3 ICC profile (D50 adapted primaries)
    p3_icc = build_icc_v2_rgb(
        "Display P3",
        (0.51512, 0.24120, -0.00105),
        (0.29198, 0.69225, 0.04189),
        (0.15710, 0.06657, 0.78407),
        gamma=2.2,
    )
    p3_img = Image.new("RGB", (640, 360), (230, 55, 55))
    ImageDraw.Draw(p3_img).text((60, 150), "Display P3 Wide Gamut", fill=(255, 255, 255), font=load_font(36))
    p3_img.save(d / "05_icc_display_p3.png", icc_profile=p3_icc)

    # Adobe RGB (1998) ICC profile (D50 adapted primaries)
    adobe_icc = build_icc_v2_rgb(
        "Adobe RGB (1998)",
        (0.60974, 0.31111, 0.01947),
        (0.20528, 0.62567, 0.06087),
        (0.14919, 0.06322, 0.74457),
        gamma=2.2,
    )
    adobe_img = Image.new("RGB", (640, 360), (45, 210, 75))
    ImageDraw.Draw(adobe_img).text((60, 150), "Adobe RGB (1998)", fill=(20, 20, 20), font=load_font(36))
    adobe_img.save(d / "06_icc_adobe_rgb.jpg", quality=95, icc_profile=adobe_icc)

    # 16-bit PNG & TIFF smooth gradient
    g16 = Image.new("I;16", (1024, 256))
    px16 = g16.load()
    for y in range(256):
        for x in range(1024):
            px16[x, y] = int(x * 65535 / 1023)
    g16.save(d / "07_16bit_gradient.png")
    g16.save(d / "08_16bit_gradient.tiff")

    # Feathered white glow on transparent black (0, 0, 0, 0) — exposes straight-alpha dark halo bug!
    # Make it 3000x3000 so ViewRS hits the 2048px proxy SIMD downsampler!
    aw, ah = 3000, 3000
    alpha_img = Image.new("RGBA", (aw, ah), (0, 0, 0, 0))
    ad = ImageDraw.Draw(alpha_img)
    for r in range(1200, 200, -10):
        a = int(255 * ((1200 - r) / 1000.0) ** 1.6)
        ad.ellipse([aw // 2 - r, ah // 2 - r, aw // 2 + r, ah // 2 + r], fill=(255, 255, 255, a))
    ad.ellipse([aw // 2 - 200, ah // 2 - 200, aw // 2 + 200, ah // 2 + 200], fill=(255, 255, 255, 255))
    alpha_img.save(d / "09_alpha_feathered_3000px.png")
    alpha_img.save(d / "10_alpha_feathered_3000px.webp", quality=90)

    Image.new("RGBA", (512, 512), (0, 0, 0, 0)).save(d / "11_alpha_pure_transparent.png")


def generate_03_formats():
    d = ROOT / "03_格式兼容性"
    d.mkdir(parents=True, exist_ok=True)
    print("[03] Generating animated GIF/APNG/WebP, multi-size ICO, multi-page TIFF, SVG/SVGZ, BMP/TGA/PPM...")

    # Animated GIF with transparent disposal & 0ms delay
    gif_frames = []
    for i in range(6):
        fr = Image.new("RGBA", (320, 240), (0, 0, 0, 0))
        dr = ImageDraw.Draw(fr)
        dr.ellipse([30 + i * 40, 60, 110 + i * 40, 140], fill=(60 + i * 30, 180, 255 - i * 25, 255))
        dr.text((16, 16), f"GIF 0ms Frame {i + 1}/6", fill=(255, 255, 255, 255), font=load_font(20))
        gif_frames.append(fr)
    gif_frames[0].save(
        d / "01_anim_gif_0ms_disposal.gif",
        save_all=True,
        append_images=gif_frames[1:],
        duration=0,
        loop=0,
        disposal=2,
    )

    # Animated APNG
    apng_frames = []
    for i in range(6):
        fr = Image.new("RGBA", (320, 240), (24, 28, 38, 255))
        dr = ImageDraw.Draw(fr)
        dr.rounded_rectangle([30 + i * 38, 70, 120 + i * 38, 160], radius=16, fill=(255, 110 + i * 20, 80, 255))
        dr.text((16, 16), f"APNG Frame {i + 1}/6", fill=(240, 245, 255, 255), font=load_font(20))
        apng_frames.append(fr)
    apng_frames[0].save(
        d / "02_anim_apng.png",
        save_all=True,
        append_images=apng_frames[1:],
        duration=120,
        loop=0,
    )

    # Animated WebP
    apng_frames[0].save(
        d / "03_anim_webp.webp",
        save_all=True,
        append_images=apng_frames[1:],
        duration=120,
        loop=0,
    )

    # Multi-size ICO (16=RED, 32=GREEN, 48=YELLOW, 256=BLUE "256")
    # Build raw ICO with 16x16 FIRST and 256x256 LAST so buggy decoders pick 16x16 red!
    ico_entries = []
    for sz, col, label in [
        (16, (220, 40, 40, 255), ""),
        (32, (40, 190, 80, 255), "32"),
        (48, (230, 190, 40, 255), "48"),
        (256, (45, 130, 245, 255), "256"),
    ]:
        im = Image.new("RGBA", (sz, sz), col)
        if label:
            dr = ImageDraw.Draw(im)
            dr.text((sz // 6, sz // 3), label, fill=(255, 255, 255, 255), font=load_font(max(10, sz // 3)))
        buf = io.BytesIO()
        im.save(buf, format="PNG")
        ico_entries.append((sz, buf.getvalue()))
    header = struct.pack("<HHH", 0, 1, len(ico_entries))
    offset = 6 + 16 * len(ico_entries)
    dir_bytes = bytearray()
    payloads = bytearray()
    for sz, png_data in ico_entries:
        b = 0 if sz >= 256 else sz
        dir_bytes += struct.pack("<BBBBHHII", b, b, 0, 0, 1, 32, len(png_data), offset)
        payloads += png_data
        offset += len(png_data)
    (d / "04_multi_size_must_be_256_blue.ico").write_bytes(header + bytes(dir_bytes) + bytes(payloads))

    # Multi-page TIFF
    pages = []
    for idx, col in enumerate([(50, 90, 160), (60, 150, 90), (160, 70, 90)]):
        p = Image.new("RGB", (640, 400), col)
        ImageDraw.Draw(p).text((80, 160), f"Multi-page TIFF Page {idx + 1}/3", fill=(255, 255, 255), font=load_font(34))
        pages.append(p)
    pages[0].save(d / "05_multi_page.tiff", save_all=True, append_images=pages[1:])

    # SVG & SVGZ
    svg_text = (
        '<svg xmlns="http://www.w3.org/2000/svg" width="800" height="450" viewBox="0 0 800 450">'
        '<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">'
        '<stop offset="0%" stop-color="#1e3c72"/><stop offset="100%" stop-color="#2a5298"/></linearGradient></defs>'
        '<rect width="800" height="450" fill="url(#g)" rx="24"/>'
        '<circle cx="200" cy="225" r="90" fill="#ff7b54" fill-opacity="0.85"/>'
        '<text x="330" y="240" fill="#ffffff" font-family="Segoe UI, sans-serif" font-size="42" font-weight="600">ViewRS SVG</text>'
        '</svg>'
    ).encode("utf-8")
    (d / "06_vector.svg").write_bytes(svg_text)
    (d / "07_vector.svgz").write_bytes(gzip.compress(svg_text))

    # BMP / TGA / PPM
    base = Image.new("RGB", (480, 320), (40, 75, 115))
    ImageDraw.Draw(base).text((60, 130), "BMP / TGA / PPM", fill=(255, 255, 255), font=load_font(34))
    base.save(d / "08_sample.bmp")
    base.save(d / "09_sample.tga")
    base.save(d / "10_sample.ppm")

    (d / "README_MANUAL_SAMPLES.txt").write_text(
        "可手动拖入以下真机实拍样本补充测试：\n"
        "- 相机 RAW：Sony .ARW / Canon .CR2 .CR3 / Nikon .NEF / Fujifilm .RAF / Apple ProRAW .DNG\n"
        "- 现代封装：iPhone Grid .HEIC / 动态 .AVIF / 无损 .JXL / 含图层的 .PSD\n",
        encoding="utf-8",
    )


def generate_04_malformed():
    d = ROOT / "04_畸形损坏与后缀伪装"
    d.mkdir(parents=True, exist_ok=True)
    print("[04] Generating spoofed extensions, truncated/corrupt files, emoji & >260-char paths...")

    sample = Image.new("RGB", (512, 320), (36, 128, 168))
    ImageDraw.Draw(sample).text((40, 130), "Magic Bytes Test OK", fill=(255, 255, 255), font=load_font(32))

    # Spoofed extensions
    buf = io.BytesIO()
    sample.save(buf, format="WEBP", quality=90)
    (d / "01_spoof_webp_as.jpg").write_bytes(buf.getvalue())

    buf = io.BytesIO()
    sample.save(buf, format="PNG")
    png_bytes = buf.getvalue()
    (d / "02_spoof_png_as.jpg").write_bytes(png_bytes)
    (d / "05_spoof_png_as.jxl").write_bytes(png_bytes)

    buf = io.BytesIO()
    sample.save(buf, format="GIF")
    (d / "03_spoof_gif_as.png").write_bytes(buf.getvalue())

    buf = io.BytesIO()
    sample.save(buf, format="BMP")
    (d / "04_spoof_bmp_as.webp").write_bytes(buf.getvalue())

    # Truncated JPEG & PNG
    buf = io.BytesIO()
    sample.save(buf, format="JPEG", quality=92)
    jpg_bytes = buf.getvalue()
    (d / "06_truncated_40pct.jpg").write_bytes(jpg_bytes[: len(jpg_bytes) * 4 // 10])
    (d / "07_truncated_40pct.png").write_bytes(png_bytes[: len(png_bytes) * 4 // 10])

    # 0-byte & fake text
    (d / "08_empty_0byte.jpg").write_bytes(b"")
    (d / "09_empty_0byte.png").write_bytes(b"")
    (d / "10_fake_text_as.png").write_text("This is plain text disguised as a PNG.", encoding="utf-8")

    # Valid JPEG with deliberately mangled APP1 EXIF segment
    corrupt_exif = b"\xff\xd8\xff\xe1\x00\x16Exif\x00\x00II*\x00\xff\xff\xff\xff\xde\xad\xbe\xef" + jpg_bytes[2:]
    (d / "11_corrupt_exif.jpg").write_bytes(corrupt_exif)

    # Weird Unicode / Emoji / punctuation filename
    (d / "12_特殊字符 🚀 日本語 한국어 #1 %20 [test] 'quote'.png").write_bytes(png_bytes)

    # Deep path > 260 chars (using \\?\ prefix on Windows if needed)
    deep = d / ("a" * 55) / ("b" * 55) / ("c" * 55) / ("d" * 55)
    deep_str = "\\\\?\\" + str(deep) if os.name == "nt" else str(deep)
    os.makedirs(deep_str, exist_ok=True)
    deep_file = os.path.join(deep_str, "long_path_over_260_chars_viewrs_test.png")
    with open(deep_file, "wb") as f:
        f.write(png_bytes)


def generate_05_ocr():
    d = ROOT / "05_OCR专项校验"
    d.mkdir(parents=True, exist_ok=True)
    print("[05] Generating OCR dark-code, light-doc, EXIF-rotated text, and no-text scenery...")

    # Dark mode CN/EN code screenshot
    dark = Image.new("RGB", (1280, 720), (24, 26, 31))
    dd = ImageDraw.Draw(dark)
    font = load_font(26)
    lines = [
        "// ViewRS OCR 深色代码识别校验",
        "pub fn decode_file(path: &Path) -> Result<DecodedImage, DecodeError> {",
        "    let bytes = read_file_bounded(path, MAX_BYTES, \"Image\")?;",
        "    // 支持中英文混排、标点符号与缩进对齐验证 1234567890",
        "    decode_raster_bytes(&bytes, ext, Some(2048))",
        "}",
    ]
    for i, line in enumerate(lines):
        dd.text((48, 80 + i * 54), line, fill=(220, 228, 240), font=font)
    dark.save(d / "01_ocr_dark_code.png")

    # Light mode dense document
    light = Image.new("RGB", (1280, 720), (252, 252, 252))
    ld = ImageDraw.Draw(light)
    doc_lines = [
        "ViewRS 开源原生看图器 — OCR 文字识别与选区对齐测试页",
        "1. 零后台联网，调用系统原生 WinRT / Vision OCR 引擎，不捆绑百兆模型。",
        "2. 支持 43 种扩展名：JPG / PNG / WebP / AVIF / JXL / SVG / 24 种相机 RAW。",
        "3. High-DPI selection accuracy check: ABCDEFGHIJKLMNOPQRSTUVWXYZ 0123456789.",
        "4. 无边框贴图支持滚轮缩放窗口、Alt+滚轮调节透明度与自动置顶。",
    ]
    for i, line in enumerate(doc_lines):
        ld.text((48, 90 + i * 64), line, fill=(24, 24, 28), font=font)
    light.save(d / "02_ocr_light_doc.png")

    # EXIF-rotated text photos (Orientation 6 & 8)
    for ori in (6, 8):
        img = Image.new("RGB", (900, 600), (248, 248, 245))
        dr = ImageDraw.Draw(img)
        dr.text((60, 120), f"EXIF Orientation {ori} OCR Alignment", fill=(20, 25, 35), font=load_font(38))
        dr.text((60, 220), "旋转后的中文与英文选区必须精准贴合文字", fill=(30, 70, 140), font=load_font(32))
        dr.text((60, 320), "Line 3: 2027-01-02 ViewRS Native OCR", fill=(40, 40, 45), font=load_font(30))
        stored = img.transpose(Image.Transpose.ROTATE_90 if ori == 6 else Image.Transpose.ROTATE_270)
        exif = Image.Exif()
        exif[0x0112] = ori
        stored.save(d / f"03_ocr_exif_rot{ori}.jpg", quality=94, exif=exif.tobytes())

    # Pure scenic gradient with zero text
    sc = Image.new("RGB", (1280, 720))
    px = sc.load()
    for y in range(720):
        r = int(20 + 60 * y / 720)
        g = int(80 + 90 * y / 720)
        b = int(150 + 70 * (1 - y / 720))
        for x in range(1280):
            px[x, y] = (r, g, b)
    sc.save(d / "04_ocr_no_text_scenery.png")


def generate_06_stress(count: int = 220):
    d = ROOT / "06_连翻内存与显存压测"
    d.mkdir(parents=True, exist_ok=True)
    print(f"[06] Generating {count} unique 4K (3840x2160) mixed JPEG/WebP/PNG images...")

    font_huge = load_font(180)
    font_sub = load_font(56)
    # Build a 480x270 unique base and upscale fast with NEAREST/BILINEAR to 3840x2160 + crisp text
    for i in range(1, count + 1):
        # Mix 75% JPEG, 15% WebP, 10% PNG (realistic photo + screenshot mix)
        if i % 10 == 0:
            ext = "png"
        elif i % 7 == 0:
            ext = "webp"
        else:
            ext = "jpg"
        out_path = d / f"stress_4k_{i:03d}.{ext}"
        if out_path.exists():
            continue

        hue_r = (35 + (i * 37) % 180)
        hue_g = (40 + (i * 73) % 170)
        hue_b = (50 + (i * 113) % 175)
        small = Image.new("RGB", (384, 216), (hue_r, hue_g, hue_b))
        sd = ImageDraw.Draw(small)
        sd.rectangle([0, 108, 384, 216], fill=(hue_b // 2, hue_r // 2, hue_g // 2))
        sd.ellipse([120, 30, 264, 186], fill=((hue_r + 60) % 255, (hue_g + 40) % 255, (hue_b + 80) % 255))
        img = small.resize((3840, 2160), Image.Resampling.BILINEAR)
        dr = ImageDraw.Draw(img)
        dr.text((1300, 860), f"4K #{i:03d}", fill=(255, 255, 255), font=font_huge)
        dr.text((1260, 1120), f"3840x2160 · {ext.upper()} · Memory Stress", fill=(235, 240, 250), font=font_sub)

        if ext == "jpg":
            img.save(out_path, quality=85)
        elif ext == "webp":
            img.save(out_path, quality=82)
        else:
            img.save(out_path, compress_level=1)
        if i % 50 == 0:
            print(f"    ... {i}/{count}")


def main():
    ROOT.mkdir(parents=True, exist_ok=True)
    generate_01_limits()
    generate_02_color_meta()
    generate_03_formats()
    generate_04_malformed()
    generate_05_ocr()
    generate_06_stress(220)
    print(f"Done! Hell Test Suite ready at: {ROOT}")


if __name__ == "__main__":
    main()
