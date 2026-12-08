use qp_domain::AppError;
use tauri::State;

use crate::state::AppState;

#[cfg(target_os = "windows")]
mod win {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    use base64::Engine;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, RGBQUAD, SelectObject,
    };
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
    use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON};
    use windows::core::PCWSTR;

    struct OwnedIcon(HICON);
    impl Drop for OwnedIcon {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                let _ = unsafe { DestroyIcon(self.0) };
            }
        }
    }

    struct OwnedDc(HDC);
    impl Drop for OwnedDc {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                let _ = unsafe { DeleteDC(self.0) };
            }
        }
    }

    struct OwnedBitmap(HBITMAP);
    impl Drop for OwnedBitmap {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                let _ = unsafe { DeleteObject(self.0.into()) };
            }
        }
    }

    struct SelectedObject {
        dc: HDC,
        prev: HGDIOBJ,
    }
    impl Drop for SelectedObject {
        fn drop(&mut self) {
            if !self.dc.is_invalid() && !self.prev.is_invalid() {
                let _ = unsafe { SelectObject(self.dc, self.prev) };
            }
        }
    }

    pub fn extract_icon_base64(file_path: &str) -> Result<String, String> {
        let wide: Vec<u16> = OsStr::new(file_path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut shfi = SHFILEINFOW::default();
        let ret = unsafe {
            SHGetFileInfoW(
                PCWSTR(wide.as_ptr()),
                FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut shfi),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        if ret == 0 || shfi.hIcon.is_invalid() {
            return Err("SHGetFileInfoW failed".to_string());
        }
        let icon = OwnedIcon(shfi.hIcon);
        let size: i32 = 32;

        let dc_raw = unsafe { CreateCompatibleDC(None) };
        if dc_raw.is_invalid() {
            return Err("CreateCompatibleDC failed".to_string());
        }
        let dc = OwnedDc(dc_raw);

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [RGBQUAD::default()],
        };

        let mut bits_ptr: *mut core::ffi::c_void = ptr::null_mut();
        let bitmap = OwnedBitmap(
            unsafe { CreateDIBSection(Some(dc.0), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) }
                .map_err(|e| format!("CreateDIBSection failed: {e}"))?,
        );
        if bits_ptr.is_null() {
            return Err("CreateDIBSection returned null pixel buffer".to_string());
        }

        // 确保 SelectedObject 在 OwnedBitmap 与 OwnedDc 之前按逆序 Drop，恢复旧选区后再释放 GDI 句柄
        let prev = unsafe { SelectObject(dc.0, bitmap.0.into()) };
        let _selected = SelectedObject { dc: dc.0, prev };

        unsafe { DrawIconEx(dc.0, 0, 0, icon.0, size, size, 0, None, DI_NORMAL) }
            .map_err(|e| format!("DrawIconEx failed: {e}"))?;

        let n = (size * size * 4) as usize;
        let raw = unsafe { std::slice::from_raw_parts(bits_ptr.cast::<u8>(), n) };
        let mut rgba: Vec<u8> = raw.to_vec();
        let (pixels, _) = rgba.as_chunks_mut::<4>();
        for px in pixels {
            px.swap(0, 2);
        }
        encode_png_base64(&rgba, size as u32)
    }

    fn encode_png_base64(rgba: &[u8], size: u32) -> Result<String, String> {
        let mut buf = Vec::<u8>::new();
        {
            let mut enc = png::Encoder::new(&mut buf, size, size);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().map_err(|e| e.to_string())?;
            writer.write_image_data(rgba).map_err(|e| e.to_string())?;
        }
        Ok(base64::engine::general_purpose::STANDARD.encode(&buf))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn extracts_valid_png_base64_for_windows_system_executable() {
            let candidate = r"C:\Windows\System32\notepad.exe";
            if std::path::Path::new(candidate).exists() {
                let encoded = extract_icon_base64(candidate).expect("提取系统 exe 图标失败");
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .expect("图标 base64 解码失败");
                assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
            }
        }
    }
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn get_file_icon(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<String, AppError> {
    let authorized_path = state.verify_authorized_path(&file_path)?;
    #[cfg(target_os = "windows")]
    {
        let path_str = authorized_path.to_string_lossy().to_string();
        tokio::task::spawn_blocking(move || {
            win::extract_icon_base64(&path_str)
                .map_err(|e| AppError::config(format!("提取文件图标失败: {e}")))
        })
        .await
        .map_err(|e| AppError::config(format!("提取图标任务失败: {e}")))?
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = authorized_path;
        Err(AppError::config("当前平台不支持提取系统图标"))
    }
}
