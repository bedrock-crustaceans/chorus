use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::player::Player;
use crate::world::tick_area::TickingChunks;
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res, With};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ticking;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Persistent;

pub fn update_ticking(chunks: Res<TickingChunks>, actors: Query<(Entity, &Transform, &DimensionId, Has<Player>, Has<Ticking>), With<ActorId>>, mut commands: Commands) {
    for (entity, transform, dimension, player, ticking) in &actors {
        let chunk = ((transform.position.x.floor() as i32) >> 4, (transform.position.z.floor() as i32) >> 4);
        let wanted = player || chunks.contains(*dimension, chunk);
        if wanted && !ticking {
            commands.entity(entity).insert(Ticking);
        } else if !wanted && ticking {
            commands.entity(entity).remove::<Ticking>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::LevelConfig;
    use crate::player::chunk_view::ChunkView;
    use crate::world::tick_area::update_ticking_chunks;
    use bevy_ecs::prelude::{IntoScheduleConfigs, Schedule, World};
    use glam::Vec3;

    fn world_with_view(center: (i32, i32)) -> (World, Schedule) {
        let mut world = World::new();
        world.insert_resource(LevelConfig {
            tick_distance: 1,
            view_distance: 8,
            ..LevelConfig::default()
        });
        world.init_resource::<TickingChunks>();
        world.spawn(ChunkView {
            center: Some(center),
            ..ChunkView::default()
        });
        let mut schedule = Schedule::default();
        schedule.add_systems((update_ticking_chunks, update_ticking).chain());
        (world, schedule)
    }

    fn actor(world: &mut World, x: f32, player: bool) -> Entity {
        let id = ActorId { unique_id: 0, runtime_id: 0 };
        let mut entity = world.spawn((id, Transform::at(Vec3::new(x, 64.0, 0.0)), DimensionId(0)));
        if player {
            entity.insert(Player);
        }
        entity.id()
    }

    #[test]
    fn actors_tick_only_inside_the_tick_distance_and_players_always_tick() {
        let (mut world, mut schedule) = world_with_view((0, 0));
        let near = actor(&mut world, 20.0, false);
        let far = actor(&mut world, 40.0, false);
        let player = actor(&mut world, 400.0, true);
        schedule.run(&mut world);
        assert!(world.entity(near).contains::<Ticking>());
        assert!(!world.entity(far).contains::<Ticking>());
        assert!(world.entity(player).contains::<Ticking>());

        world.entity_mut(near).get_mut::<Transform>().unwrap().position.x = 40.0;
        schedule.run(&mut world);
        assert!(!world.entity(near).contains::<Ticking>());
    }
}
