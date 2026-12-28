//! Embedded SVG icons (from the Electron app's `src/shared/icons.ts`).
//! GPUI renders SVGs as a mask, tinted with the element's text color.

use crate::agents::Provider;
use gpui::{prelude::*, px, svg, AssetSource, Hsla, SharedString, Svg};
use std::borrow::Cow;

const FILES: &[(&str, &[u8])] = &[
    ("icons/claude.svg", include_bytes!("../assets/icons/claude.svg")),
    ("icons/codex.svg", include_bytes!("../assets/icons/codex.svg")),
    ("icons/gemini.svg", include_bytes!("../assets/icons/gemini.svg")),
    ("icons/terminal.svg", include_bytes!("../assets/icons/terminal.svg")),
    ("icons/incognito.svg", include_bytes!("../assets/icons/incognito.svg")),
    ("icons/branch.svg", include_bytes!("../assets/icons/branch.svg")),
    ("icons/fetch.svg", include_bytes!("../assets/icons/fetch.svg")),
    ("icons/pull.svg", include_bytes!("../assets/icons/pull.svg")),
    ("icons/push.svg", include_bytes!("../assets/icons/push.svg")),
    ("icons/check.svg", include_bytes!("../assets/icons/check.svg")),
    ("icons/maximize.svg", include_bytes!("../assets/icons/maximize.svg")),
    ("icons/restore.svg", include_bytes!("../assets/icons/restore.svg")),
    ("icons/github.svg", include_bytes!("../assets/icons/github.svg")),
    ("icons/gitlab.svg", include_bytes!("../assets/icons/gitlab.svg")),
    ("icons/gitea.svg", include_bytes!("../assets/icons/gitea.svg")),
    ("icons/issue.svg", include_bytes!("../assets/icons/issue.svg")),
    ("icons/issue-closed.svg", include_bytes!("../assets/icons/issue-closed.svg")),
    ("icons/merge-open.svg", include_bytes!("../assets/icons/merge-open.svg")),
    ("icons/merge-merged.svg", include_bytes!("../assets/icons/merge-merged.svg")),
    ("icons/merge-closed.svg", include_bytes!("../assets/icons/merge-closed.svg")),
    ("icons/external.svg", include_bytes!("../assets/icons/external.svg")),
    ("icons/chat.svg", include_bytes!("../assets/icons/chat.svg")),
    ("icons/dashboard.svg", include_bytes!("../assets/icons/dashboard.svg")),
    ("icons/bell.svg", include_bytes!("../assets/icons/bell.svg")),
    ("icons/folder.svg", include_bytes!("../assets/icons/folder.svg")),
    ("icons/folder-open.svg", include_bytes!("../assets/icons/folder-open.svg")),
    ("icons/file.svg", include_bytes!("../assets/icons/file.svg")),
    ("icons/file-code.svg", include_bytes!("../assets/icons/file-code.svg")),
    ("icons/graph.svg", include_bytes!("../assets/icons/graph.svg")),
    ("icons/project.svg", include_bytes!("../assets/icons/project.svg")),
    ("icons/keyboard.svg", include_bytes!("../assets/icons/keyboard.svg")),
    ("icons/smartphone.svg", include_bytes!("../assets/icons/smartphone.svg")),
    ("icons/plug.svg", include_bytes!("../assets/icons/plug.svg")),
    ("icons/users.svg", include_bytes!("../assets/icons/users.svg")),
    ("icons/layout.svg", include_bytes!("../assets/icons/layout.svg")),
    ("icons/container.svg", include_bytes!("../assets/icons/container.svg")),
    ("icons/square-play.svg", include_bytes!("../assets/icons/square-play.svg")),
    ("icons/brain.svg", include_bytes!("../assets/icons/brain.svg")),
    ("logos/github.svg", include_bytes!("../assets/logos/github.svg")),
    ("logos/gitlab.svg", include_bytes!("../assets/logos/gitlab.svg")),
    ("logos/gitea.svg", include_bytes!("../assets/logos/gitea.svg")),
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, bytes)) = FILES.iter().find(|(name, _)| *name == path) {
            return Ok(Some(Cow::Borrowed(*bytes)));
        }
        gpui_kit_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        let mut files = gpui_kit_assets::Assets.list(path)?;
        for (name, _) in FILES.iter().filter(|(name, _)| name.starts_with(path)) {
            if !files.iter().any(|file| file.as_ref() == *name) {
                files.push((*name).into());
            }
        }
        Ok(files)
    }
}

/// Brand color of each provider's logo.
pub fn provider_color(provider: Provider) -> Hsla {
    match provider {
        Provider::Claude => crate::theme::c(0xd97757),
        Provider::Codex => crate::theme::fg(),
        Provider::Gemini => crate::theme::c(0x4285f4),
    }
}

pub fn provider_icon(provider: Provider, size: f32) -> Svg {
    let path = match provider {
        Provider::Claude => "icons/claude.svg",
        Provider::Codex => "icons/codex.svg",
        Provider::Gemini => "icons/gemini.svg",
    };
    svg().path(path).flex_none().size(px(size)).text_color(provider_color(provider))
}

/// A UI icon by file stem (`branch`, `fetch`, `pull`, `push`, `check`).
pub fn icon(name: &'static str, size: f32, color: Hsla) -> Svg {
    let path: SharedString = format!("icons/{name}.svg").into();
    svg().path(path).flex_none().size(px(size)).text_color(color)
}

/// A forge's full color logo.
pub fn forge_logo(forge: crate::forge::Forge, size: f32) -> gpui::Img {
    gpui::img(gpui::ImageSource::Resource(gpui::Resource::Embedded(forge.logo().into())))
        .flex_none()
        .size(px(size))
}

/// A forge's one color mark, tinted.
pub fn forge_mark(forge: crate::forge::Forge, size: f32, color: Hsla) -> Svg {
    icon(forge.mark(), size, color)
}

pub fn terminal_icon(size: f32) -> Svg {
    svg().path("icons/terminal.svg").flex_none().size(px(size)).text_color(crate::theme::fg_dim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_embedded() {
        for (name, _) in FILES {
            assert!(Assets.load(name).unwrap().is_some_and(|b| b.starts_with(b"<svg")));
        }
    }
}
