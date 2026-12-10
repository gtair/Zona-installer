//! Decodes the single largest PNG entry from an embedded `.ico`.

use eframe::egui;

/// The application icon, embedded at compile time.
pub const ICON_ICO: &[u8] = include_bytes!("../assets/icon.ico");

/// Extracts the largest PNG-encoded image from an `.ico` byte buffer.
///
/// ICO files pack an `ICONDIR` header (reserved `u16`, type `u16` == 1, count
/// `u16`) followed by 16-byte directory entries that locate each image; modern
/// icons store those images as PNG. Only PNG entries are decoded here.
pub fn largest_png(bytes: &[u8]) -> Option<egui::IconData> {
    if bytes.len() < 6 {
        return None;
    }
    if u16::from_le_bytes([bytes[0], bytes[1]]) != 0 || u16::from_le_bytes([bytes[2], bytes[3]]) != 1
    {
        return None;
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;

    let mut best: Option<(&[u8], u64)> = None;
    for index in 0..count {
        let entry_bytes = bytes.get(6 + index * 16..6 + (index + 1) * 16)?;
        // A stored dimension of 0 means 256.
        let width = if entry_bytes[0] == 0 { 256 } else { entry_bytes[0] as u64 };
        let height = if entry_bytes[1] == 0 { 256 } else { entry_bytes[1] as u64 };
        let size = u32::from_le_bytes(entry_bytes[8..12].try_into().ok()?) as usize;
        let offset = u32::from_le_bytes(entry_bytes[12..16].try_into().ok()?) as usize;
        let data = bytes.get(offset..offset.checked_add(size)?)?;
        if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            let area = width * height;
            if best.as_ref().map_or(true, |(_, best_area)| area > *best_area) {
                best = Some((data, area));
            }
        }
    }

    let (png, _) = best?;
    eframe::icon_data::from_png_bytes(png).ok()
}
