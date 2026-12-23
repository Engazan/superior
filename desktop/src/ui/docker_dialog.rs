//! Ask to stop the Docker Compose projects that run from a worktree, so the
//! worktree can be removed. A switch also deletes their volumes.

use super::widgets::{outlined, primary, toggle};
use super::Superior;
use crate::icons::icon;
use crate::state::Target;
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, Hsla, KeyDownEvent, MouseButton, Window};

pub struct DockerStopDialog {
    target: Target,
    branch: String,
    projects: Vec<String>,
    force: bool,
    volumes: bool,
    busy: bool,
    focus: FocusHandle,
}

impl Superior {
    pub(super) fn open_docker_dialog(
        &mut self,
        target: Target,
        branch: String,
        projects: Vec<String>,
        force: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.docker_dialog = Some(DockerStopDialog { target, branch, projects, force, volumes: false, busy: false, focus });
        cx.notify();
    }

    fn close_docker_dialog(&mut self, cx: &mut Context<Self>) {
        if self.docker_dialog.as_ref().is_some_and(|d| !d.busy) {
            self.docker_dialog = None;
            cx.notify();
        }
    }

    fn confirm_docker_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.docker_dialog.as_mut().filter(|d| !d.busy) else { return };
        d.busy = true;
        let (target, force, projects, volumes) = (d.target.clone(), d.force, d.projects.clone(), d.volumes);
        self.remove_worktree_after(&target, force, projects, volumes, window, cx);
        cx.notify();
    }

    fn docker_dialog_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        match event.keystroke.key.as_str() {
            "escape" => self.close_docker_dialog(cx),
            "enter" => self.confirm_docker_dialog(window, cx),
            _ => {}
        }
    }

    pub(super) fn render_docker_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.docker_dialog.as_ref()?;
        let (volumes, busy) = (d.volumes, d.busy);
        let tint = |color: Hsla, a: f32| Hsla { a, ..color };

        let header = div()
            .flex()
            .gap_3()
            .p_5()
            .pb_4()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(px(40.0))
                    .rounded_lg()
                    .bg(tint(theme::warn(), 0.14))
                    .child(icon("container", 20.0, theme::warn())),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .min_w_0()
                    .child(div().text_base().font_weight(gpui::FontWeight::SEMIBOLD).child("Stop Docker containers?"))
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme::fg_muted())
                            .child(format!(
                                "Containers run from {}. Docker locks their folders, so the worktree cannot be deleted.",
                                d.branch
                            )),
                    ),
            );

        let projects = div()
            .mx_5()
            .flex()
            .flex_col()
            .rounded_lg()
            .border_1()
            .border_color(theme::edge())
            .bg(theme::bar())
            .children(d.projects.iter().enumerate().map(|(i, name)| {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .when(i > 0, |el| el.border_t_1().border_color(theme::edge()))
                    .child(div().flex_none().size(px(7.0)).rounded_full().bg(theme::status()))
                    .child(div().flex_1().min_w_0().truncate().font_family(theme::mono()).text_sm().child(name.clone()))
                    .child(div().text_xs().text_color(theme::fg_muted()).child("running"))
            }));

        let volume_row = div()
            .id("docker-volumes")
            .mx_5()
            .mt_3()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_2p5()
            .rounded_lg()
            .border_1()
            .border_color(if volumes { tint(theme::danger(), 0.45) } else { theme::edge() })
            .when(volumes, |el| el.bg(theme::danger_bg()))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(d) = this.docker_dialog.as_mut().filter(|d| !d.busy) {
                    d.volumes = !d.volumes;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(div().text_sm().font_weight(gpui::FontWeight::MEDIUM).child("Delete the volumes too"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(if volumes { theme::danger() } else { theme::fg_muted() })
                            .child("Frees the disk. Their data is lost (database, vendor/)."),
                    ),
            )
            .child(toggle("docker-volumes-toggle", volumes).when(volumes, |el| el.bg(theme::danger())));

        let action = if busy {
            "Stopping…"
        } else if volumes {
            "Stop, remove and delete volumes"
        } else {
            "Stop and remove"
        };
        let footer = div()
            .mt_5()
            .flex()
            .items_center()
            .justify_end()
            .gap_2()
            .px_5()
            .py_3()
            .border_t_1()
            .border_color(theme::edge())
            .bg(theme::bar())
            .rounded_b_xl()
            .child(
                outlined("docker-cancel", "Cancel")
                    .when(busy, |el| el.opacity(0.5))
                    .on_click(cx.listener(|this, _, _, cx| this.close_docker_dialog(cx))),
            )
            .child(
                primary("docker-stop", action)
                    .when(volumes, |el| el.bg(theme::danger()))
                    .when(busy, |el| el.opacity(0.6))
                    .on_click(cx.listener(|this, _, window, cx| this.confirm_docker_dialog(window, cx))),
            );

        let panel = div()
            .id("docker-dialog")
            .w(px(460.0))
            .flex()
            .flex_col()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::edge())
            .rounded_xl()
            .shadow_lg()
            .track_focus(&d.focus)
            .on_key_down(cx.listener(Self::docker_dialog_key))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(projects)
            .child(volume_row)
            .child(footer);
        Some(
            div()
                .id("docker-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(theme::backdrop())
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_docker_dialog(cx)))
                .child(panel)
                .into_any_element(),
        )
    }
}
