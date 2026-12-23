//! Which tab a new pane joins: the active one, a new one, or the tab of
//! another pane (role agents join the tab of the agent that starts them).

use super::tabs::{Tab, TargetPanes};
#[cfg(test)]
use super::tabs::DEFAULT_AREA;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabPlace {
    /// The active tab.
    Active,
    /// A new tab after the active one, with this name; it becomes active.
    New(String),
    /// The tab of this pane, without a change of the active tab. The active
    /// tab when no tab holds the pane.
    With(u64),
}

impl TargetPanes {
    /// Put pane `id` into a tab. `split` and `tab` are fresh ids; `area` is
    /// the size of the terminal area.
    pub fn place(&mut self, id: u64, split: u64, tab: u64, place: &TabPlace, area: (f32, f32)) {
        let index = match place {
            TabPlace::New(name) if !self.tabs.is_empty() => {
                let at = self.active_tab + 1;
                self.tabs.insert(at, Tab { name: Some(name.clone()), ..Tab::new(tab) });
                self.active_tab = at;
                at
            }
            TabPlace::With(pane) => self.tab_of(*pane).unwrap_or(self.active_tab),
            _ => self.active_tab,
        };
        if self.tabs.is_empty() {
            let name = match place {
                TabPlace::New(name) => Some(name.clone()),
                _ => None,
            };
            self.tabs.push(Tab { name, ..Tab::new(tab) });
            self.active_tab = 0;
        }
        let index = index.min(self.tabs.len() - 1);
        self.tabs[index].add_in(id, split, area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panes() -> TargetPanes {
        let mut one = Tab::new(1);
        one.add(10, 100);
        one.add(11, 101);
        let mut two = Tab::new(2);
        two.add(20, 102);
        TargetPanes { tabs: vec![one, two], active_tab: 0, ..Default::default() }
    }

    #[test]
    fn a_new_tab_follows_the_active_one_and_becomes_active() {
        let mut p = panes();
        p.place(30, 200, 3, &TabPlace::New("#12 Login".into()), DEFAULT_AREA);
        assert_eq!(p.tabs.iter().map(|t| t.id).collect::<Vec<_>>(), vec![1, 3, 2]);
        assert_eq!(p.active_tab, 1);
        assert_eq!(p.tabs[1].ids(), vec![30]);
        assert_eq!(p.tabs[1].name.as_deref(), Some("#12 Login"));
    }

    #[test]
    fn a_role_agent_joins_the_tab_of_its_starter_and_the_active_tab_stays() {
        let mut p = panes();
        p.place(31, 201, 4, &TabPlace::With(20), DEFAULT_AREA);
        assert_eq!(p.tabs[1].ids(), vec![20, 31]);
        assert_eq!(p.active_tab, 0);
        assert_eq!(p.tabs[0].ids(), vec![10, 11]);
        // The new pane splits the largest pane of the active tab: 10.
        p.place(32, 202, 5, &TabPlace::With(99), DEFAULT_AREA);
        assert_eq!(p.tabs[0].ids(), vec![10, 32, 11]);
    }

    #[test]
    fn the_first_pane_gets_a_tab() {
        let mut p = TargetPanes::default();
        p.place(1, 2, 3, &TabPlace::New("#1".into()), DEFAULT_AREA);
        assert_eq!(p.tabs.len(), 1);
        assert_eq!(p.tabs[0].name.as_deref(), Some("#1"));
        let mut p = TargetPanes::default();
        p.place(1, 2, 3, &TabPlace::Active, DEFAULT_AREA);
        assert_eq!((p.tabs[0].ids(), p.tabs[0].name.clone()), (vec![1], None));
    }
}
