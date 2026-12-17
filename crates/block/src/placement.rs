use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::placement_component::{Facing, PlacementComponent, Tilt};
use crate::support::is_supported;
use chorus_core::math::enums::block_face::BlockFace;
use glam::{IVec3, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevation {
    Level,
    BelowFeet,
    AboveHead,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placer {
    pub position: IVec3,
    pub clicked: BlockFace,
    pub yaw: f32,
    pub pitch: f32,
    pub elevation: Elevation,
}

impl Placer {
    pub fn new(clicked: BlockFace, position: IVec3, feet: Vec3, height: f32, yaw: f32, pitch: f32) -> Self {
        let near = (feet.x.floor() as i32 - position.x).abs() < 2 && (feet.z.floor() as i32 - position.z).abs() < 2;
        let elevation = if !near {
            Elevation::Level
        } else if (position.y as f32) < feet.y {
            Elevation::BelowFeet
        } else if feet.y + height < position.y as f32 {
            Elevation::AboveHead
        } else {
            Elevation::Level
        };
        Self {
            position,
            clicked,
            yaw,
            pitch,
            elevation,
        }
    }

    fn toward_player(&self, tilt: Tilt) -> BlockFace {
        let level = BlockFace::from_yaw(self.yaw).get_opposite();
        match (tilt, self.elevation) {
            (Tilt::Flat, _) | (Tilt::Height | Tilt::InvertedHeight, Elevation::Level) => level,
            (Tilt::Pitch, _) => BlockFace::from_pitch_and_yaw(self.pitch, self.yaw).get_opposite(),
            (Tilt::Height, Elevation::BelowFeet) | (Tilt::InvertedHeight, Elevation::AboveHead) => BlockFace::Up,
            (Tilt::Height, Elevation::AboveHead) | (Tilt::InvertedHeight, Elevation::BelowFeet) => BlockFace::Down,
        }
    }

    fn facing(&self, facing: Facing) -> Option<BlockFace> {
        let clicked = self.clicked;
        match facing {
            Facing::ClickedFace => Some(clicked),
            Facing::ClickedSide | Facing::ClickedSideOrAnySupportedSide => clicked.is_horizontal().then_some(clicked),
            Facing::TowardClicked | Facing::TowardClickedAlongPlayer | Facing::TowardClickedOrSupported => Some(clicked.get_opposite()),
            Facing::TowardClickedSide => clicked.is_horizontal().then_some(clicked.get_opposite()),
            Facing::TowardClickedSideOrDown if clicked.is_horizontal() => Some(clicked.get_opposite()),
            Facing::TowardClickedSideOrDown => Some(BlockFace::Down),
            Facing::TowardPlayer(tilt) => Some(self.toward_player(tilt)),
        }
    }

    fn variant(&self, facing: Facing) -> usize {
        let across = matches!(BlockFace::from_yaw(self.yaw), BlockFace::North | BlockFace::South);
        usize::from(facing == Facing::TowardClickedAlongPlayer && !self.clicked.is_horizontal() && across)
    }
}

pub fn orient(registry: &BlockRegistry, block: BlockId, placer: &Placer, block_at: impl Fn(IVec3) -> Option<BlockId>) -> Option<BlockId> {
    let Some(placement) = registry.component::<PlacementComponent>(block) else {
        return Some(block);
    };
    let face = placer.facing(placement.facing)?;
    let preferred = turned(registry, block, placement, face, placer.variant(placement.facing)).unwrap_or(block);
    let fallback_faces: Vec<BlockFace> = match placement.facing {
        Facing::TowardClickedOrSupported => placement.orientation.faces(),
        Facing::ClickedSideOrAnySupportedSide => placement.orientation.faces().into_iter().filter(|face| face.is_horizontal()).collect(),
        _ => return Some(preferred),
    };
    if is_supported(registry, preferred, placer.position, &block_at) {
        return Some(preferred);
    }
    let supported = fallback_faces
        .into_iter()
        .filter_map(|face| turned(registry, block, placement, face, 0))
        .find(|&candidate| is_supported(registry, candidate, placer.position, &block_at));
    Some(supported.unwrap_or(preferred))
}

fn turned(registry: &BlockRegistry, block: BlockId, placement: &PlacementComponent, face: BlockFace, variant: usize) -> Option<BlockId> {
    let permutation = registry.get_permutation(block)?;
    if placement.facing != Facing::TowardClickedAlongPlayer && placement.orientation.facing(permutation) == Some(face) {
        return Some(block);
    }
    let state = placement.orientation.state();
    let value = placement.orientation.value_for(face, variant, permutation.get_state_value(state)?)?;
    registry.with_state(block, state, value)
}
