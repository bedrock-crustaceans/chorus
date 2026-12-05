use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::attachment_component::AttachmentComponent;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::collision_boxes_component::CollisionBoxesComponent;
use crate::component::placement_filter_component::PlacementFilterComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::support_component::{SupportComponent, SupportFaces};
use crate::component::transparent_component::TransparentComponent;
use chorus_core::math::enums::block_face::BlockFace;
use glam::{IVec3, Vec3};

pub fn is_solid_full_cube(registry: &BlockRegistry, block: BlockId) -> bool {
    let Some(components) = registry.get_components(block) else {
        return true;
    };
    let solid = components.get::<SolidComponent>().is_none_or(|component| component.solid);
    let opaque = components.get::<TransparentComponent>().is_none_or(|component| !component.transparent);
    let full_cube = match components.get::<CollisionBoxesComponent>() {
        Some(boxes) => boxes.volumes.iter().any(|volume| volume.size.cmpge(Vec3::ONE).all()),
        None => components
            .get::<CollisionBoxComponent>()
            .is_none_or(|component| component.enabled && component.size.cmpge(Vec3::ONE).all()),
    };
    solid && opaque && full_cube
}

pub fn holds(registry: &BlockRegistry, block: BlockId, face: BlockFace) -> bool {
    match registry.component::<SupportComponent>(block).map(|support| support.faces) {
        Some(SupportFaces::All) => true,
        Some(SupportFaces::Top) => face == BlockFace::Up,
        Some(SupportFaces::None) | None => is_solid_full_cube(registry, block),
    }
}

pub fn attached_side(registry: &BlockRegistry, block: BlockId) -> Option<BlockFace> {
    let attachment = registry.component::<AttachmentComponent>(block)?;
    attachment.side_of(registry.get_permutation(block)?)
}

pub fn is_supported(registry: &BlockRegistry, block: BlockId, position: IVec3, block_at: impl Fn(IVec3) -> Option<BlockId>) -> bool {
    let attached = attached_side(registry, block).is_none_or(|side| block_at(side.step(position)).is_none_or(|support| holds(registry, support, side.get_opposite())));
    attached
        && registry.component::<PlacementFilterComponent>(block).is_none_or(|filter| {
            let Some(own) = registry.get_permutation(block).map(|permutation| permutation.get_identifier()) else {
                return true;
            };
            filter.faces().any(|face| {
                block_at(position - face.normal()).is_none_or(|support| {
                    registry.get_permutation(support).is_some_and(|permutation| {
                        let identifier = permutation.get_identifier();
                        filter.supported_by(own, face, identifier) || (filter.sturdy && !filter.denies(identifier) && holds(registry, support, face.block_face()))
                    })
                })
            })
        })
}
