pub use chorus_game::world::fluid::*;

use crate::block::component::liquid_component::{Liquid, liquid_of};
use crate::level::BlockUpdated;
use crate::level::generator::dimension::Dimension;
use crate::level::{DimensionAccessMut, DimensionsMut};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{BlockStage, Blocks};
use crate::world::behavior::{self, NEIGHBOR_OFFSETS, NeighborContext, NeighborReactions};
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::Res;
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::IVec3;

pub struct FluidPlugin;

impl Plugin for FluidPlugin {
    fn build(&self, app: &mut App) {
        install(&mut app.world_mut().get_resource_or_init::<NeighborReactions>());
        app.add_systems(Blocks, wake_drained_fluids.in_set(BlockStage::Tick).after(behavior::BlockTickSystems));
    }
}

pub fn install(reactions: &mut NeighborReactions) {
    reactions.register(chorus_vanilla_data::neighbor::WAKE_FLUID, wake_on_neighbor_change);
}

pub fn liquid_at<'a>(dimension: &Dimension, registry: &'a BlockRegistry, pos: IVec3) -> Option<Liquid<'a>> {
    let block = dimension.get_block(pos.into(), 0)?;
    liquid_of(registry, block)
}

fn wake_on_neighbor_change(context: &mut NeighborContext) {
    let Some(liquid) = liquid_of(context.registry, context.block) else { return };
    let delay = liquid.component.speed_in(context.dimension.info()).delay;
    context.schedule(delay);
}

pub fn wake_fluid(dimension: &mut Dimension, registry: &BlockRegistry, pos: IVec3) {
    let Some(block) = dimension.get_block(pos.into(), 0) else { return };
    let Some(liquid) = liquid_of(registry, block) else { return };
    let delay = liquid.component.speed_in(dimension.info()).delay;
    dimension.schedule_block_tick(registry, pos, block, delay, 0);
}

pub fn wake_drained_fluids(mut reader: MessageReader<BlockUpdated>, mut level: DimensionsMut, registry: Res<BlockRegistry>) {
    if reader.is_empty() {
        return;
    }
    for message in reader.read() {
        let Some(dimension) = level.dimension_mut(message.dimension) else { continue };
        wake_fluids_around_drain(dimension, &registry, IVec3::from(message.pos));
    }
}

pub fn wake_fluids_around_drain(dimension: &mut Dimension, registry: &BlockRegistry, position: IVec3) {
    if liquid_at(dimension, registry, position).is_some() {
        return;
    }
    for offset in NEIGHBOR_OFFSETS {
        wake_fluid(dimension, registry, position + offset);
    }
}
