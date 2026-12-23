//! Reads and writes the Windows clipboard.

use std::time::Duration;

use windows::Win32::Foundation::{E_OUTOFMEMORY, GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DROPFILES, DragQueryFileW, HDROP};
use windows::core::{HSTRING, Result};

use crate::picture::{self, Pixels};
use crate::rules::{self, Copy};

/// Marks content that ClipVault put on the clipboard.
const OUR_FORMAT: &str = "ClipVault Item";
const PNG_FORMAT: &str = "PNG";
/// Formats that keep bold text, links, tables and so on when pasting.
const RICH_FORMATS: [&str; 2] = ["HTML Format", "Rich Text Format"];

const TEXT: u32 = CF_UNICODETEXT.0 as u32;
const BITMAP: u32 = CF_DIB.0 as u32;
const FILES: u32 = CF_HDROP.0 as u32;

/// Anything larger is left out, to keep ClipVault light.
const MAX_TEXT_BYTES: usize = 20 * 1024 * 1024;
const MAX_IMAGE_BYTES: usize = 500 * 1024 * 1024;

/// Another app may be using the clipboard, so opening it is retried.
const OPEN_ATTEMPTS: u32 = 20;
const OPEN_RETRY: Duration = Duration::from_millis(10);

/// Something on the clipboard that ClipVault can keep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Text {
        text: String,
        /// Extra formats, such as HTML, that keep the formatting.
        formats: Vec<(String, Vec<u8>)>,
    },
    Files(Vec<String>),
    Image(Pixels),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Content(Content),
    /// Marked as private, or from an excluded app. It was not read.
    Private,
    /// ClipVault put it there itself.
    Ours,
    /// Empty, or a kind of content ClipVault doesn't keep.
    Nothing,
}

/// Reads what is on the clipboard now. `window` must belong to this thread.
/// `apps` are the possible sources, checked against `excluded_apps`.
pub fn read(window: HWND, apps: &[&str], excluded_apps: &[String]) -> Result<Found> {
    let clipboard = Clipboard::open(window)?;
    if has(format(OUR_FORMAT)) {
        return Ok(Found::Ours);
    }
    let history_format = format(rules::HISTORY_FORMAT);
    let history_mark = has(history_format).then(|| {
        clipboard
            .bytes(history_format, MAX_TEXT_BYTES)
            .unwrap_or_default()
    });
    let copy = Copy {
        has_exclude_format: has(format(rules::EXCLUDE_FORMAT)),
        has_viewer_ignore_format: has(format(rules::VIEWER_IGNORE_FORMAT)),
        history_format: history_mark.as_deref(),
        apps: apps.to_vec(),
    };
    if !rules::may_save(&copy, excluded_apps) {
        return Ok(Found::Private);
    }

    let content = clipboard
        .files()
        .or_else(|| clipboard.text())
        .or_else(|| clipboard.image());
    Ok(content.map_or(Found::Nothing, Found::Content))
}

/// Replaces the clipboard. `window` must belong to this thread.
pub fn write(window: HWND, content: &Content) -> Result<()> {
    // Prepared first, so the clipboard is only kept open for a moment.
    let mut items: Vec<(u32, Vec<u8>)> = vec![(format(OUR_FORMAT), vec![1])];
    match content {
        Content::Text { text, formats } => {
            items.push((TEXT, wide(text)));
            for (name, bytes) in formats {
                items.push((format(name), bytes.clone()));
            }
        }
        Content::Files(paths) => items.push((FILES, file_list(paths))),
        Content::Image(pixels) => {
            items.push((format(PNG_FORMAT), picture::to_png(pixels)));
            items.push((BITMAP, picture::to_dib(pixels)));
        }
    }

    let clipboard = Clipboard::open(window)?;
    // SAFETY: the clipboard is open.
    unsafe { EmptyClipboard()? };
    for (format, bytes) in &items {
        clipboard.put(*format, bytes)?;
    }
    Ok(())
}

/// The unprocessed bytes of one clipboard format, if present.
pub fn raw(window: HWND, format: u32) -> Result<Option<Vec<u8>>> {
    Ok(Clipboard::open(window)?.bytes(format, MAX_IMAGE_BYTES))
}

