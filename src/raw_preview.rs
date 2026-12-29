//! 相机 RAW 文件内嵌 JPEG 预览图提取（零新增依赖、零 `unsafe`）。
//!
//! 绝大多数相机在 RAW 容器内同时写入一张或多张 JPEG 预览图：
//! Canon CR2 / CR3、Nikon NEF / NRW、Sony ARW、Ricoh / Leica / Apple DNG
//! 多为全尺寸预览；Fujifilm RAF 约 4416px、OM System ORF 约 3200px、
//! Panasonic RW2 约 1920px、Sony ARW（老机型）约 1616px，
//! 均远高于 EXIF 小缩略图，足够日常浏览、幻灯片与 100% 放大查看。
//!
//! 本模块不做去马赛克（demosaic）：只定位容器内最大的一张内嵌 JPEG，
//! 交给既有 JPEG 解码管线（含 DCT 缩解、EXIF 方向纠偏与显示代理）。
//! 这样既保持 ViewRS 轻量、秒开的定位，也避免引入 LibRaw 等重型依赖。
//!
//! 定位策略：扫描全部 `FF D8 FF` 起始标记，逐个按 JPEG 段结构严格校验
//! （段长度、SOF 尺寸、SOS 熵数据至 EOI），再按像素面积从大到小排序。
//! 必须排除无损 JPEG（SOF3 等）：CR2 / DNG 的原始传感器数据本身就是
//! 无损 JPEG 流，面积甚至可能大于预览图，误选将解出花屏或直接失败。

/// 受支持的相机 RAW 扩展名（小写，不含前导点）。
///
/// 仅收录内嵌 JPEG 预览图为业界惯例的格式；个别老机型（如 Sony SRF）
/// 可能只有 640px 级缩略图，此时仍会显示该缩略图而非报错。
pub const RAW_EXTENSIONS: &[&str] = &[
    "cr2", // Canon
    "cr3", // Canon（ISO BMFF 容器）
    "crw", // Canon（CIFF 容器）
    "nef", // Nikon
    "nrw", // Nikon Coolpix
    "arw", // Sony
    "sr2", // Sony（早期）
    "srf", // Sony（早期）
    "dng", // Adobe DNG / Ricoh / Leica / Apple ProRAW / DJI 等
    "raf", // Fujifilm
    "orf", // Olympus / OM System
    "rw2", // Panasonic
    "pef", // Pentax
    "srw", // Samsung
    "x3f", // Sigma
    "mrw", // Minolta / Konica Minolta
    "erf", // Epson
    "kdc", // Kodak
    "dcr", // Kodak
    "iiq", // Phase One
    "3fr", // Hasselblad
    "rwl", // Leica
    "gpr", // GoPro
    "raw", // 通用（Panasonic / Leica 等部分机型）
];

/// 判断扩展名字符串（不含前导点）是否为受支持的相机 RAW 格式（零堆分配）。
#[inline]
#[must_use]
pub fn is_raw_extension(ext: &str) -> bool {
    RAW_EXTENSIONS.iter().any(|&e| ext.eq_ignore_ascii_case(e))
}

/// 一张通过结构校验的内嵌 JPEG 预览图在容器字节流中的位置与尺寸。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmbeddedJpeg {
    /// 起始字节偏移（含 `FF D8` SOI 标记）。
    pub start: usize,
    /// 结束字节偏移（不含，位于 `FF D9` EOI 标记之后）。
    pub end: usize,
    /// 预览图宽度（像素，来自 SOF 段）。
    pub width: u32,
    /// 预览图高度（像素，来自 SOF 段）。
    pub height: u32,
}

impl EmbeddedJpeg {
    /// 预览图像素面积（排序主键）。
    #[must_use]
    pub fn area(&self) -> u64 {
        u64::from(self.width).saturating_mul(u64::from(self.height))
    }

    /// 预览图字节长度（同面积时的排序次键，体积大者通常画质更高）。
    #[must_use]
    pub fn byte_len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }
}

