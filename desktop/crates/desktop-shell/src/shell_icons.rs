use super::*;
pub use forensic_ui::shell_icons::*;
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_DIRECTORY;
pub fn record_icon(r: &view_logic::Record, large: bool) -> AnyElement {
    let folder = r.attr.is_some_and(|a| a & FILE_ATTRIBUTE_DIRECTORY != 0);
    shell_icon(r.name.as_deref().unwrap_or_default(), folder, large)
}