/// The open clipboard. Closes when dropped, so other apps are never blocked.
struct Clipboard;

impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: a `Clipboard` only exists while the clipboard is open.
        let _ = unsafe { CloseClipboard() };
    }
}

impl Clipboard {
    fn open(window: HWND) -> Result<Self> {
        let mut attempt = 1;
        loop {
            // SAFETY: opening has no memory requirements.
            match unsafe { OpenClipboard(Some(window)) } {
                Ok(()) => return Ok(Clipboard),
                Err(error) if attempt == OPEN_ATTEMPTS => return Err(error),
                Err(_) => std::thread::sleep(OPEN_RETRY),
            }
            attempt += 1;
        }
    }

    fn bytes(&self, format: u32, limit: usize) -> Option<Vec<u8>> {
        if !has(format) {
            return None;
        }
        // SAFETY: the clipboard is open, and the memory is only read while locked.
        unsafe {
            let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
            let size = GlobalSize(memory);
            if size > limit {
                return None;
            }
            let start = GlobalLock(memory).cast::<u8>();
            if start.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(start, size).to_vec();
            let _ = GlobalUnlock(memory);
            Some(bytes)
        }
    }

    fn text(&self) -> Option<Content> {
        let bytes = self.bytes(TEXT, MAX_TEXT_BYTES)?;
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .take_while(|unit| *unit != 0)
            .collect();
        let formats = RICH_FORMATS
            .iter()
            .filter_map(|name| Some((name.to_string(), self.bytes(format(name), MAX_TEXT_BYTES)?)))
            .collect();
        Some(Content::Text {
            text: String::from_utf16_lossy(&units),
            formats,
        })
    }

    fn files(&self) -> Option<Content> {
        if !has(FILES) {
            return None;
        }
        // SAFETY: the clipboard is open and owns the list for the whole block.
        let paths = unsafe {
            let list = HDROP(GetClipboardData(FILES).ok()?.0);
            let count = DragQueryFileW(list, u32::MAX, None);
            (0..count)
                .map(|index| {
                    let length = DragQueryFileW(list, index, None) as usize;
                    let mut path = vec![0u16; length + 1];
                    DragQueryFileW(list, index, Some(&mut path));
                    String::from_utf16_lossy(&path[..length])
                })
                .collect::<Vec<_>>()
        };
        (!paths.is_empty()).then_some(Content::Files(paths))
    }

    fn image(&self) -> Option<Content> {
        // PNG first, because it keeps transparency.
        let png = self.bytes(format(PNG_FORMAT), MAX_IMAGE_BYTES);
        png.and_then(|png| picture::from_png(&png))
            .or_else(|| picture::from_dib(&self.bytes(BITMAP, MAX_IMAGE_BYTES)?))
            .map(Content::Image)
    }

    fn put(&self, format: u32, bytes: &[u8]) -> Result<()> {
        // SAFETY: the memory is as large as `bytes`. Windows owns it after a
        // successful `SetClipboardData`, so it is only freed on failure.
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1))?;
            let start = GlobalLock(memory).cast::<u8>();
            if start.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err(E_OUTOFMEMORY.into());
            }
            start.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            let _ = GlobalUnlock(memory);
            if let Err(error) = SetClipboardData(format, Some(HANDLE(memory.0))) {
                let _ = GlobalFree(Some(memory));
                return Err(error);
            }
        }
        Ok(())
    }
}

fn format(name: &str) -> u32 {
    // SAFETY: the name outlives the call. Registering twice gives the same number.
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}

fn has(format: u32) -> bool {
    // SAFETY: only takes a number.
    unsafe { IsClipboardFormatAvailable(format).is_ok() }
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// The layout Explorer uses: a header, then every path, then an empty one.
fn file_list(paths: &[String]) -> Vec<u8> {
    let mut list = Vec::new();
    list.extend((size_of::<DROPFILES>() as u32).to_le_bytes());
    // Drop position and area, which don't apply to the clipboard.
    list.extend([0; 12]);
    list.extend(1u32.to_le_bytes());
    for path in paths {
        list.extend(wide(path));
    }
    list.extend([0, 0]);
    list
}
