use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::player::Player;
use crate::world::tick_area::TickingChunks;
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res, With};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Active;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Persistent;

pub fn update_ticking(chunks: Res<TickingChunks>, actors: Query<(Entity, &Transform, &DimensionId, Has<Player>, Has<Active>), With<ActorId>>, mut commands: Commands) {
    for (entity, transform, dimension, player, ticking) in &actors {
        let chunk = ((transform.position.x.floor() as i32) >> 4, (transform.position.z.floor() as i32) >> 4);
        let wanted = player || chunks.contains(*dimension, chunk);
        if wanted && !ticking {
            commands.entity(entity).insert(Active);
        } else if !wanted && ticking {
            commands.entity(entity).remove::<Active>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::dimension_type::DimensionType;
    use crate::level::generator::dimension::Dimension;
    use crate::world::chunks::loader::{ChunkArea, ChunkLoader, LoaderOf, Ticking};
    use crate::world::tick_area::update_ticking_chunks;
    use crate::worldgen::void::VoidGenerator;
    use bevy_ecs::prelude::{IntoScheduleConfigs, Schedule, World};
    use glam::{IVec2, Vec3};

    fn world_with_player_ticking(center: IVec2) -> (World, Schedule) {
        let mut world = World::new();
        world.init_resource::<TickingChunks>();
        let dimension = world
            .spawn(Dimension::new(
                DimensionType::Overworld,
                VoidGenerator {
                    biome: 1,
                    air_id: 0,
                    min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
                    sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
                },
            ))
            .id();
        world.spawn((ChunkLoader(ChunkArea::circle(center, 1)), LoaderOf(dimension), Ticking));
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
        let (mut world, mut schedule) = world_with_player_ticking(IVec2::ZERO);
        let near = actor(&mut world, 20.0, false);
        let far = actor(&mut world, 40.0, false);
        let player = actor(&mut world, 400.0, true);
        schedule.run(&mut world);
        assert!(world.entity(near).contains::<Active>());
        assert!(!world.entity(far).contains::<Active>());
        assert!(world.entity(player).contains::<Active>());

        world.entity_mut(near).get_mut::<Transform>().unwrap().position.x = 40.0;
        schedule.run(&mut world);
        assert!(!world.entity(near).contains::<Active>());
    }
}
