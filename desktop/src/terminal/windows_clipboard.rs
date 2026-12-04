use std::{io, mem, ptr, slice};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HGLOBAL, HWND},
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
        },
        Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
        Ole::CF_UNICODETEXT,
    },
};

struct Clipboard;

impl Clipboard {
    fn open(owner: HWND) -> io::Result<Self> {
        if unsafe { OpenClipboard(owner) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self)
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

struct ClipboardMemory(HGLOBAL);

impl Drop for ClipboardMemory {
    fn drop(&mut self) {
        unsafe { GlobalFree(self.0) };
    }
}

pub(super) fn write_text(owner: HWND, text: &str) -> io::Result<()> {
    let wide: Vec<u16> = text
        .replace("\r\n", "\n")
        .replace('\n', "\r\n")
        .encode_utf16()
        .chain([0])
        .collect();
    let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, mem::size_of_val(wide.as_slice())) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    let memory = ClipboardMemory(handle);
    let data = unsafe { GlobalLock(handle) }.cast::<u16>();
    if data.is_null() {
        return Err(io::Error::last_os_error());
    }
    unsafe {
        ptr::copy_nonoverlapping(wide.as_ptr(), data, wide.len());
        GlobalUnlock(handle);
    }

    // EmptyClipboard assigns ownership to this window. A null handle leaves
    // no owner and SetClipboardData then fails.
    let _clipboard = Clipboard::open(owner)?;
    if unsafe { EmptyClipboard() } == 0
        || unsafe { SetClipboardData(u32::from(CF_UNICODETEXT), handle) }.is_null()
    {
        return Err(io::Error::last_os_error());
    }
    mem::forget(memory); // Windows owns the memory after a successful write.
    Ok(())
}

pub(super) fn read_text() -> Option<String> {
    let _clipboard = Clipboard::open(ptr::null_mut()).ok()?;
    let handle = unsafe { GetClipboardData(u32::from(CF_UNICODETEXT)) };
    if handle.is_null() {
        return None;
    }
    let data = unsafe { GlobalLock(handle) }.cast::<u16>();
    if data.is_null() {
        return None;
    }
    let length = unsafe { GlobalSize(handle) } / mem::size_of::<u16>();
    let buffer = unsafe { slice::from_raw_parts(data, length) };
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..end]);
    unsafe { GlobalUnlock(handle) };
    Some(text)
}