/// 扫描容器字节流，返回全部通过结构校验的内嵌 JPEG，
/// 按像素面积降序、同面积按字节长度降序排列（最大的一张在最前）。
///
/// 调用方应按顺序尝试解码：最大一张解码失败时回退到次大的一张
/// （例如全尺寸预览损坏时仍可显示 1620px 预览或 EXIF 缩略图）。
#[must_use]
pub fn find_embedded_jpegs(bytes: &[u8]) -> Vec<EmbeddedJpeg> {
    let mut found: Vec<EmbeddedJpeg> = Vec::new();
    let mut pos = 0usize;
    while let Some(start) = find_next_soi(bytes, pos) {
        if let Some(jpeg) = parse_jpeg_candidate(bytes, start) {
            found.push(jpeg);
        }
        // 跳过本次 SOI 继续扫描：预览图内部嵌套的 EXIF 缩略图
        // 与容器内的其余预览图都会被逐一发现，作为回退候选。
        pos = start + 2;
    }
    found.sort_unstable_by(|a, b| {
        b.area()
            .cmp(&a.area())
            .then_with(|| b.byte_len().cmp(&a.byte_len()))
    });
    found.dedup_by_key(|j| j.start);
    found
}

/// 按目标显示尺寸重排候选预览图的尝试顺序。
///
/// 缩略图等小尺寸目标（最长边 <= 512px）优先解码「足够大但最小」的一张
/// （如 1620px 预览或 640px 缩略图），避免为 160px 缩略图整张解码
/// 6720px 全尺寸预览；其余情况保持面积降序，优先最高画质。
#[must_use]
pub fn order_candidates_for_limit(
    mut candidates: Vec<EmbeddedJpeg>,
    limit: Option<u32>,
) -> Vec<EmbeddedJpeg> {
    let Some(limit) = limit.filter(|&l| l <= 512) else {
        return candidates;
    };
    let needed = limit.saturating_mul(2);
    candidates.sort_unstable_by(|a, b| {
        let a_fits = a.width.max(a.height) >= needed;
        let b_fits = b.width.max(b.height) >= needed;
        match (a_fits, b_fits) {
            // 都够大：面积小者优先，解码更快。
            (true, true) => a.area().cmp(&b.area()),
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            // 都不够大：面积大者优先，尽量清晰。
            (false, false) => b.area().cmp(&a.area()),
        }
    });
    candidates
}

