use crate::actor::query::ActorView;
use crate::block::component::placement_component::PlacementComponent;
use crate::block::placement::{Placer, orient};
use crate::block_edit::{BlockActionKind, BlockEdit, RejectReason};
use crate::core::math::enums::block_face::BlockFace;
use crate::level::{DimensionAccess, Dimensions};
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Query, Res};

pub fn orient_placement(mut edit: On<BlockEdit>, registry: Res<BlockRegistry>, level: Dimensions, players: Query<ActorView>) {
    if edit.kind != BlockActionKind::Place || !registry.has_component::<PlacementComponent>(edit.block_id) {
        return;
    }
    let (Ok(actor), Ok(clicked)) = (players.get(edit.entity), BlockFace::from_index(edit.face as usize)) else {
        return;
    };
    let rotation = actor.transform.rotation;
    let placer = Placer::new(clicked, edit.position, actor.feet(), actor.dimensions().unwrap_or_default().height, rotation.y, rotation.x);
    let dimension = edit.dimension;
    match orient(&registry, edit.block_id, &placer, |cell| level.get_block(dimension, cell.into(), 0)) {
        Some(block) => edit.block_id = block,
        None => edit.reject(RejectReason::Unsupported),
    }
}
