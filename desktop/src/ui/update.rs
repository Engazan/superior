mod install;

use super::{widgets::Tooltip, Superior};
use crate::{icons::icon, theme};
use anyhow::{ensure, Context as _, Result};
use futures::{channel::mpsc, future, StreamExt};
use gpui::{div, prelude::*, px, App, Context, Div, Task};
use install::{Installation, Prepared};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    fs::File,
    io::{Read, Write},
    path::Path,
    rc::Rc,
    time::Duration,
};

const RELEASE_DOWNLOAD: &str = "https://github.com/Engazan/superior/releases/download";
const LATEST_RELEASE_API: &str = "https://api.github.com/repos/Engazan/superior/releases/latest";
const RECHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

impl Release {
    fn newer_version(&self, current: &Version) -> Result<Option<Version>> {
        let version = Version::parse(self.tag_name.strip_prefix('v').unwrap_or(&self.tag_name))?;
        Ok((version.pre.is_empty() && version.cmp_precedence(current).is_gt()).then_some(version))
    }

    fn download(&self, asset_name: &str, path: &Path) -> Result<()> {
        let asset = self
            .assets
            .iter()
            .find(|asset| asset.name == asset_name)
            .context("This release has no update package for your installation")?;
        let checksum = asset
            .digest
            .as_deref()
            .and_then(|digest| digest.strip_prefix("sha256:"))
            .context("The release package has no SHA-256 checksum")?;
        let agent = agent(Duration::from_secs(180));
        let url = format!("{RELEASE_DOWNLOAD}/{}/{asset_name}", self.tag_name);
        let mut response = agent.get(url).header("User-Agent", "Superior").call()?;
        let mut file = File::create(path)?;
        verify_download(
            response.body_mut().as_reader(),
            &mut file,
            asset.size,
            checksum,
        )?;
        Ok(())
    }
}

fn verify_download(
    mut data: impl Read,
    mut file: impl Write,
    size: u64,
    checksum: &str,
) -> Result<()> {
    let mut buffer = [0; 64 * 1024];
    let mut digest = Sha256::new();
    let mut remaining = size;
    loop {
        let length = data.read(&mut buffer)?;
        if length == 0 {
            break;
        }
        remaining = remaining
            .checked_sub(length as u64)
            .context("The update package exceeds the published file size")?;
        let chunk = &buffer[..length];
        digest.update(chunk);
        file.write_all(chunk)?;
    }
    ensure!(remaining == 0, "The update package is incomplete");
    ensure!(
        format!("{:x}", digest.finalize()) == checksum,
        "The update checksum does not match"
    );
    Ok(())
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .build()
        .into()
}