/// 按 JPEG 段结构校验 `start` 处是否为一张完整的 DCT JPEG，
/// 成功时返回其尺寸与结束偏移（EOI 之后）。
///
/// 仅接受 SOF0（基线）/ SOF1（扩展顺序）/ SOF2（渐进）三种
/// 霍夫曼 DCT 帧；无损 JPEG（SOF3 等，RAW 原始数据常用）与
/// 算术编码帧一律拒绝，避免误选传感器数据流。
fn parse_jpeg_candidate(bytes: &[u8], start: usize) -> Option<EmbeddedJpeg> {
    if bytes.get(start..start + 2)? != [0xff, 0xd8] {
        return None;
    }
    let mut i = start + 2;
    let mut dims: Option<(u32, u32)> = None;
    let mut saw_sos = false;

    loop {
        // 段标记：0xFF 前缀（可带填充 0xFF）+ 非零标记字节。
        if *bytes.get(i)? != 0xff {
            return None;
        }
        let mut marker = *bytes.get(i + 1)?;
        while marker == 0xff {
            i += 1;
            marker = *bytes.get(i + 1)?;
        }
        if marker == 0x00 {
            return None;
        }
        match marker {
            // EOI：必须已见过 SOF 与 SOS 才算完整图片。
            0xd9 => {
                let (width, height) = dims?;
                if !saw_sos || width < 8 || height < 8 {
                    return None;
                }
                return Some(EmbeddedJpeg {
                    start,
                    end: i + 2,
                    width,
                    height,
                });
            }
            // 无长度段的独立标记：TEM 与 RSTn（不应出现在 SOS 之外，
            // 但宽容跳过，避免个别相机写入的填充标记导致误拒）。
            0x01 | 0xd0..=0xd7 => {
                i += 2;
            }
            // 再次出现 SOI 说明结构损坏（嵌套图片的 SOI 只会出现在
            // APP1 EXIF 段内部，由段长度跳过，不会走到这里）。
            0xd8 => return None,
            _ => {
                let seg_len =
                    usize::from(u16::from_be_bytes([*bytes.get(i + 2)?, *bytes.get(i + 3)?]));
                if seg_len < 2 {
                    return None;
                }
                let seg_end = i.checked_add(2)?.checked_add(seg_len)?;
                if seg_end > bytes.len() {
                    return None;
                }
                match marker {
                    // SOF0 / SOF1 / SOF2：霍夫曼 DCT 帧，记录尺寸。
                    0xc0..=0xc2 => {
                        if seg_len < 7 {
                            return None;
                        }
                        let height =
                            u32::from(u16::from_be_bytes([*bytes.get(i + 5)?, *bytes.get(i + 6)?]));
                        let width =
                            u32::from(u16::from_be_bytes([*bytes.get(i + 7)?, *bytes.get(i + 8)?]));
                        if width == 0 || height == 0 {
                            return None;
                        }
                        dims = Some((width, height));
                    }
                    // 其余 SOF（无损 SOF3、差分帧、算术编码帧）：
                    // 这是 RAW 原始数据流而非预览图，直接拒绝。
                    0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => return None,
                    // SOS：段后为熵编码数据，扫描至 EOI 或下一段标记。
                    0xda => {
                        dims?;
                        saw_sos = true;
                        i = scan_entropy_data(bytes, seg_end)?;
                        continue;
                    }
                    _ => {}
                }
                i = seg_end;
            }
        }
    }
}

/// 扫描 SOS 后的熵编码数据，返回下一个段标记（`0xFF`）的偏移。
///
/// 熵数据中 `FF 00` 为填充字节、`FF D0..=D7` 为重启标记，均跳过；
/// `FF D9`（EOI）与渐进 JPEG 的后续段标记（DHT / DQT / SOS 等）
/// 则交回段解析循环处理。
fn scan_entropy_data(bytes: &[u8], mut i: usize) -> Option<usize> {
    while i + 1 < bytes.len() {
        let ff = find_next_ff(bytes, i)?;
        if ff + 1 >= bytes.len() {
            return None;
        }
        match bytes[ff + 1] {
            0x00 | 0xd0..=0xd7 => i = ff + 2,
            // 填充 0xFF：真正的标记字节在后面，交回段解析。
            _ => return Some(ff),
        }
    }
    None
}

/// 从 `pos` 起定位下一个 JPEG SOI 起始标记 `FF D8 FF`。
fn find_next_soi(bytes: &[u8], mut pos: usize) -> Option<usize> {
    while pos + 3 <= bytes.len() {
        let ff = find_next_ff(bytes, pos)?;
        if ff + 3 > bytes.len() {
            return None;
        }
        if bytes[ff + 1] == 0xd8 && bytes[ff + 2] == 0xff {
            return Some(ff);
        }
        pos = ff + 1;
    }
    None
}

/// 从 `pos` 起定位下一个 `0xFF` 字节（SWAR 8 字节并行扫描，
/// 整文件扫描 30~80 MiB RAW 时避免逐字节循环拖慢打开速度）。
fn find_next_ff(bytes: &[u8], mut pos: usize) -> Option<usize> {
    while pos + 8 <= bytes.len() {
        let word = u64::from_le_bytes(bytes[pos..pos + 8].try_into().ok()?);
        // 查找等于 0xFF 的字节：异或后目标字节变为 0x00，再用经典
        // haszero 位技巧一次性标出全部零字节位置。
        let xored = word ^ 0xffff_ffff_ffff_ffff;
        let mut mask = xored.wrapping_sub(0x0101_0101_0101_0101) & !xored & 0x8080_8080_8080_8080;
        while mask != 0 {
            let byte_idx = (mask.trailing_zeros() / 8) as usize;
            if bytes[pos + byte_idx] == 0xff {
                return Some(pos + byte_idx);
            }
            mask &= mask - 1;
        }
        pos += 8;
    }
    bytes[pos..]
        .iter()
        .position(|&b| b == 0xff)
        .map(|rel| pos + rel)
}

