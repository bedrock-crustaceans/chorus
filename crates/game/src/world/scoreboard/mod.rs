pub mod sync;

use bevy_ecs::prelude::{Entity, Resource};
use std::collections::HashMap;

pub const DUMMY_CRITERIA: &str = "dummy";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ScoreHolder {
    Actor(Entity),
    Name(String),
}

impl From<Entity> for ScoreHolder {
    fn from(entity: Entity) -> Self {
        Self::Actor(entity)
    }
}

impl From<&str> for ScoreHolder {
    fn from(name: &str) -> Self {
        Self::Name(name.to_owned())
    }
}

impl From<String> for ScoreHolder {
    fn from(name: String) -> Self {
        Self::Name(name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DisplaySlot {
    Sidebar,
    List,
    BelowName,
}

impl DisplaySlot {
    pub const ALL: [Self; 3] = [Self::Sidebar, Self::List, Self::BelowName];

    pub fn name(self) -> &'static str {
        match self {
            Self::Sidebar => "sidebar",
            Self::List => "list",
            Self::BelowName => "belowname",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortOrder {
    Ascending,
    #[default]
    Descending,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Objective {
    pub display_name: String,
    pub criteria: String,
    scores: HashMap<ScoreHolder, i32>,
}

impl Objective {
    pub fn scores(&self) -> impl Iterator<Item = (&ScoreHolder, i32)> {
        self.scores.iter().map(|(holder, score)| (holder, *score))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScoreboardChange {
    Displayed(DisplaySlot),
    Hidden { slot: DisplaySlot, objective: String },
    ObjectiveRemoved(String),
    Score { objective: String, holder: ScoreHolder },
    ScoreReset { objective: String, holder: ScoreHolder },
}

#[derive(Resource, Default, Debug)]
pub struct Scoreboard {
    objectives: HashMap<String, Objective>,
    displays: HashMap<DisplaySlot, (String, SortOrder)>,
    holder_ids: HashMap<ScoreHolder, i64>,
    next_holder_id: i64,
    changes: Vec<ScoreboardChange>,
}

impl Scoreboard {
    pub fn add_objective(&mut self, name: impl Into<String>, display_name: impl Into<String>) -> bool {
        let name = name.into();
        if self.objectives.contains_key(&name) {
            return false;
        }
        self.objectives.insert(
            name,
            Objective {
                display_name: display_name.into(),
                criteria: DUMMY_CRITERIA.to_owned(),
                scores: HashMap::new(),
            },
        );
        true
    }

    pub fn remove_objective(&mut self, name: &str) -> bool {
        if self.objectives.remove(name).is_none() {
            return false;
        }
        self.displays.retain(|_, (shown, _)| shown != name);
        self.changes.push(ScoreboardChange::ObjectiveRemoved(name.to_owned()));
        true
    }

    pub fn objective(&self, name: &str) -> Option<&Objective> {
        self.objectives.get(name)
    }

    pub fn objectives(&self) -> impl Iterator<Item = (&str, &Objective)> {
        self.objectives.iter().map(|(name, objective)| (name.as_str(), objective))
    }

    pub fn set_display(&mut self, slot: DisplaySlot, objective: &str, order: SortOrder) -> bool {
        if !self.objectives.contains_key(objective) {
            return false;
        }
        if let Some((previous, _)) = self.displays.insert(slot, (objective.to_owned(), order))
            && previous != objective
        {
            self.changes.push(ScoreboardChange::Hidden { slot, objective: previous });
        }
        self.changes.push(ScoreboardChange::Displayed(slot));
        true
    }

    pub fn clear_display(&mut self, slot: DisplaySlot) -> Option<String> {
        let (objective, _) = self.displays.remove(&slot)?;
        self.changes.push(ScoreboardChange::Hidden { slot, objective: objective.clone() });
        Some(objective)
    }

    pub fn display(&self, slot: DisplaySlot) -> Option<(&str, SortOrder)> {
        self.displays.get(&slot).map(|(objective, order)| (objective.as_str(), *order))
    }

    pub fn is_displayed(&self, objective: &str) -> bool {
        self.displays.values().any(|(shown, _)| shown == objective)
    }

    pub fn get(&self, objective: &str, holder: &ScoreHolder) -> Option<i32> {
        self.objectives.get(objective)?.scores.get(holder).copied()
    }

    pub fn set(&mut self, objective: &str, holder: impl Into<ScoreHolder>, score: i32) -> bool {
        let holder = holder.into();
        let Some(entry) = self.objectives.get_mut(objective) else {
            return false;
        };
        if entry.scores.insert(holder.clone(), score) == Some(score) {
            return true;
        }
        if !self.holder_ids.contains_key(&holder) {
            self.next_holder_id += 1;
            self.holder_ids.insert(holder.clone(), self.next_holder_id);
        }
        self.changes.push(ScoreboardChange::Score {
            objective: objective.to_owned(),
            holder,
        });
        true
    }

    pub fn add(&mut self, objective: &str, holder: impl Into<ScoreHolder>, amount: i32) -> Option<i32> {
        let holder = holder.into();
        let score = self.get(objective, &holder).unwrap_or(0).saturating_add(amount);
        self.set(objective, holder, score).then_some(score)
    }

    pub fn reset(&mut self, objective: &str, holder: &ScoreHolder) -> Option<i32> {
        let removed = self.objectives.get_mut(objective)?.scores.remove(holder)?;
        self.changes.push(ScoreboardChange::ScoreReset {
            objective: objective.to_owned(),
            holder: holder.clone(),
        });
        Some(removed)
    }

    pub fn forget(&mut self, holder: &ScoreHolder) {
        let objectives: Vec<String> = self
            .objectives
            .iter()
            .filter(|(_, objective)| objective.scores.contains_key(holder))
            .map(|(name, _)| name.clone())
            .collect();
        for objective in objectives {
            self.reset(&objective, holder);
        }
    }

    pub fn holder_id(&self, holder: &ScoreHolder) -> Option<i64> {
        self.holder_ids.get(holder).copied()
    }

    pub fn ranked(&self, objective: &str, order: SortOrder) -> Vec<(&ScoreHolder, i32)> {
        let Some(objective) = self.objectives.get(objective) else {
            return Vec::new();
        };
        let mut ranked: Vec<(&ScoreHolder, i32)> = objective.scores().collect();
        match order {
            SortOrder::Ascending => ranked.sort_by_key(|(_, score)| *score),
            SortOrder::Descending => ranked.sort_by_key(|(_, score)| std::cmp::Reverse(*score)),
        }
        ranked
    }

    pub fn take_changes(&mut self) -> Vec<ScoreboardChange> {
        std::mem::take(&mut self.changes)
    }

    pub fn has_changes(&self) -> bool {
        !self.changes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Scoreboard {
        let mut board = Scoreboard::default();
        board.add_objective("kills", "Kills");
        board
    }

    #[test]
    fn scores_only_exist_on_known_objectives() {
        let mut board = board();
        assert!(!board.set("deaths", "Steve", 1));
        assert!(board.set("kills", "Steve", 3));
        assert_eq!(board.add("kills", "Steve", 2), Some(5));
        assert_eq!(board.get("kills", &"Steve".into()), Some(5));
        assert_eq!(board.add("deaths", "Steve", 1), None);
    }

    #[test]
    fn only_real_changes_are_recorded() {
        let mut board = board();
        board.set("kills", "Steve", 1);
        board.take_changes();
        board.set("kills", "Steve", 1);
        assert!(!board.has_changes());
        board.reset("kills", &"Alex".into());
        assert!(!board.has_changes());
        board.reset("kills", &"Steve".into());
        assert_eq!(
            board.take_changes(),
            vec![ScoreboardChange::ScoreReset {
                objective: "kills".into(),
                holder: "Steve".into()
            }]
        );
    }

    #[test]
    fn a_holder_keeps_one_id_across_objectives() {
        let mut board = board();
        board.add_objective("deaths", "Deaths");
        board.set("kills", "Steve", 1);
        board.set("deaths", "Steve", 1);
        board.set("kills", "Alex", 1);
        let steve = board.holder_id(&"Steve".into()).unwrap();
        assert_ne!(steve, board.holder_id(&"Alex".into()).unwrap());
        board.forget(&"Steve".into());
        assert_eq!(board.get("deaths", &"Steve".into()), None);
        assert_eq!(board.holder_id(&"Steve".into()), Some(steve));
    }

    #[test]
    fn replacing_a_display_hides_the_previous_objective() {
        let mut board = board();
        board.add_objective("deaths", "Deaths");
        assert!(board.set_display(DisplaySlot::Sidebar, "kills", SortOrder::Descending));
        assert!(board.set_display(DisplaySlot::Sidebar, "deaths", SortOrder::Ascending));
        assert!(!board.set_display(DisplaySlot::List, "missing", SortOrder::Ascending));
        assert_eq!(
            board.take_changes(),
            vec![
                ScoreboardChange::Displayed(DisplaySlot::Sidebar),
                ScoreboardChange::Hidden {
                    slot: DisplaySlot::Sidebar,
                    objective: "kills".into()
                },
                ScoreboardChange::Displayed(DisplaySlot::Sidebar),
            ]
        );
        assert!(board.remove_objective("deaths"));
        assert_eq!(board.display(DisplaySlot::Sidebar), None);
    }

    #[test]
    fn ranking_follows_the_sort_order() {
        let mut board = board();
        board.set("kills", "Steve", 3);
        board.set("kills", "Alex", 7);
        let names = |order| board.ranked("kills", order).into_iter().map(|(_, score)| score).collect::<Vec<_>>();
        assert_eq!(names(SortOrder::Descending), vec![7, 3]);
        assert_eq!(names(SortOrder::Ascending), vec![3, 7]);
    }
}
