use gpui_kit::*;
use std::sync::Arc;
use std::{cell::RefCell, collections::HashMap, path::Path, ptr::null_mut};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
use windows_sys::Win32::UI::Controls::{ILD_TRANSPARENT, ImageList_GetIcon, ImageList_GetIconSize};
use windows_sys::Win32::UI::WindowsAndMessaging::HICON;
use windows_sys::Win32::{
    Graphics::Gdi::*,
    Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
    UI::{
        Shell::*,
        WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx},
    },
};

#[derive(Hash, PartialEq, Eq, Clone)]
struct FileType {
    extension: String,
    folder: bool,
    large: bool,
}
type IconCache = HashMap<FileType, Option<Arc<RenderImage>>>;
thread_local! {static CACHE:RefCell<IconCache>=RefCell::new(HashMap::new());}

pub fn file_icon(name: &str) -> AnyElement {
    shell_icon(name, false, false)
}
pub fn shell_icon(name: &str, folder: bool, large: bool) -> AnyElement {
    let edge = if large { 28. } else { 16. };
    let slot = div().size(px(edge)).flex_shrink_0();
    if name.trim().is_empty() {
        return slot.into_any_element();
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    let extension = if !folder && ext.len() <= 32 && ext.chars().all(char::is_alphanumeric) {
        ext.to_lowercase()
    } else {
        String::new()
    };
    let key = FileType {
        extension,
        folder,
        large,
    };
    let image = CACHE.with(|slot| {
        let mut cache = slot.borrow_mut();
        if cache.len() >= 256 && !cache.contains_key(&key) {
            cache.clear();
        }
        cache
            .entry(key)
            .or_insert_with_key(|k| load(k).map(|(im, _, _)| im))
            .clone()
    });
    slot.children(image.map(|im| img(im).size_full().object_fit(ObjectFit::Contain)))
        .into_any_element()
}

// Only a type name is supplied. Never ask the Shell to resolve an evidence path.
fn load(kind: &FileType) -> Option<(Arc<RenderImage>, i32, i32)> {
    let name = if kind.folder || kind.extension.is_empty() {
        "sample".to_owned()
    } else {
        format!("sample.{}", kind.extension)
    };
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let attributes = if kind.folder {
        FILE_ATTRIBUTE_DIRECTORY
    } else {
        FILE_ATTRIBUTE_NORMAL
    };
    let mut info = SHFILEINFOW::default();
    let flags = SHGFI_SYSICONINDEX
        | SHGFI_USEFILEATTRIBUTES
        | if kind.large {
            SHGFI_LARGEICON
        } else {
            SHGFI_SMALLICON
        };
    // The Shell owns this shared list. ImageList_GetIcon returns a separate owned handle.
    unsafe {
        let list = SHGetFileInfoW(
            wide.as_ptr(),
            attributes,
            &mut info,
            size_of::<SHFILEINFOW>() as u32,
            flags,
        ) as isize;
        let (mut edge, mut height) = (0, 0);
        if list == 0
            || ImageList_GetIconSize(list, &mut edge, &mut height) == 0
            || !(1..=512).contains(&edge)
            || height != edge
        {
            return None;
        }
        let icon = ImageList_GetIcon(list, info.iIcon, ILD_TRANSPARENT);
        Some((render(icon, edge)?, info.iIcon, edge))
    }
}
pub(crate) fn app_mark(edge: i32) -> Option<Arc<RenderImage>> {
    use windows_sys::Win32::{
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{IMAGE_ICON, LoadImageW},
    };
    thread_local! {static APP:RefCell<HashMap<i32,Option<Arc<RenderImage>>>>=RefCell::new(HashMap::new());}
    APP.with(|slot| {
        slot.borrow_mut()
            .entry(edge)
            .or_insert_with(|| {
                // Both Windows executables embed the product's multi-size ICO as resource 1.
                let icon = unsafe {
                    LoadImageW(
                        GetModuleHandleW(std::ptr::null()),
                        std::ptr::without_provenance(1),
                        IMAGE_ICON,
                        edge,
                        edge,
                        0,
                    )
                };
                render(icon, edge)
            })
            .clone()
    })
}
fn render(icon: HICON, edge: i32) -> Option<Arc<RenderImage>> {
    if icon.is_null() {
        return None;
    }
    let dib = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: edge,
            biHeight: -edge,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = null_mut();
    let mut data = None;
    // The returned icon and bitmap are owned by this call. Copy BGRA while selected.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if !dc.is_null() {
            let bitmap = CreateDIBSection(dc, &dib, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if !bitmap.is_null() {
                let old = SelectObject(dc, bitmap);
                if !old.is_null() && !bits.is_null() {
                    let n = (edge * edge * 4) as usize;
                    std::ptr::write_bytes(bits.cast::<u8>(), 0, n);
                    if DrawIconEx(dc, 0, 0, icon, edge, edge, 0, null_mut(), DI_NORMAL) != 0 {
                        GdiFlush();
                        data = Some(std::slice::from_raw_parts(bits.cast::<u8>(), n).to_vec());
                    }
                    SelectObject(dc, old);
                }
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
        }
        DestroyIcon(icon);
    }
    let image = image::RgbaImage::from_raw(edge as u32, edge as u32, data?)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(image)])))
}

#[cfg(feature = "capture")]
pub fn verify_icons(dir: &Path) {
    use std::os::windows::ffi::OsStrExt;
    // Compare a type-only system image list lookup against the Shell's HICON for an actual empty test file.
    for ext in ["docx", "xlsx", "pdf", "txt"] {
        let file = dir.join(format!("icon-check.{ext}"));
        std::fs::File::create_new(&file).unwrap();
        let path: Vec<_> = file.as_os_str().encode_wide().chain([0]).collect();
        for large in [false, true] {
            let kind = FileType {
                extension: ext.into(),
                folder: false,
                large,
            };
            let (image, index, edge) = load(&kind).unwrap();
            let mut actual = SHFILEINFOW::default();
            let flags = SHGFI_ICON
                | if large {
                    SHGFI_LARGEICON
                } else {
                    SHGFI_SMALLICON
                };
            assert_ne!(
                unsafe {
                    SHGetFileInfoW(
                        path.as_ptr(),
                        0,
                        &mut actual,
                        size_of::<SHFILEINFOW>() as u32,
                        flags,
                    )
                },
                0
            );
            let reference = render(actual.hIcon, edge).unwrap();
            assert!(
                image
                    .as_bytes(0)
                    .unwrap()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[3] > 0)
            );
            let equal = image.as_bytes(0) == reference.as_bytes(0);
            println!("Shell {ext} large={large} index={index} pixels={edge} identical={equal}");
            assert!(equal);
        }
    }
    println!("PASS shell file associations");
}
