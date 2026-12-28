use bevy_ecs::prelude::Entity;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListedActor {
    pub entity: Entity,
    pub stored_id: Option<i64>,
}

#[derive(Debug, Default)]
pub struct ChunkActors {
    actors: Vec<ListedActor>,
    unknown: Vec<i64>,
    crossed: bool,
    loaded: bool,
}

impl Clone for ChunkActors {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl ChunkActors {
    pub fn iter(&self) -> impl Iterator<Item = &ListedActor> {
        self.actors.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.actors.is_empty()
    }

    pub fn unknown(&self) -> &[i64] {
        &self.unknown
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    pub fn has_crossed(&self) -> bool {
        self.crossed
    }

    pub fn needs_save(&self) -> bool {
        self.loaded && (self.crossed || !self.actors.is_empty())
    }

    pub fn finish_loading(&mut self, unknown: Vec<i64>) {
        self.unknown = unknown;
        self.loaded = true;
    }

    pub fn finish_saving(&mut self) {
        self.crossed = false;
    }

    pub fn add(&mut self, actor: ListedActor) {
        self.actors.push(actor);
    }

    pub fn remove(&mut self, entity: Entity) -> Option<ListedActor> {
        let index = self.actors.iter().position(|actor| actor.entity == entity)?;
        Some(self.actors.swap_remove(index))
    }

    pub fn leave(&mut self, entity: Entity) -> Option<ListedActor> {
        let actor = self.remove(entity)?;
        self.crossed |= actor.stored_id.is_some();
        Some(actor)
    }

    pub fn enter(&mut self, actor: ListedActor) {
        self.crossed |= actor.stored_id.is_some();
        self.add(actor);
    }

    pub fn retain_mut(&mut self, keep: impl FnMut(&mut ListedActor) -> bool) {
        self.actors.retain_mut(keep);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTOR: ListedActor = ListedActor {
        entity: Entity::PLACEHOLDER,
        stored_id: Some(7),
    };

    #[test]
    fn a_copied_chunk_does_not_hold_the_actors_of_the_original() {
        let mut actors = ChunkActors::default();
        actors.add(ACTOR);
        actors.finish_loading(vec![4]);
        let copy = actors.clone();
        assert!(copy.is_empty() && copy.unknown().is_empty() && !copy.is_loaded());
    }

    #[test]
    fn only_a_stored_actor_marks_the_chunks_it_moves_between() {
        for stored_id in [Some(7), None] {
            let (mut from, mut to) = (ChunkActors::default(), ChunkActors::default());
            from.add(ListedActor { stored_id, ..ACTOR });
            to.enter(from.leave(ACTOR.entity).unwrap());
            assert!(from.leave(ACTOR.entity).is_none());
            assert_eq!((from.has_crossed(), to.has_crossed()), (stored_id.is_some(), stored_id.is_some()));
        }
    }
}
