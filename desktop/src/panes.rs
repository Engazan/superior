//! Split-pane tree for terminals. Port of `desktop/src/shared/pane-layout.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    /// Children side by side (vertical divider).
    Horizontal,
    /// Children stacked (horizontal divider).
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Top,
    Bottom,
}

impl Direction {
    fn axis(self) -> Axis {
        match self {
            Direction::Left | Direction::Right => Axis::Horizontal,
            Direction::Top | Direction::Bottom => Axis::Vertical,
        }
    }

    fn before(self) -> bool {
        matches!(self, Direction::Left | Direction::Top)
    }
}

pub const MIN_RATIO: f32 = 0.08;

/// A terminal cell is about twice as tall as it is wide. A pane splits side
/// by side only when it is this much wider than tall, so both halves keep
/// enough columns.
const WIDE: f32 = 1.4;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PaneNode {
    Leaf(u64),
    Split { id: u64, axis: Axis, ratio: f32, first: Box<PaneNode>, second: Box<PaneNode> },
}

impl PaneNode {
    pub fn max_id(&self) -> u64 {
        match self {
            Self::Leaf(id) => *id,
            Self::Split { id, first, second, .. } => (*id).max(first.max_id()).max(second.max_id()),
        }
    }

    pub fn ids(&self) -> Vec<u64> {
        match self {
            PaneNode::Leaf(id) => vec![*id],
            PaneNode::Split { first, second, .. } => {
                let mut ids = first.ids();
                ids.extend(second.ids());
                ids
            }
        }
    }

    pub fn contains(&self, id: u64) -> bool {
        match self {
            PaneNode::Leaf(leaf) => *leaf == id,
            PaneNode::Split { first, second, .. } => first.contains(id) || second.contains(id),
        }
    }

    /// Put `id` next to `target`, splitting the target leaf.
    pub fn insert(self, target: u64, id: u64, direction: Direction, split_id: u64) -> PaneNode {
        match self {
            PaneNode::Leaf(leaf) if leaf == target => {
                let new = Box::new(PaneNode::Leaf(id));
                let old = Box::new(PaneNode::Leaf(leaf));
                let (first, second) = if direction.before() { (new, old) } else { (old, new) };
                PaneNode::Split { id: split_id, axis: direction.axis(), ratio: 0.5, first, second }
            }
            PaneNode::Split { id: sid, axis, ratio, first, second } => PaneNode::Split {
                id: sid,
                axis,
                ratio,
                first: Box::new(first.insert(target, id, direction, split_id)),
                second: Box::new(second.insert(target, id, direction, split_id)),
            },
            leaf => leaf,
        }
    }

    /// Remove a leaf; its sibling takes the parent's place. `None` when empty.
    pub fn remove(self, id: u64) -> Option<PaneNode> {
        match self {
            PaneNode::Leaf(leaf) => (leaf != id).then_some(PaneNode::Leaf(leaf)),
            PaneNode::Split { id: sid, axis, ratio, first, second } => {
                match (first.remove(id), second.remove(id)) {
                    (Some(a), Some(b)) => Some(PaneNode::Split { id: sid, axis, ratio, first: Box::new(a), second: Box::new(b) }),
                    (a, b) => a.or(b),
                }
            }
        }
    }

    /// Move `source` next to `target`. No-op for unknown ids or self-drops.
    pub fn move_pane(self, source: u64, target: u64, direction: Direction, split_id: u64) -> PaneNode {
        if source == target || !self.contains(source) || !self.contains(target) {
            return self;
        }
        match self.clone().remove(source) {
            Some(rest) => rest.insert(target, source, direction, split_id),
            None => self,
        }
    }

    /// The width and height of each leaf in a `w` × `h` area, in tree order.
    pub fn rects(&self, w: f32, h: f32) -> Vec<(u64, f32, f32)> {
        match self {
            PaneNode::Leaf(id) => vec![(*id, w, h)],
            PaneNode::Split { axis: Axis::Horizontal, ratio, first, second, .. } => {
                let mut rects = first.rects(w * ratio, h);
                rects.extend(second.rects(w * (1.0 - ratio), h));
                rects
            }
            PaneNode::Split { axis: Axis::Vertical, ratio, first, second, .. } => {
                let mut rects = first.rects(w, h * ratio);
                rects.extend(second.rects(w, h * (1.0 - ratio)));
                rects
            }
        }
    }

    /// Add `id` by splitting the largest pane along its longer side, so new
    /// panes fill the area as a grid. On a tie the first pane splits.
    pub fn insert_auto(self, id: u64, split_id: u64, (w, h): (f32, f32)) -> PaneNode {
        let rects = self.rects(w, h);
        let Some(&(target, pw, ph)) = rects.iter().fold(None, |best: Option<&(u64, f32, f32)>, r| match best {
            Some(b) if b.1 * b.2 >= r.1 * r.2 - 0.5 => Some(b),
            _ => Some(r),
        }) else {
            return PaneNode::Leaf(id);
        };
        let direction = if pw >= WIDE * ph { Direction::Right } else { Direction::Bottom };
        self.insert(target, id, direction, split_id)
    }

    /// The panes `ids` as an even grid in a `w` × `h` area. A short last
    /// row has wider panes. `next_split` gives fresh split ids.
    pub fn grid(ids: &[u64], (w, h): (f32, f32), mut next_split: impl FnMut() -> u64) -> Option<PaneNode> {
        let n = ids.len();
        if n == 0 {
            return None;
        }
        let shape = (n as f32 * w / (h.max(1.0) * WIDE)).sqrt().round();
        let cols = (shape as usize).clamp(1, n);
        let rows: Vec<PaneNode> = ids
            .chunks(cols)
            .map(|row| even(row.iter().map(|id| PaneNode::Leaf(*id)).collect(), Axis::Horizontal, &mut next_split))
            .collect();
        Some(even(rows, Axis::Vertical, &mut next_split))
    }

