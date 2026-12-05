use anyhow::{bail, Context, Result};
use std::{
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::RPC_E_CHANGED_MODE,
    System::Com::{
        CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED,
        COINIT_DISABLE_OLE1DDE,
    },
    UI::{
        Shell::{SHOpenFolderAndSelectItems, SHParseDisplayName, ShellExecuteW},
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
};

pub(super) fn reveal(path: &Path) -> Result<()> {
    let metadata = path.symlink_metadata().context("Cannot access the path")?;
    let status = unsafe {
        CoInitializeEx(
            null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        )
    };
    // A worker can already have an apartment. Balance only successful calls.
    let _apartment = if status == RPC_E_CHANGED_MODE {
        None
    } else {
        check_hresult(status).context("Cannot initialize the Windows Shell")?;
        Some(ComApartment)
    };

    if path.parent().is_some() && select_item(path).is_ok() {
        return Ok(());
    }

    let folder = if metadata.is_dir() {
        path
    } else {
        path.parent().context("The item has no containing folder")?
    };
    let folder = shell_path(folder);
    let status = unsafe {
        ShellExecuteW(
            null_mut(),
            windows_sys::w!("explore"),
            folder.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if status <= 32 {
        bail!("Windows could not open the folder (Shell error {status}).");
    }
    Ok(())
}

struct ComApartment;

impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn select_item(path: &Path) -> Result<()> {
    let path = shell_path(path);
    let mut item = null_mut();
    let status = unsafe { SHParseDisplayName(path.as_ptr(), null_mut(), &mut item, 0, null_mut()) };
    check_hresult(status)?;
    // A single absolute item ID with zero children selects the item in its parent.
    let status = unsafe {
        let status = SHOpenFolderAndSelectItems(item, 0, null(), 0);
        CoTaskMemFree(item.cast());
        status
    };
    check_hresult(status)
}

fn check_hresult(status: i32) -> Result<()> {
    if status < 0 {
        bail!("Windows Shell error 0x{:08X}.", status as u32);
    }
    Ok(())
}

fn shell_path(path: &Path) -> Vec<u16> {
    let simplified = dunce::simplified(path);
    // For a canonical network path, use the conventional UNC form if it
    // resolves to the same item. Keep the original spelling otherwise.
    let network = simplified
        .to_str()
        .and_then(|path| path.strip_prefix(r"\\?\UNC\"))
        .map(|path| PathBuf::from(format!(r"\\{path}")))
        .filter(|candidate| {
            candidate
                .canonicalize()
                .is_ok_and(|resolved| resolved == path)
        });
    network
        .as_deref()
        .unwrap_or(simplified)
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_path_simplifies_canonical_drive_paths_and_preserves_unicode() {
        let path = Path::new(r"\\?\C:\Users\Me\Priečinok s medzerami");
        let expected = r"C:\Users\Me\Priečinok s medzerami"
            .encode_utf16()
            .chain(Some(0))
            .collect::<Vec<_>>();
        assert_eq!(shell_path(path), expected);
    }
}
