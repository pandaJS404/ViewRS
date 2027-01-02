//! 轻量零依赖纯 Rust ICC v2/v4 RGB 色彩配置转 sRGB 转换器。
//!
//! 覆盖 Display P3、Adobe RGB (1998)、ProPhoto RGB、Apple RGB 及测试用通道互换等主流
//! RGB Matrix-TRC 配置文件；检测到标准 sRGB 配置时自动零开销跳过，对非 sRGB 图片在
//! 代理/显示尺寸缓冲上以查找表 + 3×3 矩阵在数毫秒内完成精准转换。

use std::sync::OnceLock;

/// PCS D50 XYZ → Linear sRGB (D65) 组合矩阵（Bradford D50→D65 × XYZ_D65→Linear sRGB）。
const D50_XYZ_TO_LIN_SRGB: [[f64; 3]; 3] = [
    [3.133_856_1, -1.616_866_7, -0.490_614_6],
    [-0.978_768_4, 1.916_141_5, 0.033_454_0],
    [0.071_945_3, -0.228_991_4, 1.405_242_7],
];

/// 预编译的 RGB ICC → sRGB8 查表变换器。
#[derive(Clone, Debug)]
pub struct RgbIccTransform {
    r_lut: [f32; 256],
    g_lut: [f32; 256],
    b_lut: [f32; 256],
    /// 行主序 3×3 矩阵（将源线性 RGB 转为线性 sRGB）。
    matrix: [f32; 9],
}

/// 允许解析的 ICC 配置文件最大字节数（4 MiB，正常 RGB Matrix-TRC 仅数百字节至数 KB）。
const MAX_ICC_BYTES: usize = 4 * 1024 * 1024;

impl RgbIccTransform {
    /// 解析嵌入式 ICC 配置文件字节流并构建到 sRGB 的快速变换器。
    ///
    /// - 非 RGB/XYZ Matrix-TRC 配置、畸形数据或已经等价于标准 sRGB 的配置返回 `None`（零开销跳过）。
    #[must_use]
    pub fn from_icc_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < 132 || data.len() > MAX_ICC_BYTES {
            return None;
        }
        // 校验 ICC 魔数 `acsp`、输入色彩空间 `RGB ` 与连接空间 `XYZ `。
        if &data[16..20] != b"RGB " || &data[20..24] != b"XYZ " || &data[36..40] != b"acsp" {
            return None;
        }
        let tag_count = u32::from_be_bytes([data[128], data[129], data[130], data[131]]) as usize;
        if tag_count == 0 || tag_count > 256 {
            return None;
        }
        let table_end = 132usize.checked_add(tag_count.checked_mul(12)?)?;
        if table_end > data.len() {
            return None;
        }

        let mut r_xyz = None;
        let mut g_xyz = None;
        let mut b_xyz = None;
        let mut r_trc = None;
        let mut g_trc = None;
        let mut b_trc = None;

        for i in 0..tag_count {
            let base = 132 + i * 12;
            let sig = &data[base..base + 4];
            let offset = u32::from_be_bytes([
                data[base + 4],
                data[base + 5],
                data[base + 6],
                data[base + 7],
            ]) as usize;
            let size = u32::from_be_bytes([
                data[base + 8],
                data[base + 9],
                data[base + 10],
                data[base + 11],
            ]) as usize;
            let end = offset.checked_add(size)?;
            if end > data.len() {
                continue;
            }
            let slice = &data[offset..end];
            match sig {
                b"rXYZ" => r_xyz = parse_xyz_tag(slice),
                b"gXYZ" => g_xyz = parse_xyz_tag(slice),
                b"bXYZ" => b_xyz = parse_xyz_tag(slice),
                b"rTRC" => r_trc = parse_trc_lut(slice),
                b"gTRC" => g_trc = parse_trc_lut(slice),
                b"bTRC" => b_trc = parse_trc_lut(slice),
                _ => {}
            }
        }

        let r_xyz = r_xyz?;
        let g_xyz = g_xyz?;
        let b_xyz = b_xyz?;
        let r_lut = r_trc?;
        let g_lut = g_trc?;
        let b_lut = b_trc?;

