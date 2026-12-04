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
