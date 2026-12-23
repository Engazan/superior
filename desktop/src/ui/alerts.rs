//! Alerts when an agent needs the user or finishes out of view: a sound, a
//! system notification and, on macOS, a Dock badge with the number of agents
//! that wait. Sound and notification are off by default (Settings → Agents).

use super::Superior;
use crate::terminal::Activity;
use gpui::{App, Context, SystemNotification, Window};

/// A short system sound for the alert, played off the UI thread.
fn play(waiting: bool) {
    #[cfg(target_os = "macos")]
    let command = Some(("afplay", if waiting { "/System/Library/Sounds/Ping.aiff" } else { "/System/Library/Sounds/Glass.aiff" }));
    #[cfg(target_os = "linux")]
    let command = Some((
        "paplay",
        if waiting { "/usr/share/sounds/freedesktop/stereo/message.oga" } else { "/usr/share/sounds/freedesktop/stereo/complete.oga" },
    ));
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let command: Option<(&str, &str)> = None;
    if let Some((program, file)) = command {
        std::thread::spawn(move || {
            let _ = crate::process::background_command(program).arg(file).status();
        });
    }
}

/// The number on the Dock icon; 0 removes it.
#[cfg(target_os = "macos")]
fn set_badge(count: usize) {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{MainThreadMarker, NSString};
    let Some(main) = MainThreadMarker::new() else { return };
    let label = (count > 0).then(|| NSString::from_str(&count.to_string()));
    NSApplication::sharedApplication(main).dockTile().setBadgeLabel(label.as_deref());
}

#[cfg(not(target_os = "macos"))]
fn set_badge(_count: usize) {}

impl Superior {
    /// Open the pane of a clicked notification.
    pub(super) fn listen_to_notifications(window: &mut Window, cx: &mut Context<Self>) {
        let handle = window.window_handle();
        let this = cx.entity().downgrade();
        cx.on_system_notification_response(move |response, cx: &mut App| {
            let uuid = response.tag.to_string();
            let this = this.clone();
            let _ = handle.update(cx, |_, window, cx| {
                cx.activate(true);
                window.activate_window();
                let _ = this.update(cx, |this, cx| this.focus_session(&uuid, window, cx));
            });
        });
    }

    /// Focus the pane of session `uuid` in its workspace.
    pub(super) fn focus_session(&mut self, uuid: &str, window: &mut Window, cx: &mut Context<Self>) {
        let place = self
            .panes
            .iter()
            .find_map(|(target, panes)| panes.sessions.iter().find(|s| s.uuid == uuid).map(|s| (target.clone(), s.id)));
        if let Some((target, id)) = place {
            if let Some(session) = self.find_session_mut(uuid) {
                session.show_chat = false;
            }
            self.focus_pane(&target, id, window, cx);
        }
    }

    /// An agent changed state while the user did not look at it.
    pub(super) fn alert(&mut self, uuid: &str, activity: Activity, self_started: bool, cx: &mut Context<Self>) {
        let waiting = match activity {
            Activity::Waiting => true,
            Activity::Done if !self_started => false,
            _ => return,
        };
        let settings = &self.state.settings;
        if settings.alert_sound {
            play(waiting);
        }
        if settings.alert_notification {
            let Some(session) = self.find_session(uuid) else { return };
            let (title, _) = session.titles(&session.term.read(cx).title);
            let body = if waiting { "Waits for your answer." } else { "Finished its turn." };
            cx.show_system_notification(SystemNotification {
                tag: uuid.to_string().into(),
                title: title.to_string().into(),
                body: body.into(),
                actions: Vec::new(),
            });
        }
    }

    /// Show the number of waiting agents on the Dock icon.
    pub(super) fn update_badge(&mut self, cx: &App) {
        let count = if self.state.settings.dock_badge {
            self.panes
                .values()
                .flat_map(|p| p.sessions.iter())
                .filter(|s| s.provider.is_some() && s.activity(cx) == Activity::Waiting)
                .count()
        } else {
            0
        };
        if self.dock_badge != count {
            self.dock_badge = count;
            set_badge(count);
        }
    }
}
