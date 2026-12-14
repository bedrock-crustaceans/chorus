use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::attachment_component::{Attachment, AttachmentComponent};
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::collision_boxes_component::CollisionBoxesComponent;
use crate::component::placement_filter_component::{PlacementFace, PlacementFilterComponent};
use crate::component::solid_component::SolidComponent;
use crate::component::support_component::{SupportComponent, SupportFace, SupportKind};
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

pub fn face_support(registry: &BlockRegistry, block: BlockId, face: BlockFace) -> Option<SupportFace> {
    match registry.component::<SupportComponent>(block) {
        Some(support) => support.face(face),
        None => is_solid_full_cube(registry, block).then_some(SupportFace::All),
    }
}

pub fn holds(registry: &BlockRegistry, block: BlockId, face: BlockFace) -> bool {
    face_support(registry, block, face).is_some()
}

pub fn holds_need(registry: &BlockRegistry, block: BlockId, face: BlockFace, need: SupportFace) -> bool {
    face_support(registry, block, face).is_some_and(|own| own.holds(need))
}

pub fn anchor_holds(registry: &BlockRegistry, need: Option<SupportFace>, kind: Option<&SupportKind>, anchor: BlockId, face: BlockFace) -> bool {
    if let (Some(kind), Some(support)) = (kind, registry.component::<SupportComponent>(anchor)) {
        if support.rejects(kind) {
            return false;
        }
        if support.accepts(kind) {
            return true;
        }
    }
    match need {
        Some(need) => holds_need(registry, anchor, face, need),
        None => holds(registry, anchor, face),
    }
}

pub fn supports(registry: &BlockRegistry, filter: &PlacementFilterComponent, own: &str, face: PlacementFace, support: BlockId) -> bool {
    registry.get_permutation(support).is_some_and(|permutation| {
        let identifier = permutation.get_identifier();
        if filter.supported_by(own, face, identifier) {
            return true;
        }
        if filter.denies(identifier) || (filter.support.is_none() && filter.kind.is_none()) {
            return false;
        }
        anchor_holds(registry, filter.support, filter.kind.as_ref(), support, face.block_face())
    })
}

pub fn held_faces(registry: &BlockRegistry, block: BlockId, position: IVec3, block_at: impl Fn(IVec3) -> Option<BlockId>) -> Option<i32> {
    let attachment = registry.component::<AttachmentComponent>(block)?;
    let Attachment::Faces { faces, .. } = attachment.attachment else {
        return None;
    };
    let permutation = registry.get_permutation(block)?;
    let current = attachment.face_bits(permutation)?;
    let above = block_at(position + IVec3::Y)
        .and_then(|above| registry.get_permutation(above))
        .filter(|above| above.get_identifier() == permutation.get_identifier());
    let mut held = current;
    for (bit, face) in faces.iter().enumerate() {
        let mask = 1 << bit;
        if current & mask == 0 {
            continue;
        }
        let anchored = block_at(face.step(position)).is_none_or(|anchor| anchor_holds(registry, attachment.need, attachment.kind.as_ref(), anchor, face.get_opposite()));
        let hanging = attachment.hangs && above.and_then(|above| attachment.face_bits(above)).is_some_and(|bits| bits & mask != 0);
        if !anchored && !hanging {
            held &= !mask;
        }
    }
    Some(held)
}

pub fn attached_side(registry: &BlockRegistry, block: BlockId) -> Option<BlockFace> {
    let attachment = registry.component::<AttachmentComponent>(block)?;
    attachment.side_of(registry.get_permutation(block)?)
}

pub fn is_supported(registry: &BlockRegistry, block: BlockId, position: IVec3, block_at: impl Fn(IVec3) -> Option<BlockId>) -> bool {
    if let Some(held) = held_faces(registry, block, position, &block_at) {
        return held != 0;
    }
    let attachment = registry.component::<AttachmentComponent>(block);
    let attached = attached_side(registry, block).is_none_or(|side| {
        block_at(side.step(position)).is_none_or(|support| attachment.is_some_and(|attachment| anchor_holds(registry, attachment.need, attachment.kind.as_ref(), support, side.get_opposite())))
    });
    attached
        && registry.component::<PlacementFilterComponent>(block).is_none_or(|filter| {
            let Some(own) = registry.get_permutation(block).map(|permutation| permutation.get_identifier()) else {
                return true;
            };
            filter
                .faces()
                .any(|face| block_at(position - face.normal()).is_none_or(|support| supports(registry, filter, own, face, support)))
        })
}
