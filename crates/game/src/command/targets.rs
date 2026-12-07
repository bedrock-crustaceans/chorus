use crate::command::context::CommandContext;
use crate::command::selector::{Selector, actor_name};
use crate::player::Player;
use crate::player::identity::PlayerIdentity;
use bevy_ecs::entity::Entity;

pub const NO_TARGETS: &str = "No targets matched selector";
pub const TOO_MANY_TARGETS: &str = "Too many targets matched selector";

pub fn entities(context: &CommandContext, target: &str) -> Result<Vec<Entity>, String> {
    let selected: Vec<Entity> = if target.starts_with('@') {
        Selector::parse(target)?.select(context)
    } else {
        context
            .world()
            .iter_entities()
            .filter(|entity| entity.contains::<Player>() && entity.get::<PlayerIdentity>().is_some_and(|identity| identity.name().eq_ignore_ascii_case(target)))
            .map(|entity| entity.id())
            .collect()
    };
    if selected.is_empty() { Err(NO_TARGETS.to_owned()) } else { Ok(selected) }
}

pub fn players(context: &CommandContext, target: &str) -> Result<Vec<Entity>, String> {
    let selected: Vec<Entity> = entities(context, target)?.into_iter().filter(|entity| context.world().get::<Player>(*entity).is_some()).collect();
    if selected.is_empty() { Err(NO_TARGETS.to_owned()) } else { Ok(selected) }
}

pub fn entity(context: &CommandContext, target: &str) -> Result<Entity, String> {
    single(entities(context, target)?)
}

pub fn player(context: &CommandContext, target: &str) -> Result<Entity, String> {
    single(players(context, target)?)
}

pub fn names(context: &CommandContext, entities: &[Entity]) -> String {
    entities.iter().map(|entity| actor_name(context.world(), *entity)).collect::<Vec<_>>().join(", ")
}

fn single(selected: Vec<Entity>) -> Result<Entity, String> {
    match selected.as_slice() {
        [entity] => Ok(*entity),
        _ => Err(TOO_MANY_TARGETS.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_target_rejects_several_matches() {
        let mut world = bevy_ecs::world::World::new();
        let (first, second) = (world.spawn_empty().id(), world.spawn_empty().id());
        assert_eq!(single(vec![first]), Ok(first));
        assert_eq!(single(vec![first, second]), Err(TOO_MANY_TARGETS.to_owned()));
    }
}
