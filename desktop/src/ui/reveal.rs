use gpui::{App, Window};
use std::path::Path;

#[cfg(windows)]
mod windows;

pub(super) const LABEL: &str = if cfg!(target_os = "macos") {
    "Reveal in Finder"
} else if cfg!(windows) {
    "Reveal in File Explorer"
} else {
    "Reveal in file manager"
};

#[cfg(not(windows))]
pub(super) fn path_in_file_manager(path: &Path, _: &mut Window, cx: &App) {
    cx.reveal_path(path);
}

#[cfg(windows)]
pub(super) fn path_in_file_manager(path: &Path, window: &mut Window, cx: &App) {
    let path = path.to_path_buf();
    let task = cx.background_executor().spawn(async move {
        windows::reveal(&path).map_err(|error| format!("{}\n{error:#}", path.display()))
    });
    window
        .spawn(cx, async move |cx| {
            if let Err(detail) = task.await {
                if let Ok(answer) = cx.update(|window, cx| {
                    window.prompt(
                        gpui::PromptLevel::Warning,
                        "Could not reveal this path in File Explorer.",
                        Some(&detail),
                        &["OK"],
                        cx,
                    )
                }) {
                    let _ = answer.await;
                }
            }
        })
        .detach();
}