        // 组合矩阵：M_total = D50_XYZ_TO_LIN_SRGB × [rXYZ | gXYZ | bXYZ]
        let src_cols = [r_xyz, g_xyz, b_xyz];
        let mut m = [0.0_f64; 9];
        for row in 0..3 {
            for col in 0..3 {
                m[row * 3 + col] = D50_XYZ_TO_LIN_SRGB[row][0] * src_cols[col][0]
                    + D50_XYZ_TO_LIN_SRGB[row][1] * src_cols[col][1]
                    + D50_XYZ_TO_LIN_SRGB[row][2] * src_cols[col][2];
            }
        }
        if m.iter().any(|v| !v.is_finite()) {
            return None;
        }

        // 若色域矩阵与 TRC 曲线均已等价于标准 sRGB，直接返回 `None` 走零开销快路径。
        let identity = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let matrix_is_srgb = m
            .iter()
            .zip(identity.iter())
            .all(|(a, b)| (a - b).abs() < 0.008);
        if matrix_is_srgb && is_srgb_trc(&r_lut) && is_srgb_trc(&g_lut) && is_srgb_trc(&b_lut) {
            return None;
        }

        let mut matrix = [0.0_f32; 9];
        for (dst, &src) in matrix.iter_mut().zip(m.iter()) {
            *dst = src as f32;
        }
        Some(Self {
            r_lut,
            g_lut,
            b_lut,
            matrix,
        })
    }

    /// 原地转换 RGB8 缓冲区至 sRGB8。
    pub fn apply_rgb_inplace(&self, rgb: &mut [u8]) {
        let enc = linear_to_srgb_lut();
        let m = &self.matrix;
        for px in rgb.as_chunks_mut::<3>().0 {
            let lr = self.r_lut[px[0] as usize];
            let lg = self.g_lut[px[1] as usize];
            let lb = self.b_lut[px[2] as usize];
            let sr = (m[0] * lr + m[1] * lg + m[2] * lb).clamp(0.0, 1.0);
            let sg = (m[3] * lr + m[4] * lg + m[5] * lb).clamp(0.0, 1.0);
            let sb = (m[6] * lr + m[7] * lg + m[8] * lb).clamp(0.0, 1.0);
            px[0] = enc[((sr * 4095.0 + 0.5) as usize).min(4095)];
            px[1] = enc[((sg * 4095.0 + 0.5) as usize).min(4095)];
            px[2] = enc[((sb * 4095.0 + 0.5) as usize).min(4095)];
        }
    }

    /// 原地转换直通 RGBA8 缓冲区至 sRGB8（保持 Alpha 通道不变）。
    pub fn apply_rgba_inplace(&self, rgba: &mut [u8]) {
        let enc = linear_to_srgb_lut();
        let m = &self.matrix;
        for px in rgba.as_chunks_mut::<4>().0 {
            if px[3] == 0 {
                continue;
            }
            let lr = self.r_lut[px[0] as usize];
            let lg = self.g_lut[px[1] as usize];
            let lb = self.b_lut[px[2] as usize];
            let sr = (m[0] * lr + m[1] * lg + m[2] * lb).clamp(0.0, 1.0);
            let sg = (m[3] * lr + m[4] * lg + m[5] * lb).clamp(0.0, 1.0);
            let sb = (m[6] * lr + m[7] * lg + m[8] * lb).clamp(0.0, 1.0);
            px[0] = enc[((sr * 4095.0 + 0.5) as usize).min(4095)];
            px[1] = enc[((sg * 4095.0 + 0.5) as usize).min(4095)];
            px[2] = enc[((sb * 4095.0 + 0.5) as usize).min(4095)];
        }
    }
}

fn read_s15fixed16(bytes: &[u8]) -> Option<f64> {
    if bytes.len() < 4 {
        return None;
    }
    Some(f64::from(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])) / 65536.0)
}

fn parse_xyz_tag(tag: &[u8]) -> Option<[f64; 3]> {
    if tag.len() < 20 || &tag[0..4] != b"XYZ " {
        return None;
    }
    let x = read_s15fixed16(&tag[8..12])?;
    let y = read_s15fixed16(&tag[12..16])?;
    let z = read_s15fixed16(&tag[16..20])?;
    Some([x, y, z])
}

