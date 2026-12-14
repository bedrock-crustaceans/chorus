use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::collision_box_component::CollisionBoxComponent;
use crate::component::collision_boxes_component::CollisionBoxesComponent;
use crate::component::fluid_component::FluidComponent;
use crate::component::liquid_detection_component::LiquidType;
use crate::component::obstacle_component::ObstacleComponent;
use crate::component::solid_component::SolidComponent;
use crate::component::support_component::{SupportComponent, SupportFace, SupportFaces, SupportKind};
use crate::component::survival_component::{At, Rule, SurvivalComponent};
use crate::component::tags_component::TagsComponent;
use crate::component::transparent_component::TransparentComponent;
use crate::orientation::Orientation;
use crate::state::block_state::{BlockState, BlockStateDefinition};
use crate::survival::{self, Surroundings, survives};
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
        None => (registry.component::<ObstacleComponent>(block).copied().unwrap_or_default() == ObstacleComponent::FULL).then_some(SupportFace::All),
    }
}

pub fn holds(registry: &BlockRegistry, block: BlockId, face: BlockFace) -> bool {
    face_support(registry, block, face).is_some()
}

pub fn holds_need(registry: &BlockRegistry, block: BlockId, face: BlockFace, need: SupportFace) -> bool {
    face_support(registry, block, face).is_some_and(|own| own.holds(need))
}

pub fn anchor_faces(registry: &BlockRegistry, block: BlockId) -> SupportFaces {
    let mut faces = SupportFaces::NONE;
    for face in BlockFace::ALL {
        if let Some(support) = face_support(registry, block, face) {
            faces = faces.with(face, support);
        }
    }
    faces
}

pub fn anchor_holds(registry: &BlockRegistry, need: Option<SupportFace>, kind: Option<&SupportKind>, anchor: BlockId, face: BlockFace) -> bool {
    let kinds = registry.component::<SupportComponent>(anchor).map_or(&[][..], |support| &support.kinds[..]);
    faces_hold(anchor_faces(registry, anchor), kinds, face, need, kind)
}

pub fn faces_hold(faces: SupportFaces, kinds: &[(SupportKind, SupportFaces)], face: BlockFace, need: Option<SupportFace>, kind: Option<&SupportKind>) -> bool {
    match kind {
        Some(kind) => kind_holds(faces, kinds, face, need, kind),
        None => meets(faces, face, need),
    }
}

fn kind_holds(faces: SupportFaces, kinds: &[(SupportKind, SupportFaces)], face: BlockFace, need: Option<SupportFace>, kind: &SupportKind) -> bool {
    if let Some((_, own)) = kinds.iter().find(|(own, _)| own == kind) {
        return meets(*own, face, need);
    }
    if kind.refines().is_empty() {
        return meets(faces, face, need);
    }
    kind.refines().iter().all(|base| kind_holds(faces, kinds, face, need, base))
}

fn meets(faces: SupportFaces, face: BlockFace, need: Option<SupportFace>) -> bool {
    faces.face(face).is_some_and(|own| need.is_none_or(|need| own.holds(need)))
}

pub struct RegistrySurroundings<'a, F> {
    pub registry: &'a BlockRegistry,
    pub block_at: F,
}

impl<F: Fn(IVec3) -> Option<BlockId>> Surroundings for RegistrySurroundings<'_, F> {
    type Block = BlockId;

    fn block(&self, position: IVec3) -> Option<BlockId> {
        (self.block_at)(position)
    }

    fn same_block(&self, a: BlockId, b: BlockId) -> bool {
        self.registry.same_block_type(a, b)
    }

    fn named(&self, block: BlockId, names: &[&str]) -> bool {
        self.registry.get_permutation(block).is_some_and(|permutation| names.contains(&permutation.get_identifier()))
    }

    fn tagged(&self, block: BlockId, tag: &str) -> bool {
        self.registry.component::<TagsComponent>(block).is_some_and(|tags| tags.has(tag))
    }

    fn held(&self, anchor: BlockId, face: BlockFace, need: Option<SupportFace>, kind: Option<&SupportKind>) -> bool {
        anchor_holds(self.registry, need, kind, anchor, face)
    }

    fn fluid(&self, _position: IVec3, block: BlockId) -> Option<LiquidType> {
        self.registry.component::<FluidComponent>(block).map(|fluid| fluid.liquid_type)
    }

    fn solid(&self, block: BlockId) -> bool {
        self.registry.component::<SolidComponent>(block).is_none_or(|component| component.solid)
    }

    fn empty(&self, block: BlockId) -> bool {
        block == self.registry.air()
    }

    fn state(&self, block: BlockId, state: &BlockStateDefinition) -> Option<BlockState> {
        self.registry.get_permutation(block)?.get_states().get(state.identifier().as_ref()).cloned()
    }

    fn facing(&self, block: BlockId, orientation: Orientation) -> Option<BlockFace> {
        orientation.facing(self.registry.get_permutation(block)?)
    }
}

pub fn is_supported(registry: &BlockRegistry, block: BlockId, position: IVec3, block_at: impl Fn(IVec3) -> Option<BlockId>) -> bool {
    registry
        .component::<SurvivalComponent>(block)
        .is_none_or(|survival| survives(&RegistrySurroundings { registry, block_at }, &survival.rule, block, position))
}

pub fn held_faces(registry: &BlockRegistry, block: BlockId, position: IVec3, block_at: impl Fn(IVec3) -> Option<BlockId>) -> Option<(&'static BlockStateDefinition, i32)> {
    let survival = registry.component::<SurvivalComponent>(block)?;
    survival::held_faces(&RegistrySurroundings { registry, block_at }, &survival.rule, block, position)
}

pub fn attached_side(registry: &BlockRegistry, block: BlockId) -> Option<BlockFace> {
    let survival = registry.component::<SurvivalComponent>(block)?;
    let permutation = registry.get_permutation(block)?;
    match survival.rule {
        Rule::Held { at: At::Face(face), .. } => Some(face),
        Rule::Held { at: At::Facing(orientation), .. } => orientation.facing(permutation),
        Rule::Held { at: At::AwayFrom(orientation), .. } => orientation.facing(permutation).map(|face| face.get_opposite()),
        _ => None,
    }
}