    pub fn set_ratio(&mut self, split: u64, value: f32) {
        if let PaneNode::Split { id, ratio, first, second, .. } = self {
            if *id == split {
                *ratio = value.clamp(MIN_RATIO, 1.0 - MIN_RATIO);
            } else {
                first.set_ratio(split, value);
                second.set_ratio(split, value);
            }
        }
    }
}

/// `nodes` side by side (or stacked) with equal sizes.
fn even(mut nodes: Vec<PaneNode>, axis: Axis, next_split: &mut impl FnMut() -> u64) -> PaneNode {
    if nodes.len() == 1 {
        return nodes.remove(0);
    }
    let ratio = (1.0 / nodes.len() as f32).max(MIN_RATIO);
    let first = nodes.remove(0);
    let second = even(nodes, axis, next_split);
    PaneNode::Split { id: next_split(), axis, ratio, first: Box::new(first), second: Box::new(second) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> PaneNode {
        PaneNode::Leaf(1).insert(1, 2, Direction::Right, 10).insert(2, 3, Direction::Bottom, 11)
    }

    #[test]
    fn insert_splits_the_target() {
        assert_eq!(tree().ids(), vec![1, 2, 3]);
        let left = PaneNode::Leaf(1).insert(1, 2, Direction::Left, 10);
        assert_eq!(left.ids(), vec![2, 1]);
    }

    #[test]
    fn remove_collapses_the_parent() {
        let t = tree().remove(2).unwrap();
        assert_eq!(t.ids(), vec![1, 3]);
        assert!(PaneNode::Leaf(1).remove(1).is_none());
    }

    #[test]
    fn move_reinserts_next_to_target() {
        let t = tree().move_pane(3, 1, Direction::Left, 12);
        assert_eq!(t.ids(), vec![3, 1, 2]);
        assert_eq!(tree().move_pane(1, 1, Direction::Left, 12), tree());
        assert_eq!(tree().move_pane(9, 1, Direction::Left, 12), tree());
    }

    /// The leaves as (id, width, height), rounded.
    fn sizes(t: &PaneNode, w: f32, h: f32) -> Vec<(u64, u32, u32)> {
        t.rects(w, h).into_iter().map(|(id, w, h)| (id, w.round() as u32, h.round() as u32)).collect()
    }

    #[test]
    fn new_panes_split_the_largest_one_into_a_grid() {
        let area = (1600.0, 900.0);
        let mut t = PaneNode::Leaf(1);
        for id in 2..=4 {
            t = t.insert_auto(id, 10 + id, area);
        }
        // 1 | 2, then 1 stacked over 3, then 2 stacked over 4.
        assert_eq!(sizes(&t, 1600.0, 900.0), vec![(1, 800, 450), (3, 800, 450), (2, 800, 450), (4, 800, 450)]);
        let t = t.insert_auto(5, 20, area);
        assert_eq!(sizes(&t, 1600.0, 900.0)[..2], [(1, 400, 450), (5, 400, 450)]);
    }

    #[test]
    fn a_tall_area_stacks_and_a_hand_made_split_stays() {
        let t = PaneNode::Leaf(1).insert_auto(2, 10, (600.0, 900.0));
        assert_eq!(sizes(&t, 600.0, 900.0), vec![(1, 600, 450), (2, 600, 450)]);
        let mut wide = PaneNode::Leaf(1).insert(1, 2, Direction::Right, 10);
        wide.set_ratio(10, 0.75);
        let t = wide.insert_auto(3, 11, (1600.0, 900.0));
        assert_eq!(sizes(&t, 1600.0, 900.0), vec![(1, 1200, 450), (3, 1200, 450), (2, 400, 900)]);
    }

    #[test]
    fn a_grid_gives_every_pane_the_same_size() {
        let mut split = 100;
        let mut next = || {
            split += 1;
            split
        };
        let four = PaneNode::grid(&[1, 2, 3, 4], (1600.0, 900.0), &mut next).unwrap();
        assert_eq!(sizes(&four, 1600.0, 900.0), vec![(1, 800, 450), (2, 800, 450), (3, 800, 450), (4, 800, 450)]);
        let five = PaneNode::grid(&[1, 2, 3, 4, 5], (1600.0, 900.0), &mut next).unwrap();
        assert_eq!(sizes(&five, 1600.0, 900.0), vec![(1, 533, 450), (2, 533, 450), (3, 533, 450), (4, 800, 450), (5, 800, 450)]);
        let three = PaneNode::grid(&[1, 2, 3], (1600.0, 900.0), &mut next).unwrap();
        assert_eq!(sizes(&three, 1600.0, 900.0), vec![(1, 800, 450), (2, 800, 450), (3, 1600, 450)]);
        assert_eq!(PaneNode::grid(&[7], (10.0, 10.0), &mut next), Some(PaneNode::Leaf(7)));
        assert_eq!(PaneNode::grid(&[], (10.0, 10.0), &mut next), None);
    }

    #[test]
    fn ratio_is_clamped() {
        let mut t = tree();
        t.set_ratio(10, 0.99);
        match t {
            PaneNode::Split { ratio, .. } => assert_eq!(ratio, 1.0 - MIN_RATIO),
            _ => unreachable!(),
        }
    }
}
