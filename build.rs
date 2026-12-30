//! Windows 构建脚本：自动将 `assets/icon.ico` 嵌入 `viewrs.exe`（任务栏 / Alt+Tab / 文件资源管理器）。
//!
//! macOS 与 Linux 构建时自动跳过，不引入任何额外编译依赖。

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(windows)]
    {
        let doc_icons: &[(&str, u16)] = &[
            ("assets/icons/windows/doc-jpg.ico", 101),
            ("assets/icons/windows/doc-png.ico", 102),
            ("assets/icons/windows/doc-webp.ico", 103),
            ("assets/icons/windows/doc-gif.ico", 104),
            ("assets/icons/windows/doc-svg.ico", 105),
            ("assets/icons/windows/doc-jxl.ico", 106),
            ("assets/icons/windows/doc-avif.ico", 107),
            ("assets/icons/windows/doc-tiff.ico", 108),
        ];
        for (path, _) in doc_icons {
            println!("cargo:rerun-if-changed={path}");
        }

        let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
        if target_os == "windows" {
            let icon_path = std::path::Path::new("assets/icon.ico");
            if !icon_path.is_file() {
                println!(
                    "cargo:warning=未找到应用图标 {}，跳过 Windows exe 图标嵌入",
                    icon_path.display()
                );
                return;
            }
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "ViewRS");
            res.set("FileDescription", "ViewRS Image Viewer");

            // 追加 8 个双层格式文档图标（固定资源 ID 101–108），保留原有主图标与版本信息。
            let mut extra_rc = String::new();
            for (path, id) in doc_icons {
                if std::path::Path::new(path).is_file() {
                    let abs = std::fs::canonicalize(path)
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|_| (*path).to_owned());
                    let escaped = abs.trim_start_matches(r"\\?\").replace('\\', "\\\\");
                    extra_rc.push_str(&format!("{id} ICON \"{escaped}\"\n"));
                }
            }
            if !extra_rc.is_empty() {
                res.append_rc_content(&extra_rc);
            }

            if let Err(err) = res.compile() {
                println!("cargo:warning=嵌入 Windows 应用图标失败：{err}");
            }
        }
    }
}