/// 读取 TIFF 类 RAW 容器（CR2 / NEF / ARW / DNG / ORF / RW2 / PEF 等）
/// IFD0 中的 EXIF Orientation（`0x0112`），无此标签时返回 `None`。
///
/// 内嵌预览图通常按传感器原始方向存储、自身不带 EXIF 方向标签，
/// 必须靠容器 IFD0 的方向值纠偏；CR3 则在 `CMT1` 盒内嵌 TIFF 头，
/// 此处一并探测。RAF 等非 TIFF 容器返回 `None`，由调用方改读
/// 预览图自身的 EXIF。
#[must_use]
pub fn container_orientation(bytes: &[u8]) -> Option<u16> {
    if let Some(orientation) = tiff_ifd0_orientation(bytes, 0) {
        return Some(orientation);
    }
    // Canon CR3（ISO BMFF）：moov > uuid > CMT1 盒内为标准 TIFF 头。
    // 盒结构为 [size: u32 BE][type: "CMT1"][TIFF 头...]，定位盒类型后
    // 对其后字节按 TIFF 解析；随机数据中出现 "CMT1" 的概率极低，
    // 且 TIFF 头校验会挡住误报。
    // CMT1 只在文件头部的 moov 盒内出现，扫描范围设上限防全文件误扫。
    let search_len = bytes.len().min(4 * 1024 * 1024);
    let mut pos = 0usize;
    while pos + 4 <= search_len {
        let rel = bytes[pos..search_len]
            .windows(4)
            .position(|w| w == b"CMT1")?;
        let tiff_start = pos + rel + 4;
        if let Some(orientation) = tiff_ifd0_orientation(bytes, tiff_start) {
            return Some(orientation);
        }
        pos = tiff_start;
    }
    None
}

/// 读取内嵌 JPEG 预览图自身 EXIF（APP1 `Exif\0\0` 后的 TIFF 头）
/// 中的 Orientation。RAF 等非 TIFF 容器的预览图多自带此标签，
/// 是容器方向缺失时的回退来源。
#[must_use]
pub fn preview_exif_orientation(jpeg_bytes: &[u8]) -> Option<u16> {
    // APP1 段位于 JPEG 头部，搜索范围设上限避免扫入熵数据误报。
    let search_len = jpeg_bytes.len().min(256 * 1024);
    let rel = jpeg_bytes[..search_len]
        .windows(6)
        .position(|w| w == b"Exif\0\0")?;
    tiff_ifd0_orientation(jpeg_bytes, rel + 6)
}

