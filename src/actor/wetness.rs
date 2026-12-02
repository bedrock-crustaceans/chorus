use crate::actor::physics::Physics;
use crate::block::tick::liquid_of;
use crate::block::tick::vanilla::liquid;
use crate::entity::components::transform::Transform;
use crate::level::world_state::WorldState;
use crate::level::{DimensionId, Level};
use crate::player::{PLAYER_EYE_HEIGHT, PLAYER_HEIGHT, Player};
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::prelude::{Entity, Has, Query, Res};
use bevy_ecs::system::SystemParam;
use glam::Vec3;
use serde::Deserialize;

#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WetnessRules {
    pub rain_sky_light: u8,
}

pub fn is_wet(in_water: bool, raining: bool, rain_exposed: bool) -> bool {
    in_water || (raining && rain_exposed)
}

#[derive(SystemParam)]
pub struct Wetness<'w, 's> {
    level: Option<Res<'w, Level>>,
    blocks: Res<'w, BlockRegistry>,
    state: Option<Res<'w, WorldState>>,
    rules: Res<'w, crate::actor::projectile::Projectiles>,
    bodies: Query<'w, 's, (&'static Transform, &'static DimensionId, Has<Player>, Option<&'static Physics>)>,
}

impl Wetness<'_, '_> {
    pub fn in_water(&self, dimension: i32, feet: Vec3, height: f32) -> bool {
        let Some(level) = self.level.as_ref() else { return false };
        [feet, feet + Vec3::Y * height].into_iter().any(|point| {
            let cell = point.floor().as_ivec3();
            level
                .get_block(dimension, cell.x, cell.y, cell.z, 0)
                .and_then(|block| liquid_of(&self.blocks, block))
                .is_some_and(|found| found.flow.liquid == liquid::WATER)
        })
    }

    pub fn rain_exposed(&self, dimension: i32, feet: Vec3, height: f32) -> bool {
        let (Some(level), Some(state)) = (self.level.as_ref(), self.state.as_ref()) else {
            return false;
        };
        let cell = (feet + Vec3::Y * height).floor().as_ivec3();
        state.weather.is_raining() && level.light(dimension, cell).is_some_and(|light| light.sky >= self.rules.wetness.rain_sky_light)
    }

    pub fn at(&self, dimension: i32, feet: Vec3, height: f32) -> bool {
        is_wet(
            self.in_water(dimension, feet, height),
            self.state.as_ref().is_some_and(|state| state.weather.is_raining()),
            self.rain_exposed(dimension, feet, height),
        )
    }

    pub fn wet(&self, entity: Entity) -> bool {
        let Ok((transform, dimension, is_player, physics)) = self.bodies.get(entity) else {
            return false;
        };
        match (is_player, physics) {
            (true, _) => self.at(dimension.0, transform.position - Vec3::Y * PLAYER_EYE_HEIGHT, PLAYER_HEIGHT),
            (false, Some(physics)) => self.at(dimension.0, transform.position, physics.height),
            (false, None) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_or_rain_under_open_sky_counts_as_wet() {
        assert!(is_wet(true, false, false));
        assert!(is_wet(false, true, true));
        assert!(!is_wet(false, true, false));
        assert!(!is_wet(false, false, true));
    }
}
