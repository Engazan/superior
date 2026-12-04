use anyhow::{Context, Result};
use semver::Version;
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::TempDir;

#[cfg(unix)]
use std::{fs, process::Stdio};

pub(super) enum Installation {
    #[cfg(target_os = "macos")]
    MacBundle(PathBuf),
    #[cfg(target_os = "windows")]
    Windows(PathBuf),
    #[cfg(target_os = "linux")]
    AppImage(PathBuf),
    #[cfg(target_os = "linux")]
    Deb,
}

impl Installation {
    pub(super) fn detect() -> Option<Self> {
        let exe = env::current_exe().ok()?;
        #[cfg(target_os = "macos")]
        {
            let bin = exe.parent()?;
            let contents = bin.parent()?;
            let app = contents.parent()?;
            (bin.ends_with("MacOS")
                && contents.ends_with("Contents")
                && app.extension().is_some_and(|ext| ext == "app"))
            .then(|| Self::MacBundle(app.to_owned()))
        }
        #[cfg(target_os = "windows")]
        {
            let uninstaller = exe.with_file_name("uninstall.exe");
            (env::consts::ARCH == "x86_64" && uninstaller.is_file()).then_some(Self::Windows(exe))
        }
        #[cfg(target_os = "linux")]
        {
            if let Some(image) = env::var_os("APPIMAGE").map(PathBuf::from) {
                let image = image.canonicalize().ok()?;
                if env::consts::ARCH == "x86_64" && image.is_file() {
                    return Some(Self::AppImage(image));
                }
            }
            (env::consts::ARCH == "x86_64" && exe == Path::new("/usr/bin/superior"))
                .then_some(Self::Deb)
        }
    }

    pub(super) fn asset_name(&self, version: &Version) -> String {
        match self {
            #[cfg(target_os = "macos")]
            Self::MacBundle(_) => {
                let arch = if env::consts::ARCH == "aarch64" {
                    "arm64"
                } else {
                    "x64"
                };
                format!("Superior-{version}-{arch}-mac.zip")
            }
            #[cfg(target_os = "windows")]
            Self::Windows(_) => format!("Superior-Setup-{version}.exe"),
            #[cfg(target_os = "linux")]
            Self::AppImage(_) => format!("Superior-{version}.AppImage"),
            #[cfg(target_os = "linux")]
            Self::Deb => format!("superior_{version}_amd64.deb"),
        }
    }

    pub(super) fn stage(&self) -> Result<TempDir> {
        let mut builder = tempfile::Builder::new();
        builder.prefix(".superior-update-");
        let same_volume: Option<&Path> = match self {
            #[cfg(target_os = "macos")]
            Self::MacBundle(path) => path.parent(),
            #[cfg(target_os = "linux")]
            Self::AppImage(path) => path.parent(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            _ => None,
        };
        match same_volume {
            Some(parent) => builder.tempdir_in(parent),
            None => builder.tempdir(),
        }
        .context("Cannot create the update folder")
    }

    pub(super) fn prepare(&self, stage: TempDir, file: PathBuf) -> Result<Prepared> {
        let (file, target) = match self {
            #[cfg(target_os = "macos")]
            Self::MacBundle(app) => {
                run(Command::new("/usr/bin/ditto")
                    .args(["-x", "-k"])
                    .arg(&file)
                    .arg(stage.path()))
                .context("Cannot extract the update")?;
                let bundle = stage.path().join("Superior.app");
                verify_bundle(app, &bundle)?;
                fs::remove_file(file)?;
                (bundle, Some(app.clone()))
            }
            #[cfg(target_os = "linux")]
            Self::AppImage(image) => {
                use std::os::unix::fs::PermissionsExt;
                let mode = fs::metadata(image)?.permissions().mode() & 0o777;
                fs::set_permissions(&file, fs::Permissions::from_mode(mode))?;
                (file, Some(image.clone()))
            }
            #[cfg(target_os = "windows")]
            Self::Windows(exe) => (file, Some(exe.clone())),
            #[cfg(target_os = "linux")]
            Self::Deb => (file, None),
        };
        Ok(Prepared {
            _stage: stage,
            file,
            target,
        })
    }
}

pub(super) struct Prepared {
    _stage: TempDir,
    file: PathBuf,
    target: Option<PathBuf>,
}

impl Prepared {
    pub(super) fn restart_label(&self) -> &'static str {
        if self.target.is_some() {
            "Restart to update"
        } else {
            "Install update"
        }
    }

