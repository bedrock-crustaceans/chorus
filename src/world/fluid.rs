use crate::block::tick::{Liquid, liquid_of};
use crate::level::BlockUpdatedMessage;
use crate::level::generator::dimension::Dimension;
use crate::level::level::Level;
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{BlockStage, Blocks};
use crate::world::behavior::{self, BlockBehaviors, NEIGHBOR_OFFSETS, NeighborContext};
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Res, ResMut};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::IVec3;

pub struct FluidPlugin;

impl Plugin for FluidPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BlockBehaviors>()
            .add_systems(bevy_app::Startup, install_hooks)
            .add_systems(Blocks, wake_drained_fluids.in_set(BlockStage::Tick).after(behavior::run_scheduled_ticks));
    }
}

fn install_hooks(mut behaviors: ResMut<BlockBehaviors>) {
    install(&mut behaviors);
}

pub fn install(behaviors: &mut BlockBehaviors) {
    behaviors.on_neighbor_update(wake_on_neighbor_change);
}

pub fn liquid_at(dimension: &Dimension, registry: &BlockRegistry, pos: IVec3) -> Option<Liquid> {
    let block = dimension.get_block(pos.x, pos.y, pos.z, 0)?;
    liquid_of(registry, block)
}

fn wake_on_neighbor_change(context: &mut NeighborContext) {
    let Some(liquid) = liquid_of(context.registry, context.block) else { return };
    let delay = liquid.flow.speed_in(context.dimension.info()).delay;
    context.schedule(context.position, delay);
}

pub fn wake_fluid(dimension: &mut Dimension, registry: &BlockRegistry, pos: IVec3) {
    let Some(liquid) = liquid_at(dimension, registry, pos) else { return };
    let delay = liquid.flow.speed_in(dimension.info()).delay;
    dimension.schedule_block_tick(registry, pos, Some(delay));
}

pub fn wake_drained_fluids(mut reader: MessageReader<BlockUpdatedMessage>, mut level: ResMut<Level>, registry: Res<BlockRegistry>) {
    if reader.is_empty() {
        return;
    }
    for message in reader.read() {
        let Some(dimension) = level.dimension_mut(message.dimension_id) else { continue };
        wake_fluids_around_drain(dimension, &registry, IVec3::new(message.x, message.y, message.z));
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
