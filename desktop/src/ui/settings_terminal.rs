//! Settings → Terminal: the font with a live preview, cursor and
//! scrolling, behavior, the shell and the terminal keys. Changes apply to
//! open terminals at once.

use super::settings_kit::{block, group, seg, segs, setting};
use super::widgets::{outlined, toggle};
use super::Superior;
use crate::output_links::FileLinks;
use crate::state::{CursorChoice, FONT_CHOICES, LINE_HEIGHT_CHOICES, PADDING_CHOICES, SCROLLBACK_CHOICES};
use crate::theme;
use gpui::{div, prelude::*, px, AnyElement, Context, Div, FontWeight, Hsla};

/// Monospaced fonts worth offering; only installed ones are shown.
const MONO_FONTS: &[&str] = &[
    "Menlo", "SF Mono", "Monaco", "JetBrains Mono", "Fira Code", "Cascadia Code", "Source Code Pro", "Hack",
    "IBM Plex Mono", "Iosevka", "Roboto Mono", "Ubuntu Mono", "Consolas", "DejaVu Sans Mono", "Courier New",
];

/// Installed fonts from `MONO_FONTS` (read once), plus the current one.
fn font_choices(current: &str, cx: &gpui::App) -> Vec<String> {
    static INSTALLED: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let installed = INSTALLED.get_or_init(|| {
        let names: std::collections::HashSet<String> = cx.text_system().all_font_names().into_iter().collect();
        let found: Vec<String> = MONO_FONTS.iter().filter(|f| names.contains(**f)).map(|f| f.to_string()).collect();
        if found.is_empty() { FONT_CHOICES.iter().map(|f| f.to_string()).collect() } else { found }
    });
    let mut out = installed.clone();
    if !out.iter().any(|f| f == current) {
        out.insert(0, current.to_string());
    }
    out
}

/// Login shells listed in `/etc/shells` that exist on this machine.
fn installed_shells() -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_to_string("/etc/shells")
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('/') && std::path::Path::new(l).exists())
        .map(str::to_string)
        .collect();
    out.dedup();
    out.truncate(8);
    out
}

fn ansi(i: usize) -> Hsla {
    theme::c(theme::ansi(i))
}

/// A few colored lines in the chosen font, size, spacing and cursor.
fn preview(s: &crate::state::Settings) -> Div {
    let line = |parts: Vec<(String, Hsla)>| div().flex().children(parts.into_iter().map(|(t, c)| div().text_color(c).child(t)));
    let fg = theme::c(theme::term_fg());
    let cursor_color = theme::c(theme::term_cursor());
    let cursor = match s.cursor {
        CursorChoice::Block => div().w(px(s.font_size * 0.6)).h(px(s.font_size * 1.2)).bg(Hsla { a: 0.55, ..cursor_color }),
        CursorChoice::Bar => div().w(px(2.0)).h(px(s.font_size * 1.2)).bg(cursor_color),
        CursorChoice::Underline => div().w(px(s.font_size * 0.6)).h(px(s.font_size * 1.2)).border_b_2().border_color(cursor_color),
    };
    div()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded_lg()
        .border_1()
        .border_color(theme::edge())
        .bg(theme::c(theme::term_bg()))
        .p(px(s.terminal_padding.max(4.0)))
        .font_family(s.font_family.clone())
        .text_size(px(s.font_size))
        .line_height(px((s.font_size * s.line_height).round()))
        .child(line(vec![("~/project ".into(), ansi(4)), ("main ".into(), ansi(5)), ("❯ ".into(), ansi(2)), ("git status".into(), fg)]))
        .child(line(vec![("On branch main, 2 files changed".into(), fg)]))
        .child(line(vec![("  modified:   ".into(), ansi(1)), ("src/app.rs".into(), ansi(1))]))
        .child(line(vec![("  new file:   ".into(), ansi(2)), ("src/chat.rs".into(), ansi(2))]))
        .child(div().flex().items_center().child(div().text_color(ansi(4)).child("~/project ")).child(div().text_color(ansi(2)).child("❯ ")).child(cursor))
}

impl Superior {
    fn set_terminal(&mut self, change: impl FnOnce(&mut crate::state::Settings), cx: &mut Context<Self>) {
        change(&mut self.state.settings);
        self.apply_settings(cx);
    }

    pub(super) fn render_terminal_settings(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = self.state.settings.clone();

        let fonts = font_choices(&s.font_family, cx).into_iter().enumerate().map(|(ix, name)| {
            let active = s.font_family == name;
            let pick = name.clone();
            div()
                .id(("font", ix))
                .px_3()
                .py_1p5()
                .rounded_md()
                .border_1()
                .cursor_pointer()
                .font_family(name.clone())
                .text_sm()
                .border_color(if active { theme::accent() } else { theme::edge() })
                .when(active, |el| el.bg(theme::accent_bg()))
                .hover(|st| st.bg(theme::hover()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let pick = pick.clone();
                    this.set_terminal(|s| s.font_family = pick, cx)
                }))
                .child(name)
        });
        let size = div()
            .flex()
            .items_center()
            .gap_1()
            .child(outlined("font-smaller", "−").on_click(cx.listener(|this, _, _, cx| this.change_font_size(-1.0, cx))))
            .child(div().w(px(40.0)).flex().justify_center().font_weight(FontWeight::MEDIUM).child(format!("{} pt", s.font_size)))
            .child(outlined("font-larger", "+").on_click(cx.listener(|this, _, _, cx| this.change_font_size(1.0, cx))));
        let line_heights = segs(LINE_HEIGHT_CHOICES.iter().enumerate().map(|(ix, lh)| {
            let lh = *lh;
            seg(("line-height", ix), format!("{lh}"), (s.line_height - lh).abs() < 0.01)
                .on_click(cx.listener(move |this, _, _, cx| this.set_terminal(|s| s.line_height = lh, cx)))
        }));
        let font = group(
            "Font",
            Some("Monospaced fonts installed on this machine. Cmd + and Cmd − change the size anywhere."),
            vec![
                block(preview(&s)),
                block(div().flex().flex_wrap().gap_2().children(fonts)),
                setting("Size", "8 to 32 points.", size),
                setting("Line height", "Space between lines, as a multiple of the size.", line_heights),
            ],
        );