    pub(super) fn install_on_quit(&self) -> bool {
        self.target.is_some()
    }

    pub(super) fn install(self, restart: bool) -> Result<bool> {
        #[cfg(target_os = "linux")]
        if self.target.is_none() {
            // The desktop package manager may read the file after xdg-open exits.
            let status = Command::new("/usr/bin/xdg-open").arg(&self.file).status()?;
            anyhow::ensure!(
                status.success(),
                "Cannot open the update in the system package manager"
            );
            let _ = self._stage.keep();
            return Ok(false);
        }
        let target = self.target.as_ref().context("Missing installation path")?;

        #[cfg(unix)]
        {
            let mut relaunch = if restart {
                Some(restart_after_exit(target)?)
            } else {
                None
            };
            if let Err(error) = replace(&self.file, target) {
                if let Some(child) = relaunch.as_mut() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                return Err(error).context("Cannot replace the installed application");
            }
        }

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;

            let powershell = env::var_os("SystemRoot")
                .map(PathBuf::from)
                .context("Cannot locate Windows PowerShell")?
                .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
            Command::new(powershell)
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    include_str!("install-windows.ps1"),
                ])
                .env("SUPERIOR_UPDATE_PID", std::process::id().to_string())
                .env("SUPERIOR_UPDATE_SETUP", &self.file)
                .env("SUPERIOR_UPDATE_EXE", target)
                .env("SUPERIOR_UPDATE_RESTART", if restart { "1" } else { "0" })
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .spawn()
                .context("Cannot start the update installer")?;
            let _ = self._stage.keep();
        }

        Ok(restart)
    }
}

#[cfg(unix)]
fn restart_after_exit(target: &Path) -> Result<std::process::Child> {
    use std::os::unix::process::CommandExt;

    let launch = if cfg!(target_os = "macos") {
        r#"exec /usr/bin/open -n "$2""#
    } else {
        r#"unset APPIMAGE APPDIR OWD; exec "$2""#
    };
    let script = format!(
        r#"
        remaining=300
        while [ "$remaining" -gt 0 ]; do
            if ! kill -0 "$1" 2>/dev/null; then {launch}; fi
            sleep 0.1
            remaining=$((remaining - 1))
        done
        "#
    );
    Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .arg("superior-restart")
        .arg(std::process::id().to_string())
        .arg(target)
        .stdin(Stdio::null())
        .process_group(0)
        .spawn()
        .context("Cannot schedule the restart")
}

#[cfg(target_os = "linux")]
fn replace(source: &Path, target: &Path) -> std::io::Result<()> {
    fs::rename(source, target)
}

#[cfg(target_os = "macos")]
fn replace(source: &Path, target: &Path) -> std::io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};

    let source = CString::new(source.as_os_str().as_bytes())?;
    let target = CString::new(target.as_os_str().as_bytes())?;
    // Exchange both bundles atomically. The old bundle moves into the staging folder.
    let result = unsafe {
        libc::renameatx_np(
            libc::AT_FDCWD,
            source.as_ptr(),
            libc::AT_FDCWD,
            target.as_ptr(),
            libc::RENAME_SWAP,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(target_os = "macos")]
fn verify_bundle(installed: &Path, update: &Path) -> Result<()> {
    let output = Command::new("/usr/bin/codesign")
        .args(["-d", "-r-"])
        .arg(installed)
        .output()?;
    anyhow::ensure!(
        output.status.success(),
        "Cannot read the installed app signature"
    );
    let requirement = String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("designated => "))
        .map(str::to_owned)
        .context("The installed app has no designated signing requirement")?;
    run(Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(format!("-R={requirement}"))
        .arg(update))
    .context("The update does not match the installed app signature")
}

#[cfg(target_os = "macos")]
fn run(command: &mut Command) -> Result<()> {
    let output = command.output()?;
    anyhow::ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn installs_the_staged_bundle_at_the_existing_path() {
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("Superior copy.app");
        let stage = tempfile::tempdir_in(directory.path()).unwrap();
        let file = stage.path().join("Superior.app");
        for (bundle, version) in [(&target, b"old"), (&file, b"new")] {
            fs::create_dir(bundle).unwrap();
            fs::write(bundle.join("version"), version).unwrap();
        }

        let staging_path = stage.path().to_owned();
        let update = Prepared {
            _stage: stage,
            file,
            target: Some(target.clone()),
        };
        assert!(!update.install(false).unwrap());
        assert_eq!(fs::read(target.join("version")).unwrap(), b"new");
        assert!(!staging_path.exists());
    }
}
