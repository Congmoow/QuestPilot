use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let src_icon = manifest_dir.join("icons").join("icon.ico");
    println!("cargo:rerun-if-changed={}", src_icon.display());

    // 当项目路径包含非 ASCII 字符（如中文目录）且使用 MinGW windres 时，
    // 先将 icon.ico 复制到 OUT_DIR 以便 windres 稳定读取并完整嵌入图标资源。
    let mut windows_attrs = tauri_build::WindowsAttributes::new();
    if let Ok(out_dir) = std::env::var("OUT_DIR") {
        let staged_icon = PathBuf::from(out_dir).join("icon.ico");
        if src_icon.exists() && std::fs::copy(&src_icon, &staged_icon).is_ok() {
            windows_attrs = windows_attrs.window_icon_path(staged_icon);
        }
    }

    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows_attrs))
        .expect("failed to run tauri-build");
}
