use crate::actor::query::ActorView;
use crate::block::component::liquid_component::liquid_of;
use crate::block::component::liquid_detection_component::LiquidType;
use crate::level::{DimensionAccess, DimensionId, Dimensions, LevelStates};
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::prelude::{Entity, Query, Res, Resource};
use bevy_ecs::system::SystemParam;
use glam::Vec3;
use serde::Deserialize;

#[derive(Resource, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WetnessRules {
    pub rain_sky_light: u8,
}

pub fn is_wet(in_water: bool, raining: bool, rain_exposed: bool) -> bool {
    in_water || (raining && rain_exposed)
}

#[derive(SystemParam)]
pub struct Climate<'w, 's> {
    level: Option<Dimensions<'w, 's>>,
    blocks: Res<'w, BlockRegistry>,
    states: Option<LevelStates<'w, 's>>,
    rules: Res<'w, WetnessRules>,
}

#[derive(SystemParam)]
pub struct Wetness<'w, 's> {
    climate: Climate<'w, 's>,
    bodies: Query<'w, 's, (ActorView, &'static DimensionId)>,
}

impl Wetness<'_, '_> {
    pub fn wet(&self, entity: Entity) -> bool {
        let Ok((actor, dimension)) = self.bodies.get(entity) else {
            return false;
        };
        actor.dimensions().is_some_and(|dimensions| self.climate.at(*dimension, actor.feet(), dimensions.height))
    }
}

impl Climate<'_, '_> {
    pub fn in_water(&self, dimension: DimensionId, feet: Vec3, height: f32) -> bool {
        let Some(level) = self.level.as_ref() else { return false };
        [feet, feet + Vec3::Y * height].into_iter().any(|point| {
            let cell = point.floor().as_ivec3();
            level
                .get_block(dimension, cell.into(), 0)
                .and_then(|block| liquid_of(&self.blocks, block))
                .is_some_and(|found| found.component.liquid_type == LiquidType::WATER)
        })
    }

    pub fn rain_exposed(&self, dimension: DimensionId, feet: Vec3, height: f32) -> bool {
        let (Some(level), Some(state)) = (self.level.as_ref(), self.states.as_ref().and_then(|states| states.state(dimension))) else {
            return false;
        };
        let cell = (feet + Vec3::Y * height).floor().as_ivec3();
        state.weather.is_raining() && level.light(dimension, cell.into()).is_some_and(|light| light.sky >= self.rules.rain_sky_light)
    }

    pub fn at(&self, dimension: DimensionId, feet: Vec3, height: f32) -> bool {
        is_wet(
            self.in_water(dimension, feet, height),
            self.states.as_ref().and_then(|states| states.state(dimension)).is_some_and(|state| state.weather.is_raining()),
            self.rain_exposed(dimension, feet, height),
        )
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
