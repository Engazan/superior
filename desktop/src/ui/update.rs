use super::{widgets::Tooltip, Superior};
use crate::{icons::icon, theme};
use gpui::{div, prelude::*, px, Context, Div, Task};
use semver::Version;
use serde::Deserialize;
use std::time::Duration;

const LATEST_RELEASE_API: &str = "https://api.github.com/repos/Engazan/superior/releases/latest";
const RELEASES_PAGE: &str = "https://github.com/Engazan/superior/releases";
const RECHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

#[derive(PartialEq, Eq)]
pub(super) struct AvailableUpdate {
    version: Version,
    tag: String,
}

impl AvailableUpdate {
    fn from_release(release: Release, current: &Version) -> anyhow::Result<Option<Self>> {
        let tag = release.tag_name;
        let version = Version::parse(tag.strip_prefix('v').unwrap_or(&tag))?;
        Ok(
            (version.pre.is_empty() && version.cmp_precedence(current).is_gt())
                .then_some(Self { version, tag }),
        )
    }

    fn url(&self) -> String {
        format!("{RELEASES_PAGE}/tag/{}", self.tag)
    }
}

fn latest_update() -> anyhow::Result<Option<AvailableUpdate>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let release = agent
        .get(LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "Superior")
        .call()?
        .body_mut()
        .read_json::<Release>()?;
    let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
    AvailableUpdate::from_release(release, &current)
}

impl Superior {
    pub(super) fn check_for_updates(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| loop {
            let result = cx
                .background_executor()
                .spawn(async { latest_update() })
                .await;
            let updated = this.update(cx, |this, cx| {
                if let Ok(available) = result {
                    if this.available_update != available {
                        this.available_update = available;
                        cx.notify();
                    }
                }
            });
            if updated.is_err() {
                break;
            }
            cx.background_executor().timer(RECHECK_INTERVAL).await;
        })
    }

    pub(super) fn render_update(&self, collapsed: bool) -> Option<Div> {
        let update = self.available_update.as_ref()?;
        let detail = format!("Version {} available", update.version);
        let url = update.url();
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
            .cursor_pointer()
            .hover(|style| style.bg(theme::hover()).border_color(theme::accent()))
            .tooltip(Tooltip::text(format!("{detail}\nOpen the GitHub release")))
            .on_click(move |_, _, cx| cx.open_url(&url))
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
                el.w_full()
                    .gap_2()
                    .p_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .child(div().text_color(theme::fg()).child("Update"))
                            .child(div().truncate().text_color(theme::fg_dim()).child(detail)),
                    )
                    .child(icon("external", 12.0, theme::fg_muted()))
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

    fn update_for(tag: &str) -> anyhow::Result<Option<AvailableUpdate>> {
        let release = serde_json::from_value(serde_json::json!({ "tag_name": tag }))?;
        AvailableUpdate::from_release(release, &Version::new(0, 9, 0))
    }

    #[test]
    fn offers_a_newer_release_and_links_to_its_tag() {
        let update = update_for("v0.10.0").unwrap().unwrap();
        assert_eq!(update.version, Version::new(0, 10, 0));
        assert_eq!(
            update.url(),
            "https://github.com/Engazan/superior/releases/tag/v0.10.0"
        );
        assert!(update_for("0.9.1").unwrap().is_some());
    }

    #[test]
    fn hides_current_older_and_prerelease_versions() {
        for tag in ["v0.9.0", "v0.8.9", "v0.9.0+build", "v0.10.0-rc.1"] {
            assert!(update_for(tag).unwrap().is_none(), "{tag}");
        }
    }

    #[test]
    fn rejects_invalid_release_tags() {
        assert!(update_for("v0.10.0/extra").is_err());
    }
}
