//! Commit graph for the History tab: puts each commit in a lane (a column)
//! and lists the lines to draw in its row. Rows are commits in log order,
//! children before parents. A lane keeps its column while it lives, and a
//! new branch takes the first free column.

/// A vertical position inside a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Y {
    Top,
    Mid,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub from: (usize, Y),
    pub to: (usize, Y),
    pub color: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphRow {
    /// The commit's column.
    pub lane: usize,
    pub color: usize,
    pub lines: Vec<Line>,
}

/// The rows for commits given as (sha, parent shas), and the widest row's
/// number of columns.
pub fn layout<'a>(commits: impl IntoIterator<Item = (&'a str, &'a [String])>) -> (Vec<GraphRow>, usize) {
    // Per column: the commit the lane waits for, and the lane's color.
    let mut lanes: Vec<Option<(&str, usize)>> = Vec::new();
    let mut next_color = 0;
    let mut width = 0;
    let mut rows = Vec::new();

    let mut new_color = || {
        let color = next_color;
        next_color += 1;
        color
    };
    fn free_slot(lanes: &mut Vec<Option<(&str, usize)>>) -> usize {
        lanes.iter().position(Option::is_none).unwrap_or_else(|| {
            lanes.push(None);
            lanes.len() - 1
        })
    }

    for (sha, parents) in commits {
        let before = lanes.clone();
        let (lane, color) = match before.iter().position(|l| l.is_some_and(|(s, _)| s == sha)) {
            Some(ix) => (ix, before[ix].unwrap().1),
            None => {
                // A branch tip: nothing below it waits for it yet.
                let ix = free_slot(&mut lanes);
                (ix, new_color())
            }
        };
        let mut lines = Vec::new();

        // Upper half: lanes pass through, or end here when they wait for this commit.
        for (ix, slot) in before.iter().enumerate() {
            let Some((waits_for, lane_color)) = *slot else { continue };
            if waits_for == sha {
                lines.push(Line { from: (ix, Y::Top), to: (lane, Y::Mid), color: lane_color });
                lanes[ix] = None;
            } else {
                lines.push(Line { from: (ix, Y::Top), to: (ix, Y::Mid), color: lane_color });
            }
        }

        // The first parent continues this lane; other parents join or open a lane.
        let mut opened = Vec::new();
        if let Some(first) = parents.first() {
            lanes[lane] = Some((first.as_str(), color));
        }
        for parent in parents.iter().skip(1) {
            match lanes.iter().position(|l| l.is_some_and(|(s, _)| s == parent)) {
                Some(ix) => opened.push((ix, lanes[ix].unwrap().1)),
                None => {
                    let ix = free_slot(&mut lanes);
                    let c = new_color();
                    lanes[ix] = Some((parent.as_str(), c));
                    opened.push((ix, c));
                }
            }
        }

        // Lower half: every live lane goes on to the next row.
        for (ix, slot) in lanes.iter().enumerate() {
            let Some((_, lane_color)) = *slot else { continue };
            if let Some(&(_, c)) = opened.iter().find(|(o, _)| *o == ix) {
                lines.push(Line { from: (lane, Y::Mid), to: (ix, Y::Bottom), color: c });
                if before.get(ix).copied().flatten().is_some_and(|(s, _)| s != sha) {
                    // The lane already ran here: it goes on below as well.
                    lines.push(Line { from: (ix, Y::Mid), to: (ix, Y::Bottom), color: lane_color });
                }
            } else if ix == lane {
                lines.push(Line { from: (lane, Y::Mid), to: (lane, Y::Bottom), color: lane_color });
            } else {
                lines.push(Line { from: (ix, Y::Mid), to: (ix, Y::Bottom), color: lane_color });
            }
        }

        while lanes.last() == Some(&None) {
            lanes.pop();
        }
        width = width.max(lanes.len()).max(lane + 1).max(before.len());
        rows.push(GraphRow { lane, color, lines });
    }
    (rows, width)
}

/// One or two letters for an avatar: "Jane Roe" → "JR", "tom" → "TO".
pub fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let letters: String = match words.as_slice() {
        [] => "?".into(),
        [one] => one.chars().take(2).collect(),
        [first, .., last] => first.chars().take(1).chain(last.chars().take(1)).collect(),
    };
    letters.to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(commits: &[(&str, &[&str])]) -> (Vec<GraphRow>, usize) {
        let owned: Vec<(String, Vec<String>)> =
            commits.iter().map(|(s, p)| (s.to_string(), p.iter().map(|p| p.to_string()).collect())).collect();
        layout(owned.iter().map(|(s, p)| (s.as_str(), p.as_slice())))
    }

    #[test]
    fn a_straight_history_uses_one_lane() {
        let (rows, width) = run(&[("c", &["b"]), ("b", &["a"]), ("a", &[])]);
        assert_eq!(width, 1);
        assert!(rows.iter().all(|r| r.lane == 0 && r.color == 0));
        assert_eq!(rows[0].lines, vec![Line { from: (0, Y::Mid), to: (0, Y::Bottom), color: 0 }]);
        assert_eq!(rows[2].lines, vec![Line { from: (0, Y::Top), to: (0, Y::Mid), color: 0 }]);
    }

    #[test]
    fn a_merge_opens_a_lane_that_joins_at_the_fork() {
        // m merges f into main; f and b both come from a.
        let (rows, width) = run(&[("m", &["b", "f"]), ("f", &["a"]), ("b", &["a"]), ("a", &[])]);
        assert_eq!(width, 2);
        assert_eq!(rows.iter().map(|r| r.lane).collect::<Vec<_>>(), [0, 1, 0, 0]);
        assert!(rows[0].lines.contains(&Line { from: (0, Y::Mid), to: (1, Y::Bottom), color: 1 }));
        // At a, the branch lane curves back into the main lane.
        assert!(rows[3].lines.contains(&Line { from: (1, Y::Top), to: (0, Y::Mid), color: 1 }));
        assert_ne!(rows[0].color, rows[1].color);
    }

    #[test]
    fn two_tips_take_two_lanes() {
        let (rows, width) = run(&[("x", &["a"]), ("y", &["a"]), ("a", &[])]);
        assert_eq!(width, 2);
        assert_eq!((rows[0].lane, rows[1].lane, rows[2].lane), (0, 1, 0));
    }

    #[test]
    fn initials_of_names() {
        assert_eq!(initials("Jane Roe"), "JR");
        assert_eq!(initials("Jane Q Roe"), "JR");
        assert_eq!(initials("tom"), "TO");
        assert_eq!(initials("  "), "?");
        assert_eq!(initials("Patrik Horváth"), "PH");
    }
}
