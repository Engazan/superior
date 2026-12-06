//! Draws one row of the commit graph: the lane lines and the author avatar.

use crate::git_graph::{GraphRow, Line, Y};
use crate::theme;
use gpui::{canvas, div, point, prelude::*, px, AnyElement, Bounds, FontWeight, PathBuilder, Pixels, Point};

/// Width of one lane column.
const LANE: f32 = 22.0;
const AVATAR: f32 = 20.0;
const STROKE: f32 = 2.0;
const PAD: f32 = 6.0;
/// More columns than this are cut off, so the commit titles keep their room.
pub const MAX_LANES: usize = 8;

pub fn graph_width(lanes: usize) -> Pixels {
    px(PAD * 2.0 + LANE * lanes.clamp(1, MAX_LANES) as f32)
}

fn lane_x(lane: usize) -> f32 {
    PAD + LANE * lane as f32 + LANE / 2.0
}

fn point_at(bounds: Bounds<Pixels>, (lane, y): (usize, Y)) -> Point<Pixels> {
    let h = bounds.size.height;
    let y = match y {
        Y::Top => px(0.0),
        Y::Mid => h / 2.0,
        Y::Bottom => h,
    };
    bounds.origin + point(px(lane_x(lane)), y)
}

fn paint_line(line: &Line, bounds: Bounds<Pixels>, window: &mut gpui::Window) {
    let (from, to) = (point_at(bounds, line.from), point_at(bounds, line.to));
    let mut path = PathBuilder::stroke(px(STROKE));
    path.move_to(from);
    if from.x == to.x {
        path.line_to(to);
    } else {
        // An S curve: leave and arrive vertically.
        let mid = (from.y + to.y) / 2.0;
        path.cubic_bezier_to(to, point(from.x, mid), point(to.x, mid));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, theme::graph_color(line.color));
    }
}

/// The graph cell of one commit row; `initials` go in the avatar.
pub fn graph_cell(row: &GraphRow, lanes: usize, initials: String) -> AnyElement {
    let lines = row.lines.clone();
    let avatar_left = lane_x(row.lane) - AVATAR / 2.0;
    div()
        .relative()
        .flex_none()
        .w(graph_width(lanes))
        .h_full()
        .overflow_hidden()
        .child(
            canvas(|_, _, _| (), move |bounds, _, window, _| {
                for line in &lines {
                    paint_line(line, bounds, window);
                }
            })
            .absolute()
            .size_full(),
        )
        .when(row.lane < MAX_LANES, |el| {
            el.child(
                div()
                    .absolute()
                    .left(px(avatar_left))
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(AVATAR))
                            .rounded_full()
                            .bg(theme::graph_color(row.color))
                            .text_color(gpui::white())
                            .text_size(px(8.5))
                            .font_weight(FontWeight::BOLD)
                            .child(initials),
                    ),
            )
        })
        .into_any_element()
}