fn latest_release() -> Result<Release> {
    Ok(agent(Duration::from_secs(15))
        .get(LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Superior")
        .call()?
        .body_mut()
        .read_json()?)
}

#[derive(Default)]
enum Status {
    #[default]
    Idle,
    Downloading(Version),
    Ready(Version),
    Installing,
    Failed(String),
}

pub(super) struct Updater {
    status: Status,
    prepared: Rc<RefCell<Option<Prepared>>>,
    retry: mpsc::UnboundedSender<()>,
}

impl Updater {
    pub(super) fn start(cx: &mut Context<Superior>) -> (Self, Task<()>) {
        let (retry, mut retries) = mpsc::unbounded();
        let prepared = Rc::new(RefCell::new(None::<Prepared>));
        let on_quit = Rc::clone(&prepared);
        // Keep this handler alive after the last window closes.
        App::on_app_quit(cx, move |_| {
            if let Some(update) = on_quit
                .borrow_mut()
                .take()
                .filter(Prepared::install_on_quit)
            {
                if let Err(error) = update.install(false) {
                    eprintln!("superior: update installation failed: {error:#}");
                }
            }
            future::ready(())
        })
        .detach();

        let task = cx.spawn(async move |this, cx| {
            let Some(installation) = Installation::detect() else {
                return;
            };
            let current = Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo package version");
            let installation = std::sync::Arc::new(installation);
            let executor = cx.background_executor().clone();
            loop {
                // A failed check may mean that the machine is offline. Show an
                // error only after a newer version is known.
                if let Ok(release) = executor.spawn(async { latest_release() }).await {
                    if let Ok(Some(version)) = release.newer_version(&current) {
                        if this
                            .update(cx, |this, cx| {
                                this.updater.status = Status::Downloading(version.clone());
                                cx.notify();
                            })
                            .is_err()
                        {
                            return;
                        }
                        let asset = installation.asset_name(&version);
                        let installation = installation.clone();
                        let result = executor
                            .spawn(async move {
                                let stage = installation.stage()?;
                                let file = stage.path().join(&asset);
                                release.download(&asset, &file)?;
                                installation.prepare(stage, file)
                            })
                            .await;
                        let ready = result.is_ok();
                        if this
                            .update(cx, |this, cx| {
                                this.updater.status = match result {
                                    Ok(update) => {
                                        *this.updater.prepared.borrow_mut() = Some(update);
                                        Status::Ready(version)
                                    }
                                    Err(error) => Status::Failed(format!("{error:#}")),
                                };
                                cx.notify();
                            })
                            .is_err()
                        {
                            return;
                        }
                        if ready {
                            // Wait for installation, or a retry if launching it fails.
                            if retries.next().await.is_none() {
                                return;
                            }
                            continue;
                        }
                    }
                }
                let retry = retries.next();
                let timer = executor.timer(RECHECK_INTERVAL);
                futures::pin_mut!(retry, timer);
                let _ = future::select(retry, timer).await;
            }
        });
        (
            Self {
                status: Status::Idle,
                prepared,
                retry,
            },
            task,
        )
    }
}

impl Superior {
    fn use_update(&mut self, cx: &mut Context<Self>) {
        if matches!(self.updater.status, Status::Failed(_)) {
            self.updater.status = Status::Idle;
            let _ = self.updater.retry.unbounded_send(());
            cx.notify();
            return;
        }

        if self.file_editor.has_unsaved(cx) {
            self.notice = Some("Save or discard your file edits before restarting to update.".into());
            cx.notify();
            return;
        }
        let Some(update) = self.updater.prepared.borrow_mut().take() else {
            return;
        };
        self.save_terminals();
        self.updater.status = Status::Installing;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { update.install(true) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(true) => cx.quit(),
                    Ok(false) => this.updater.status = Status::Idle,
                    Err(error) => this.updater.status = Status::Failed(format!("{error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_update(&self, collapsed: bool, cx: &Context<Self>) -> Option<Div> {
        let (title, detail, tooltip, actionable) = match &self.updater.status {
            Status::Idle => return None,
            Status::Downloading(version) => {
                let detail = format!("Version {version}");
                (
                    "Downloading update",
                    detail.clone(),
                    format!("Downloading {detail}"),
                    false,
                )
            }
            Status::Ready(version) => {
                let title = self.updater.prepared.borrow().as_ref()?.restart_label();
                let detail = format!("Version {version} ready");
                (title, detail.clone(), format!("{title} · {detail}"), true)
            }
            Status::Installing => (
                "Installing update",
                "Please wait".into(),
                "Installing update".into(),
                false,
            ),
            Status::Failed(error) => ("Retry update", "Update failed".into(), error.clone(), true),
        };
        let glyph = div()
            .flex()
            .flex_none()
            .size(px(if collapsed { 20.0 } else { 28.0 }))
            .items_center()
            .justify_center()
            .rounded_md()
            .bg(theme::accent_bg())
            .child(icon("pull", 16.0, theme::accent()));
        let action = div()
            .id("available-update")
            .flex()
            .items_center()
            .relative()
            .rounded_md()
            .border_1()
            .border_color(theme::edge())
            .bg(theme::bar())
            .tooltip(Tooltip::text(tooltip))
            .when(actionable, |el| {
                el.cursor_pointer()
                    .hover(|style| style.bg(theme::hover()).border_color(theme::accent()))
                    .on_click(cx.listener(|this, _, _, cx| this.use_update(cx)))
            })
            .child(glyph)
            .when(collapsed, |el| {
                el.size(px(32.0)).justify_center().child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .right(px(2.0))
                        .size(px(5.0))
                        .rounded_full()
                        .bg(theme::accent()),
                )
            })
            .when(!collapsed, |el| {
                el.w_full().gap_2().p_2().child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .child(div().text_color(theme::fg()).child(title))
                        .child(div().truncate().text_color(theme::fg_dim()).child(detail)),
                )
            });
        Some(
            div()
                .w_full()
                .flex()
                .flex_none()
                .justify_center()
                .border_t_1()
                .border_color(theme::edge())
                .px_2()
                .pt_2()
                .when(!collapsed, |el| el.pb_2())
                .child(action),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update_for(tag_name: &str) -> Result<Option<Version>> {
        Release {
            tag_name: tag_name.into(),
            assets: Vec::new(),
        }
        .newer_version(&Version::new(0, 9, 0))
    }

    #[test]
    fn offers_only_newer_stable_versions() {
        assert_eq!(update_for("v0.10.0").unwrap(), Some(Version::new(0, 10, 0)));
        assert!(update_for("0.9.1").unwrap().is_some());
        for tag in ["v0.9.0", "v0.8.9", "v0.9.0+build", "v0.10.0-rc.1"] {
            assert!(update_for(tag).unwrap().is_none(), "{tag}");
        }
        assert!(update_for("v0.10.0/extra").is_err());
    }

    #[test]
    fn verifies_the_download_size_and_checksum() {
        let data = b"released package";
        let size = data.len() as u64;
        let checksum = format!("{:x}", Sha256::digest(data));
        let mut file = Vec::new();
        verify_download(&data[..], &mut file, size, &checksum).unwrap();
        assert_eq!(file, data);
        assert!(verify_download(&data[..], std::io::sink(), size + 1, &checksum).is_err());
        assert!(verify_download(&data[..], std::io::sink(), size - 1, &checksum).is_err());
        assert!(verify_download(&data[..], std::io::sink(), size, "wrong checksum").is_err());
    }
}
