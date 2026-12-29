//! ViewRS Windows Shell `IThumbnailProvider` COM 扩展 DLL。
//!
//! 仅对系统默认缺少缩略图（或无法处理超大 TIFF）的扩展名注册到 `HKCU\Software\Classes`：
//! `.tga`, `.pnm`, `.ppm`, `.pgm`, `.pbm`, `.qoi`, `.jxl`, `.svgz`, `.tif`, `.tiff`, `.ico`
//! 与相机 RAW（`.cr2` / `.cr3` / `.nef` / `.arw` / `.dng` / `.raf` 等，提取内嵌预览图）。
//! 默认由 Windows 在独立 `dllhost.exe` 沙箱进程中加载，不会影响 `explorer.exe` 稳定性。

pub mod decode;
pub mod raw_preview;
pub mod tiff_stream;

#[cfg(windows)]
mod com {
    use std::ffi::c_void;
    use std::io::{Read, Seek, SeekFrom};
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use image::RgbaImage;
    use windows::Win32::Foundation::{
        CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, E_NOINTERFACE,
        E_OUTOFMEMORY, E_POINTER, HMODULE, S_FALSE, S_OK,
    };
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, HBITMAP,
    };
    use windows::Win32::System::Com::{
        CoTaskMemFree, IClassFactory, IClassFactory_Impl, IStream, STATFLAG_DEFAULT,
        STREAM_SEEK_CUR, STREAM_SEEK_END, STREAM_SEEK_SET,
    };
    use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegDeleteTreeW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::{
        IInitializeWithFile, IInitializeWithFile_Impl, IInitializeWithStream,
        IInitializeWithStream_Impl,
    };
    use windows::Win32::UI::Shell::{
        IThumbnailProvider, IThumbnailProvider_Impl, SHCNE_ASSOCCHANGED, SHCNF_IDLIST,
        SHChangeNotify, WTS_ALPHATYPE, WTSAT_ARGB,
    };
    use windows_core::{BOOL, Error, GUID, HRESULT, Interface, PCWSTR, Ref, Result, implement};

    use crate::decode;

    /// ViewRS Thumbnail Provider CLSID: `{6C8F4B2A-9D1E-4A3F-B7C5-8E2D1F0A9B34}`
    pub const CLSID_VIEWRS_THUMB: GUID = GUID::from_u128(0x6c8f4b2a_9d1e_4a3f_b7c5_8e2d1f0a9b34);
    const CLSID_STR: &str = "{6C8F4B2A-9D1E-4A3F-B7C5-8E2D1F0A9B34}";
    /// Windows 官方 `IThumbnailProvider` ShellEx GUID。
    const THUMBNAIL_PROVIDER_SHELL_EX_GUID: &str = "{e357fccd-a995-4576-b01f-234630154e96}";

    /// `regsvr32` 安装时默认注册的扩展名（系统默认无缩略图或超大文件易失败）。
    const TARGET_EXTENSIONS: &[&str] = &[
        ".tga", ".pnm", ".ppm", ".pgm", ".pbm", ".qoi", ".jxl", ".svgz", ".tif", ".tiff", ".ico",
        ".cr2", ".cr3", ".crw", ".nef", ".nrw", ".arw", ".sr2", ".srf", ".dng", ".raf", ".orf",
        ".rw2", ".pef", ".srw", ".x3f", ".mrw", ".erf", ".kdc", ".dcr", ".iiq", ".3fr", ".rwl",
        ".gpr", ".raw",
    ];

    /// 卸载时统一清理的全部支持扩展名（包含用户在设置页手动开启的常见格式与 `.svg`）。
    const ALL_SUPPORTED_EXTENSIONS: &[&str] = &[
        ".tga", ".pnm", ".ppm", ".pgm", ".pbm", ".qoi", ".jxl", ".svg", ".svgz", ".tif", ".tiff",
        ".ico", ".jpg", ".jpeg", ".png", ".webp", ".gif", ".bmp", ".cr2", ".cr3", ".crw", ".nef",
        ".nrw", ".arw", ".sr2", ".srf", ".dng", ".raf", ".orf", ".rw2", ".pef", ".srw", ".x3f",
        ".mrw", ".erf", ".kdc", ".dcr", ".iiq", ".3fr", ".rwl", ".gpr", ".raw",
    ];

    static DLL_MODULE: AtomicUsize = AtomicUsize::new(0);
    static LOCK_COUNT: AtomicUsize = AtomicUsize::new(0);

    #[unsafe(no_mangle)]
    #[allow(non_snake_case)]
    pub extern "system" fn DllMain(module: HMODULE, reason: u32, _reserved: *mut c_void) -> BOOL {
        const DLL_PROCESS_ATTACH: u32 = 1;
        if reason == DLL_PROCESS_ATTACH {
            DLL_MODULE.store(module.0 as usize, Ordering::Release);
        }
        BOOL(1)
    }

    /// 将 COM `IStream` 包装为 `std::io::Read + Seek`，供流式 TIFF 解码器零整文件读入使用。
    struct ComStreamReader {
        stream: IStream,
    }

    impl Read for ComStreamReader {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if buf.is_empty() {
                return Ok(0);
            }
            let len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
            let mut bytes_read = 0u32;
            let hr = unsafe {
                self.stream
                    .Read(buf.as_mut_ptr().cast(), len, Some(&mut bytes_read))
            };
            if hr.is_err() {
                return Err(std::io::Error::other(format!(
                    "IStream::Read failed: {hr:?}"
                )));
            }
            Ok(bytes_read as usize)
        }
    }

    impl Seek for ComStreamReader {
        fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
            let (offset, origin) = match pos {
                SeekFrom::Start(n) => (i64::try_from(n).unwrap_or(i64::MAX), STREAM_SEEK_SET),
                SeekFrom::Current(n) => (n, STREAM_SEEK_CUR),
                SeekFrom::End(n) => (n, STREAM_SEEK_END),
            };
            let mut new_pos = 0u64;
            unsafe {
                self.stream
                    .Seek(offset, origin, Some(&mut new_pos))
                    .map_err(|e| std::io::Error::other(format!("IStream::Seek failed: {e:?}")))?;
            }
            Ok(new_pos)
        }
    }

    enum ThumbnailSource {
        FilePath(PathBuf),
        Stream(IStream),
    }

    // SAFETY: `IStream` is only used inside `GetThumbnail` behind a `Mutex` on the apartment thread.
    unsafe impl Send for ThumbnailSource {}

    #[implement(IThumbnailProvider, IInitializeWithFile, IInitializeWithStream)]
    struct ViewRsThumbnailProvider {
        source: Mutex<Option<ThumbnailSource>>,
    }

    impl ViewRsThumbnailProvider {
        fn new() -> Self {
            LOCK_COUNT.fetch_add(1, Ordering::AcqRel);
            Self {
                source: Mutex::new(None),
            }
        }
    }

    impl Drop for ViewRsThumbnailProvider {
        fn drop(&mut self) {
            LOCK_COUNT.fetch_sub(1, Ordering::AcqRel);
        }
    }

    impl IInitializeWithFile_Impl for ViewRsThumbnailProvider_Impl {
        fn Initialize(&self, pszfilepath: &PCWSTR, _grfmode: u32) -> Result<()> {
            if pszfilepath.is_null() {
                return Err(Error::from_hresult(E_INVALIDARG));
            }
            let path_str = unsafe { pszfilepath.to_string() }
                .map_err(|_| Error::from_hresult(E_INVALIDARG))?;
            let mut guard = self
                .source
                .lock()
                .map_err(|_| Error::from_hresult(E_FAIL))?;
            *guard = Some(ThumbnailSource::FilePath(PathBuf::from(path_str)));
            Ok(())
        }
    }

    impl IInitializeWithStream_Impl for ViewRsThumbnailProvider_Impl {
        fn Initialize(&self, pstream: Ref<IStream>, _grfmode: u32) -> Result<()> {
            let stream = pstream
                .ok()
                .map_err(|_| Error::from_hresult(E_INVALIDARG))?;
            let mut guard = self
                .source
                .lock()
                .map_err(|_| Error::from_hresult(E_FAIL))?;
            *guard = Some(ThumbnailSource::Stream(stream.clone()));
            Ok(())
        }
    }

    fn rgba_to_hbitmap(img: &RgbaImage) -> Result<HBITMAP> {
        let width = i32::try_from(img.width()).map_err(|_| Error::from_hresult(E_FAIL))?;
        let height = i32::try_from(img.height()).map_err(|_| Error::from_hresult(E_FAIL))?;
        if width <= 0 || height <= 0 {
            return Err(Error::from_hresult(E_FAIL));
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                // 负高度表示 top-down DIB，无需上下翻转行序。
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            bmiColors: [Default::default(); 1],
        };

        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbmp = unsafe { CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) }
            .map_err(|_| Error::from_hresult(E_OUTOFMEMORY))?;
        if hbmp.is_invalid() || bits.is_null() {
            return Err(Error::from_hresult(E_OUTOFMEMORY));
        }

        let bgra = decode::rgba_to_premultiplied_bgra(img);
        unsafe {
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
        }
        Ok(hbmp)
    }

    impl IThumbnailProvider_Impl for ViewRsThumbnailProvider_Impl {
        fn GetThumbnail(
            &self,
            cx: u32,
            phbmp: *mut HBITMAP,
            pdwalpha: *mut WTS_ALPHATYPE,
        ) -> Result<()> {
            if phbmp.is_null() || pdwalpha.is_null() {
                return Err(Error::from_hresult(E_POINTER));
            }
            unsafe {
                *phbmp = HBITMAP::default();
                *pdwalpha = WTSAT_ARGB;
            }
            let max_edge = cx.clamp(16, 1024);

            let img = {
                let guard = self
                    .source
                    .lock()
                    .map_err(|_| Error::from_hresult(E_FAIL))?;
                match guard.as_ref() {
                    Some(ThumbnailSource::FilePath(path)) => {
                        decode::decode_thumbnail_from_path(path, max_edge)
                    }
                    Some(ThumbnailSource::Stream(stream)) => {
                        let mut stat = Default::default();
                        let hr = unsafe { stream.Stat(&mut stat, STATFLAG_DEFAULT) };
                        let (size, ext_hint) = if hr.is_ok() {
                            let ext = if !stat.pwcsName.is_null() {
                                let name = unsafe { stat.pwcsName.to_string() }.ok();
                                unsafe {
                                    CoTaskMemFree(Some(stat.pwcsName.0.cast()));
                                }
                                name.and_then(|s| {
                                    std::path::Path::new(&s)
                                        .extension()
                                        .and_then(|e| e.to_str())
                                        .map(|e| e.to_ascii_lowercase())
                                })
                            } else {
                                None
                            };
                            (stat.cbSize, ext)
                        } else {
                            (0, None)
                        };
                        let mut reader = ComStreamReader {
                            stream: stream.clone(),
                        };
                        let file_len = if size > 0 {
                            size
                        } else {
                            reader.seek(SeekFrom::End(0)).unwrap_or(0)
                        };
                        let _ = reader.seek(SeekFrom::Start(0));
                        decode::decode_thumbnail_from_reader(
                            &mut reader,
                            file_len,
                            ext_hint.as_deref(),
                            max_edge,
                        )
                    }
                    None => None,
                }
            }
            .ok_or_else(|| Error::from_hresult(E_FAIL))?;

            let hbmp = rgba_to_hbitmap(&img)?;
            unsafe {
                *phbmp = hbmp;
                *pdwalpha = WTSAT_ARGB;
            }
            Ok(())
        }
    }

    #[implement(IClassFactory)]
    struct ViewRsClassFactory;

    impl IClassFactory_Impl for ViewRsClassFactory_Impl {
        fn CreateInstance(
            &self,
            punkouter: Ref<windows_core::IUnknown>,
            riid: *const GUID,
            ppvobject: *mut *mut c_void,
        ) -> Result<()> {
            if ppvobject.is_null() || riid.is_null() {
                return Err(Error::from_hresult(E_POINTER));
            }
            unsafe {
                *ppvobject = std::ptr::null_mut();
            }
            if !punkouter.is_null() {
                return Err(Error::from_hresult(CLASS_E_NOAGGREGATION));
            }
            let provider: IThumbnailProvider = ViewRsThumbnailProvider::new().into();
            let hr = unsafe { provider.query(riid, ppvobject) };
            if hr.is_ok() {
                Ok(())
            } else {
                Err(Error::from_hresult(E_NOINTERFACE))
            }
        }

        fn LockServer(&self, flock: BOOL) -> Result<()> {
            if flock.as_bool() {
                LOCK_COUNT.fetch_add(1, Ordering::AcqRel);
            } else {
                LOCK_COUNT.fetch_sub(1, Ordering::AcqRel);
            }
            Ok(())
        }
    }

    #[unsafe(no_mangle)]
    #[allow(non_snake_case)]
    pub extern "system" fn DllGetClassObject(
        rclsid: *const GUID,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> HRESULT {
        if ppv.is_null() || rclsid.is_null() || riid.is_null() {
            return E_POINTER;
        }
        unsafe {
            *ppv = std::ptr::null_mut();
            if *rclsid != CLSID_VIEWRS_THUMB {
                return CLASS_E_CLASSNOTAVAILABLE;
            }
            let factory: IClassFactory = ViewRsClassFactory.into();
            factory.query(riid, ppv)
        }
    }

    #[unsafe(no_mangle)]
    #[allow(non_snake_case)]
    pub extern "system" fn DllCanUnloadNow() -> HRESULT {
        if LOCK_COUNT.load(Ordering::Acquire) == 0 {
            S_OK
        } else {
            S_FALSE
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn set_hkcu_string(subkey: &str, name: Option<&str>, value: &str) -> bool {
        let subkey_w = to_wide(subkey);
        let mut hkey = HKEY::default();
        let res = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                Some(0),
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
        };
        if res.is_err() {
            return false;
        }
        let val_w = to_wide(value);
        let name_w = name.map(to_wide);
        let name_ptr = match &name_w {
            Some(v) => PCWSTR(v.as_ptr()),
            None => PCWSTR::null(),
        };
        let byte_len = val_w.len() * std::mem::size_of::<u16>();
        let bytes = unsafe { std::slice::from_raw_parts(val_w.as_ptr().cast::<u8>(), byte_len) };
        let set_res = unsafe { RegSetValueExW(hkey, name_ptr, Some(0), REG_SZ, Some(bytes)) };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        set_res.is_ok()
    }

    fn current_dll_path() -> Option<String> {
        let module = HMODULE(DLL_MODULE.load(Ordering::Acquire) as *mut c_void);
        if module.is_invalid() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let len = unsafe { GetModuleFileNameW(Some(module), &mut buf) } as usize;
        if len == 0 || len >= buf.len() {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len]))
    }

    #[unsafe(no_mangle)]
    #[allow(non_snake_case)]
    pub extern "system" fn DllRegisterServer() -> HRESULT {
        let Some(dll_path) = current_dll_path() else {
            return E_FAIL;
        };
        let clsid_key = format!(r"Software\Classes\CLSID\{CLSID_STR}");
        let inproc_key = format!(r"{clsid_key}\InprocServer32");
        if !set_hkcu_string(&clsid_key, None, "ViewRS Thumbnail Provider")
            || !set_hkcu_string(&inproc_key, None, &dll_path)
            || !set_hkcu_string(&inproc_key, Some("ThreadingModel"), "Apartment")
        {
            return E_FAIL;
        }
        for ext in TARGET_EXTENSIONS {
            let ext_key =
                format!(r"Software\Classes\{ext}\ShellEx\{THUMBNAIL_PROVIDER_SHELL_EX_GUID}");
            // 绝不覆盖用户已安装的其他第三方缩略图处理器（如 SageThumbs / PowerToys / 官方 JXL 扩展）。
            if let Some(existing) = get_hkcu_default_string(&ext_key)
                && !existing.is_empty()
                && !existing.eq_ignore_ascii_case(CLSID_STR)
            {
                continue;
            }
            if !set_hkcu_string(&ext_key, None, CLSID_STR) {
                return E_FAIL;
            }
        }
        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        }
        S_OK
    }

    fn get_hkcu_default_string(subkey: &str) -> Option<String> {
        let subkey_w = to_wide(subkey);
        let mut hkey = HKEY::default();
        let res = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                Some(0),
                KEY_READ,
                &mut hkey,
            )
        };
        if res.is_err() {
            return None;
        }
        let mut buf_bytes = 0u32;
        let query_sz = unsafe {
            RegQueryValueExW(hkey, PCWSTR::null(), None, None, None, Some(&mut buf_bytes))
        };
        if query_sz.is_err() || buf_bytes < 2 {
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            return None;
        }
        let mut buf = vec![0u16; (buf_bytes as usize).div_ceil(2)];
        let mut len = (buf.len() * 2) as u32;
        let query = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR::null(),
                None,
                None,
                Some(buf.as_mut_ptr().cast::<u8>()),
                Some(&mut len),
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if query.is_err() {
            return None;
        }
        let u16_len = (len as usize) / 2;
        let trimmed = buf[..u16_len]
            .iter()
            .copied()
            .take_while(|&c| c != 0)
            .collect::<Vec<_>>();
        Some(String::from_utf16_lossy(&trimmed))
    }

    #[unsafe(no_mangle)]
    #[allow(non_snake_case)]
    pub extern "system" fn DllUnregisterServer() -> HRESULT {
        for ext in ALL_SUPPORTED_EXTENSIONS {
            let ext_key =
                format!(r"Software\Classes\{ext}\ShellEx\{THUMBNAIL_PROVIDER_SHELL_EX_GUID}");
            // 仅当当前注册的处理器确实是本 DLL 时才移除，避免误删其他软件接管的扩展。
            if get_hkcu_default_string(&ext_key).is_some_and(|v| v.eq_ignore_ascii_case(CLSID_STR))
            {
                let w = to_wide(&ext_key);
                unsafe {
                    let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(w.as_ptr()));
                }
            }
        }
        let clsid_key = format!(r"Software\Classes\CLSID\{CLSID_STR}");
        let w = to_wide(&clsid_key);
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(w.as_ptr()));
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        }
        S_OK
    }
}