/// 解析 `bytes[base..]` 处的 TIFF 头与 IFD0，提取 Orientation 标签值。
///
/// 兼容标准 TIFF（`II*\0` / `MM\0*`）及 Olympus ORF（`IIRO` / `MMOR`）、
/// Panasonic RW2（`IIU\0`）的魔数变体，三者 IFD 结构一致。
fn tiff_ifd0_orientation(bytes: &[u8], base: usize) -> Option<u16> {
    let head = bytes.get(base..base + 8)?;
    let little_endian = match &head[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let magic = read_u16(&head[2..4], little_endian)?;
    // 42 = 标准 TIFF；0x4F52 ("RO") / 0x4F4D ("OM") = ORF；0x0055 = RW2。
    if !matches!(magic, 42 | 0x4f52 | 0x4f4d | 0x0055) {
        return None;
    }
    let ifd_offset = usize::try_from(read_u32(&head[4..8], little_endian)?).ok()?;
    if ifd_offset == 0 {
        return None;
    }
    let ifd = base.checked_add(ifd_offset)?;
    let entry_count = usize::from(read_u16(bytes.get(ifd..ifd + 2)?, little_endian)?);
    if entry_count == 0 || entry_count > 512 {
        return None;
    }
    for n in 0..entry_count {
        let entry = ifd.checked_add(2)?.checked_add(n.checked_mul(12)?)?;
        let entry = bytes.get(entry..entry + 12)?;
        let tag = read_u16(&entry[0..2], little_endian)?;
        if tag != 0x0112 {
            continue;
        }
        let field_type = read_u16(&entry[2..4], little_endian)?;
        let count = read_u32(&entry[4..8], little_endian)?;
        // Orientation 为 SHORT 类型、数量 1，值内联在值字段前 2 字节。
        if field_type != 3 || count != 1 {
            return None;
        }
        let orientation = read_u16(&entry[8..10], little_endian)?;
        return (1..=8).contains(&orientation).then_some(orientation);
    }
    None
}

fn read_u16(bytes: &[u8], little_endian: bool) -> Option<u16> {
    let arr: [u8; 2] = bytes.get(0..2)?.try_into().ok()?;
    Some(if little_endian {
        u16::from_le_bytes(arr)
    } else {
        u16::from_be_bytes(arr)
    })
}

fn read_u32(bytes: &[u8], little_endian: bool) -> Option<u32> {
    let arr: [u8; 4] = bytes.get(0..4)?.try_into().ok()?;
    Some(if little_endian {
        u32::from_le_bytes(arr)
    } else {
        u32::from_be_bytes(arr)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 构造一张结构完整、熵数据含填充与重启标记的合成 JPEG。
    fn synthetic_jpeg(width: u16, height: u16, sof_marker: u8) -> Vec<u8> {
        let mut jpg = vec![0xff, 0xd8];
        // APP0 JFIF
        jpg.extend_from_slice(&[0xff, 0xe0, 0x00, 0x10]);
        jpg.extend_from_slice(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
        // SOF
        jpg.extend_from_slice(&[0xff, sof_marker, 0x00, 0x11, 0x08]);
        jpg.extend_from_slice(&height.to_be_bytes());
        jpg.extend_from_slice(&width.to_be_bytes());
        jpg.extend_from_slice(&[0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01]);
        // SOS
        jpg.extend_from_slice(&[
            0xff, 0xda, 0x00, 0x0c, 0x03, 0x01, 0x00, 0x02, 0x11, 0x03, 0x11, 0x00, 0x3f, 0x00,
        ]);
        // 熵数据：含 FF00 填充与 FFD0 重启标记
        jpg.extend_from_slice(&[0x12, 0x34, 0xff, 0x00, 0x56, 0xff, 0xd0, 0x78, 0x9a]);
        // EOI
        jpg.extend_from_slice(&[0xff, 0xd9]);
        jpg
    }

    #[test]
    fn finds_largest_embedded_jpeg_among_previews_and_thumbnail() {
        let thumb = synthetic_jpeg(160, 120, 0xc0);
        let preview = synthetic_jpeg(6720, 4480, 0xc0);
        let mid = synthetic_jpeg(1620, 1080, 0xc2);
        let mut raw = vec![0xaa; 1024];
        raw.extend_from_slice(&thumb);
        raw.extend_from_slice(&[0xbb; 4096]);
        let preview_start = raw.len();
        raw.extend_from_slice(&preview);
        raw.extend_from_slice(&mid);

        let found = find_embedded_jpegs(&raw);
        assert_eq!(found.len(), 3);
        assert_eq!((found[0].width, found[0].height), (6720, 4480));
        assert_eq!(found[0].start, preview_start);
        assert_eq!(&raw[found[0].start..found[0].end], preview.as_slice());
        assert_eq!((found[1].width, found[1].height), (1620, 1080));
        assert_eq!((found[2].width, found[2].height), (160, 120));
    }

    #[test]
    fn rejects_lossless_jpeg_raw_sensor_data() {
        // CR2 / DNG 原始数据为无损 JPEG（SOF3），面积再大也不能选。
        let lossless = synthetic_jpeg(8192, 5464, 0xc3);
        let preview = synthetic_jpeg(1920, 1440, 0xc0);
        let mut raw = lossless;
        raw.extend_from_slice(&preview);

        let found = find_embedded_jpegs(&raw);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].width, found[0].height), (1920, 1440));
    }

    #[test]
    fn rejects_truncated_and_random_candidates() {
        let mut truncated = synthetic_jpeg(4000, 3000, 0xc0);
        truncated.truncate(truncated.len() - 4); // 去掉 EOI 与部分熵数据
        let mut raw = vec![0xff, 0xd8, 0xff, 0xe0, 0xff, 0xff]; // 段长度越界
        raw.extend_from_slice(&truncated);
        raw.extend_from_slice(&[0xff, 0xd8, 0xff, 0xd9]); // 无 SOF/SOS
        assert!(find_embedded_jpegs(&raw).is_empty());
    }

    #[test]
    fn reads_tiff_ifd0_orientation_little_and_big_endian() {
        // 小端 TIFF：IFD0 在偏移 8，含 Orientation=6 一项。
        let mut le = Vec::new();
        le.extend_from_slice(b"II*\0");
        le.extend_from_slice(&8u32.to_le_bytes());
        le.extend_from_slice(&1u16.to_le_bytes());
        le.extend_from_slice(&0x0112u16.to_le_bytes());
        le.extend_from_slice(&3u16.to_le_bytes());
        le.extend_from_slice(&1u32.to_le_bytes());
        le.extend_from_slice(&6u16.to_le_bytes());
        le.extend_from_slice(&[0, 0]);
        le.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(container_orientation(&le), Some(6));

        // 大端 ORF 魔数变体（MMOR），Orientation=8。
        let mut be = Vec::new();
        be.extend_from_slice(b"MMOR");
        be.extend_from_slice(&8u32.to_be_bytes());
        be.extend_from_slice(&1u16.to_be_bytes());
        be.extend_from_slice(&0x0112u16.to_be_bytes());
        be.extend_from_slice(&3u16.to_be_bytes());
        be.extend_from_slice(&1u32.to_be_bytes());
        be.extend_from_slice(&8u16.to_be_bytes());
        be.extend_from_slice(&[0, 0]);
        be.extend_from_slice(&0u32.to_be_bytes());
        assert_eq!(container_orientation(&be), Some(8));
    }

    #[test]
    fn reads_cr3_cmt1_orientation() {
        let mut cr3 = Vec::new();
        cr3.extend_from_slice(&[0, 0, 0, 0x18]);
        cr3.extend_from_slice(b"ftypcrx ");
        cr3.extend_from_slice(&[0u8; 64]);
        cr3.extend_from_slice(b"CMT1");
        cr3.extend_from_slice(b"II*\0");
        cr3.extend_from_slice(&8u32.to_le_bytes());
        cr3.extend_from_slice(&1u16.to_le_bytes());
        cr3.extend_from_slice(&0x0112u16.to_le_bytes());
        cr3.extend_from_slice(&3u16.to_le_bytes());
        cr3.extend_from_slice(&1u32.to_le_bytes());
        cr3.extend_from_slice(&3u16.to_le_bytes());
        cr3.extend_from_slice(&[0, 0]);
        cr3.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(container_orientation(&cr3), Some(3));
    }

    #[test]
    fn raw_extension_matching_is_case_insensitive() {
        assert!(is_raw_extension("CR3"));
        assert!(is_raw_extension("nef"));
        assert!(is_raw_extension("Dng"));
        assert!(!is_raw_extension("jpg"));
        assert!(!is_raw_extension(""));
    }
}
