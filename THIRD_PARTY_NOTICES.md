# 第三方开源组件与参考项目声明

ViewRS 自身源码使用 **MIT License**（见根目录 `LICENSE`）。  
**本声明不改变任何上游依赖或参考项目的原始开源协议**，各依赖库仍完全受其各自许可证约束。

## 直接 Rust 依赖

| Crate | 用途 | 许可证 | 项目地址 |
| --- | --- | --- | --- |
| `gpui` / `gpui_platform` | GPU 加速跨平台 UI 框架与系统后端 | Apache-2.0 | <https://github.com/zed-industries/gpui> |
| `rfd` | 跨平台原生文件选择对话框 | MIT | <https://github.com/PolyMeilex/rfd> |
| `image` | 主流光栅图片格式解码 | MIT / Apache-2.0 | <https://github.com/image-rs/image> |
| `fast_image_resize` | SIMD（AVX2 / SSE4.1 / NEON）高速图像与缩略图缩放 | MIT / Apache-2.0 | <https://github.com/Cykooz/fast_image_resize> |
| `kamadak-exif` | EXIF / GPS 元数据解析 | BSD-2-Clause | <https://github.com/kamadak/exif-rs> |
| `flate2` | 解压 PNG `zTXt` 与压缩 `iTXt` AI 元数据块 | MIT / Apache-2.0 | <https://github.com/rust-lang/flate2-rs> |
| `arboard` | 跨平台剪贴板图片写入 | MIT / Apache-2.0 | <https://github.com/1Password/arboard> |
| `trash` | 跨平台移入回收站 / 废纸篓 | MIT | <https://github.com/Byron/trash-rs> |
| `smallvec` | 栈优化小数组（用于 GPUI `RenderImage`） | MIT / Apache-2.0 | <https://github.com/servo/rust-smallvec> |
| `thiserror` | 错误类型派生宏 | MIT / Apache-2.0 | <https://github.com/dtolnay/thiserror> |
| `log` / `env_logger` | 日志接口与实现 | MIT / Apache-2.0 | <https://github.com/rust-lang/log> |
| `resvg`（默认启用 feature `svg`） | SVG / SVGZ 矢量图光栅化 | MPL-2.0 | <https://github.com/linebender/resvg> |
| `jxl-oxide`（默认启用 feature `jxl`） | JPEG XL (`.jxl`) 解码 | MIT / Apache-2.0 | <https://github.com/tirr-c/jxl-oxide> |
| `heifer`（可选 feature `heic`，默认关闭） | HEIC / HEIF 静态图解码 | MIT / Apache-2.0 | <https://github.com/HarpeLm/Heifer> |
| `winresource`（Windows 构建依赖） | 嵌入 `.exe` 图标与版本资源 | MIT | <https://github.com/BenjaminRi/winresource> |

## 架构参考项目（Clean-Room 独立实现）

ViewRS 采用 clean-room 方式参考以下项目的公开设计与架构思路，**未复制其源码，亦未引入任何 GPL 资源文件**：

- **`zed-industries/gpui`** — Apache-2.0  
  参考其 `gpui` + `gpui_platform` 独立仓库快速入门与图片渲染模型。
- **`ggand0/viewskater`** — MIT / Apache-2.0  
  参考其后台预加载、有上限内存缓存策略，以及以鼠标光标为中心的缩放与平移数学模型。
- **`woelper/oculante`** — MIT（主体）  
  参考其多格式解码管线抽象与极简快捷键设计。**本项目明确未引入 `res/LUT` 或任何 GPL 协议文件。**

## Embedded SVG Icons (`assets/icons/`)

- **Lucide-spec 24×24 wireframe SVG icons** (MIT License style, consistent with [morphicons.com](https://www.morphicons.com/)): 25 monochrome icons embedded directly via `include_bytes!` in `src/assets.rs` (`gpui::AssetSource`).