fn parse_trc_lut(tag: &[u8]) -> Option<[f32; 256]> {
    if tag.len() < 12 {
        return None;
    }
    let mut lut = [0.0_f32; 256];
    match &tag[0..4] {
        b"curv" => {
            let count = u32::from_be_bytes([tag[8], tag[9], tag[10], tag[11]]) as usize;
            if count == 0 {
                for (i, slot) in lut.iter_mut().enumerate() {
                    *slot = i as f32 / 255.0;
                }
                return Some(lut);
            }
            if count == 1 {
                if tag.len() < 14 {
                    return None;
                }
                let gamma = f64::from(u16::from_be_bytes([tag[12], tag[13]])) / 256.0;
                for (i, slot) in lut.iter_mut().enumerate() {
                    let x = i as f64 / 255.0;
                    let y = x.powf(gamma);
                    if !y.is_finite() {
                        return None;
                    }
                    *slot = y.clamp(0.0, 1.0) as f32;
                }
                return Some(lut);
            }
            let needed = 12usize.checked_add(count.checked_mul(2)?)?;
            if needed > tag.len() || count > 65536 {
                return None;
            }
            let max_idx = (count - 1) as f64;
            for (i, slot) in lut.iter_mut().enumerate() {
                let pos = (i as f64 / 255.0) * max_idx;
                let lo = (pos.floor() as usize).min(count - 1);
                let hi = (lo + 1).min(count - 1);
                let frac = pos - lo as f64;
                let v0 =
                    f64::from(u16::from_be_bytes([tag[12 + lo * 2], tag[13 + lo * 2]])) / 65535.0;
                let v1 =
                    f64::from(u16::from_be_bytes([tag[12 + hi * 2], tag[13 + hi * 2]])) / 65535.0;
                *slot = (v0 + (v1 - v0) * frac).clamp(0.0, 1.0) as f32;
            }
            Some(lut)
        }
        b"para" => {
            let func_type = u16::from_be_bytes([tag[8], tag[9]]);
            let g = read_s15fixed16(tag.get(12..16)?)?;
            let a = if func_type >= 1 {
                read_s15fixed16(tag.get(16..20)?)?
            } else {
                1.0
            };
            let b = if func_type >= 1 {
                read_s15fixed16(tag.get(20..24)?)?
            } else {
                0.0
            };
            let c = if func_type >= 2 {
                read_s15fixed16(tag.get(24..28)?)?
            } else {
                0.0
            };
            let d = if func_type >= 3 {
                read_s15fixed16(tag.get(28..32)?)?
            } else {
                0.0
            };
            let e = if func_type >= 4 {
                read_s15fixed16(tag.get(32..36)?)?
            } else {
                0.0
            };
            let f = if func_type >= 4 {
                read_s15fixed16(tag.get(36..40)?)?
            } else {
                0.0
            };
            if func_type > 4 {
                return None;
            }
            for (i, slot) in lut.iter_mut().enumerate() {
                let x = i as f64 / 255.0;
                let y = match func_type {
                    0 => x.powf(g),
                    1 => {
                        let t = a * x + b;
                        if t > 0.0 { t.powf(g) } else { 0.0 }
                    }
                    2 => {
                        let t = a * x + b;
                        if t > 0.0 { t.powf(g) + c } else { c }
                    }
                    3 => {
                        if x >= d {
                            (a * x + b).max(0.0).powf(g)
                        } else {
                            c * x
                        }
                    }
                    4 => {
                        if x >= d {
                            (a * x + b).max(0.0).powf(g) + e
                        } else {
                            c * x + f
                        }
                    }
                    _ => x,
                };
                if !y.is_finite() {
                    return None;
                }
                *slot = y.clamp(0.0, 1.0) as f32;
            }
            Some(lut)
        }
        _ => None,
    }
}

fn srgb_eotf(x: f64) -> f64 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn is_srgb_trc(lut: &[f32; 256]) -> bool {
    for &idx in &[16usize, 64, 128, 192, 240] {
        let expected = srgb_eotf(idx as f64 / 255.0) as f32;
        if (lut[idx] - expected).abs() > 0.015 {
            return false;
        }
    }
    true
}