        let cursors = segs(CursorChoice::ALL.into_iter().map(|c| {
            seg(c.label(), c.label(), s.cursor == c).on_click(cx.listener(move |this, _, _, cx| this.set_terminal(|s| s.cursor = c, cx)))
        }));
        let scrollback = segs(SCROLLBACK_CHOICES.iter().enumerate().map(|(ix, n)| {
            let n = *n;
            let label = if n >= 1000 { format!("{}k", n / 1000) } else { n.to_string() };
            seg(("scrollback", ix), label, s.scrollback == n).on_click(cx.listener(move |this, _, _, cx| this.set_terminal(|s| s.scrollback = n, cx)))
        }));
        let padding = segs(PADDING_CHOICES.iter().enumerate().map(|(ix, p)| {
            let p = *p;
            seg(("padding", ix), format!("{p}"), (s.terminal_padding - p).abs() < 0.1)
                .on_click(cx.listener(move |this, _, _, cx| this.set_terminal(|s| s.terminal_padding = p, cx)))
        }));
        let display = group(
            "Cursor and scrolling",
            None,
            vec![
                setting("Cursor", "Programs such as editors may still change it.", cursors),
                setting("Scrollback", "Lines of history kept above the screen.", scrollback),
                setting("Padding", "Space around the text, in pixels.", padding),
            ],
        );

        let file_links = segs(FileLinks::ALL.into_iter().map(|choice| {
            seg(choice.label(), choice.label(), s.file_links == choice)
                .on_click(cx.listener(move |this, _, _, cx| this.set_terminal(|s| s.file_links = choice, cx)))
        }));
        let behavior = group(
            "Behavior",
            None,
            vec![
                setting(
                    "Open file links",
                    "Cmd-click on a file path. Superior opens files outside the workspace in the default app.",
                    file_links,
                ),
                setting(
                    "Seamless lines",
                    "Draw box and block characters as shapes, so tables and frames have no gaps.",
                    toggle("seamless-lines", s.seamless_lines).on_click(cx.listener(|this, _, _, cx| this.set_terminal(|s| s.seamless_lines ^= true, cx))),
                ),
                setting(
                    "Copy on select",
                    "Selecting text with the mouse copies it at once.",
                    toggle("copy-select", s.copy_on_select).on_click(cx.listener(|this, _, _, cx| this.set_terminal(|s| s.copy_on_select ^= true, cx))),
                ),
                setting(
                    "Option key as Meta",
                    "macOS: Option+key sends Esc+key, for word jumps in shells.",
                    toggle("option-meta", s.option_as_meta).on_click(cx.listener(|this, _, _, cx| this.set_terminal(|s| s.option_as_meta ^= true, cx))),
                ),
                setting(
                    "Tabs in workspaces and worktrees",
                    "Each tab has its own panes. Off puts all panes into one tab.",
                    toggle("tabs-enabled", s.tabs_enabled).on_click(cx.listener(|this, _, _, cx| {
                        let on = !this.state.settings.tabs_enabled;
                        this.set_tabs_enabled(on, cx);
                    })),
                ),
                setting(
                    "Confirm closing a working agent",
                    "A second click on × is needed while the agent works.",
                    toggle("confirm-close", s.confirm_close_working)
                        .on_click(cx.listener(|this, _, _, cx| this.set_terminal(|s| s.confirm_close_working ^= true, cx))),
                ),
            ],
        );

        let system = crate::agents::default_shell(&crate::state::Settings::default());
        let name_of = |path: &str| path.rsplit(['/', '\\']).next().unwrap_or(path).to_string();
        let mut shell_rows: Vec<(Option<String>, String, String)> = vec![(None, "System default".into(), system.clone())];
        shell_rows.extend(installed_shells().into_iter().map(|p| (Some(p.clone()), name_of(&p), p)));
        let shells = shell_rows.into_iter().enumerate().map(|(ix, (value, name, path))| {
            let active = s.shell == value;
            div()
                .id(("shell", ix))
                .flex()
                .items_center()
                .gap_3()
                .px_2p5()
                .py_1p5()
                .rounded_lg()
                .cursor_pointer()
                .when(active, |el| el.bg(theme::accent_bg()))
                .when(!active, |el| el.hover(|st| st.bg(theme::hover())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let value = value.clone();
                    this.set_terminal(|s| s.shell = value, cx)
                }))
                .child(
                    div()
                        .flex_none()
                        .size(px(16.0))
                        .rounded_full()
                        .border_1()
                        .border_color(if active { theme::accent() } else { theme::fg_muted() })
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(active, |el| el.border_color(theme::accent()).child(div().size(px(8.0)).rounded_full().bg(theme::accent()))),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_baseline()
                        .gap_x_2()
                        .min_w_0()
                        .child(div().text_sm().font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).child(name))
                        .child(div().truncate().font_family(theme::mono()).text_xs().text_color(theme::fg_muted()).child(path)),
                )
        });
        let shell = group(
            "Shell",
            Some("New terminals start it as a login shell. Agents also run inside it, so your PATH loads."),
            vec![div().p_2().flex().flex_col().gap_0p5().children(shells).into_any_element()],
        );

        vec![font, display, behavior, shell, self.render_terminal_key_settings(cx)]
    }
}
