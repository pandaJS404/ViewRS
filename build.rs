//! Windows 构建脚本：自动将 `assets/icon.ico` 嵌入 `viewrs.exe`（任务栏 / Alt+Tab / 文件资源管理器）。
//!
//! macOS 与 Linux 构建时自动跳过，不引入任何额外编译依赖。

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(windows)]
    {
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
            res.set("FileDescription", "ViewRS Minimalist Image Viewer");
            if let Err(err) = res.compile() {
                println!("cargo:warning=嵌入 Windows 应用图标失败：{err}");
            }
        }
    }
}