fn linear_to_srgb_lut() -> &'static [u8; 4096] {
    static LUT: OnceLock<[u8; 4096]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0u8; 4096];
        for (i, slot) in table.iter_mut().enumerate() {
            let lin = i as f64 / 4095.0;
            let srgb = if lin <= 0.003_130_8 {
                lin * 12.92
            } else {
                1.055 * lin.powf(1.0 / 2.4) - 0.055
            };
            *slot = (srgb * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        table
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_test_icc(r_xyz: [f64; 3], g_xyz: [f64; 3], b_xyz: [f64; 3], gamma: f64) -> Vec<u8> {
        let s15 = |v: f64| ((v * 65536.0).round() as i32).to_be_bytes();
        let xyz_tag = |xyz: [f64; 3]| {
            let mut v = Vec::with_capacity(20);
            v.extend_from_slice(b"XYZ \0\0\0\0");
            v.extend_from_slice(&s15(xyz[0]));
            v.extend_from_slice(&s15(xyz[1]));
            v.extend_from_slice(&s15(xyz[2]));
            v
        };
        let mut curv = Vec::with_capacity(16);
        curv.extend_from_slice(b"curv\0\0\0\0");
        curv.extend_from_slice(&1u32.to_be_bytes());
        curv.extend_from_slice(&((gamma * 256.0).round() as u16).to_be_bytes());
        curv.extend_from_slice(&[0, 0]);

        let tags: [(&[u8; 4], Vec<u8>); 6] = [
            (b"rXYZ", xyz_tag(r_xyz)),
            (b"gXYZ", xyz_tag(g_xyz)),
            (b"bXYZ", xyz_tag(b_xyz)),
            (b"rTRC", curv.clone()),
            (b"gTRC", curv.clone()),
            (b"bTRC", curv),
        ];

        let mut offset = 128 + 4 + tags.len() * 12;
        let mut table = Vec::new();
        table.extend_from_slice(&(tags.len() as u32).to_be_bytes());
        let mut body = Vec::new();
        for (sig, data) in tags {
            table.extend_from_slice(sig);
            table.extend_from_slice(&(offset as u32).to_be_bytes());
            table.extend_from_slice(&(data.len() as u32).to_be_bytes());
            body.extend_from_slice(&data);
            offset += data.len();
        }
        let mut header = vec![0u8; 128];
        let total = (128 + table.len() + body.len()) as u32;
        header[0..4].copy_from_slice(&total.to_be_bytes());
        header[16..20].copy_from_slice(b"RGB ");
        header[20..24].copy_from_slice(b"XYZ ");
        header[36..40].copy_from_slice(b"acsp");
        header.extend_from_slice(&table);
        header.extend_from_slice(&body);
        header
    }

    #[test]
    fn swapped_rb_icc_maps_blue_to_red() {
        let srgb_r = [0.43607, 0.22250, 0.01393];
        let srgb_g = [0.38506, 0.71688, 0.09710];
        let srgb_b = [0.14308, 0.06062, 0.71417];
        let icc = build_test_icc(srgb_b, srgb_g, srgb_r, 2.2);
        let transform = RgbIccTransform::from_icc_bytes(&icc).expect("swapped ICC should parse");

        let mut px = [20u8, 40, 235];
        transform.apply_rgb_inplace(&mut px);
        assert!(px[0] > 215, "expected red channel high, got {px:?}");
        assert!(px[2] < 45, "expected blue channel low, got {px:?}");
    }

    #[test]
    fn standard_srgb_icc_skips_as_identity() {
        let srgb_r = [0.43607, 0.22250, 0.01393];
        let srgb_g = [0.38506, 0.71688, 0.09710];
        let srgb_b = [0.14308, 0.06062, 0.71417];
        let icc = build_test_icc(srgb_r, srgb_g, srgb_b, 2.2);
        assert!(RgbIccTransform::from_icc_bytes(&icc).is_none());
    }

    #[test]
    fn malformed_icc_returns_none_safely() {
        assert!(RgbIccTransform::from_icc_bytes(&[]).is_none());
        assert!(RgbIccTransform::from_icc_bytes(&[0xff; 200]).is_none());
        // 超出 MAX_ICC_BYTES（4 MiB）直接拒收
        let oversized = vec![0u8; MAX_ICC_BYTES + 1];
        assert!(RgbIccTransform::from_icc_bytes(&oversized).is_none());
    }
}
