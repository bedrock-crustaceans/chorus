use crate::BlockId;
use crate::block_registry::BlockRegistry;
use crate::component::placed_state_component::PlacedStateComponent;
use crate::component::placement_component::{Facing, PlacementComponent, Tilt, Turn};
use crate::component::stacking_component::StackingComponent;
use crate::component::wall_variant_component::WallVariantComponent;
use crate::stacking::first_face;
use crate::support::{holds, is_supported};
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
    pub click_height: f32,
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
            click_height: 0.0,
            yaw,
            pitch,
            elevation,
        }
    }

    pub fn clicking_at(mut self, click_position: Vec3) -> Self {
        self.click_height = click_position.y;
        self
    }

    fn clicked_half(&self) -> BlockFace {
        match self.clicked {
            BlockFace::Down => BlockFace::Up,
            BlockFace::Up => BlockFace::Down,
            _ if self.click_height > 0.5 => BlockFace::Up,
            _ => BlockFace::Down,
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
            Facing::ClickedFace | Facing::ClickedFaceOrSpan => Some(clicked),
            Facing::ClickedFaceExceptDown => (clicked != BlockFace::Down).then_some(clicked),
            Facing::ClickedHalf => Some(self.clicked_half()),
            Facing::ClickedSide | Facing::ClickedSideOrAnySupportedSide => clicked.is_horizontal().then_some(clicked),
            Facing::ClickedSideOrTowardPlayer if clicked.is_horizontal() => Some(clicked),
            Facing::ClickedSideOrTowardPlayer => Some(self.toward_player(Tilt::Flat)),
            Facing::TowardClicked | Facing::TowardClickedAlongPlayer | Facing::TowardClickedOrSupported => Some(clicked.get_opposite()),
            Facing::TowardClickedSide => clicked.is_horizontal().then_some(clicked.get_opposite()),
            Facing::TowardClickedSideOrDown if clicked.is_horizontal() => Some(clicked.get_opposite()),
            Facing::TowardClickedSideOrDown => Some(BlockFace::Down),
            Facing::TowardPlayer(tilt) => Some(self.toward_player(tilt)),
            Facing::AwayFromPlayer => Some(BlockFace::from_yaw(self.yaw)),
            Facing::AlongPlayer if self.looks_north_or_south() => Some(BlockFace::North),
            Facing::AlongPlayer => Some(BlockFace::East),
            Facing::LeftOfPlayer => Some(BlockFace::from_yaw(self.yaw).rotate_y_ccw()),
        }
    }

    fn looks_north_or_south(&self) -> bool {
        matches!(BlockFace::from_yaw(self.yaw), BlockFace::North | BlockFace::South)
    }

    fn variant(&self, registry: &BlockRegistry, facing: Facing, block_at: &impl Fn(IVec3) -> Option<BlockId>) -> Option<usize> {
        match facing {
            Facing::TowardClickedAlongPlayer => Some(usize::from(!self.clicked.is_horizontal() && self.looks_north_or_south())),
            Facing::ClickedFaceOrSpan => {
                let spans = self.clicked.is_horizontal() && block_at(self.clicked.step(self.position)).is_some_and(|across| holds(registry, across, self.clicked.get_opposite()));
                Some(usize::from(spans))
            }
            Facing::TowardPlayer(_) => {
                let toward = self.toward_player(Tilt::Flat);
                BlockFace::HORIZONTAL.iter().position(|face| *face == toward)
            }
            _ => None,
        }
    }
}

pub fn orient(registry: &BlockRegistry, block: BlockId, placer: &Placer, block_at: impl Fn(IVec3) -> Option<BlockId>) -> Option<BlockId> {
    let block = placed_as(registry, block, placer.clicked);
    if let Some(StackingComponent::Faces) = registry.component::<StackingComponent>(block) {
        return Some(first_face(registry, block, placer.position, placer.clicked, &block_at).unwrap_or(block));
    }
    let Some(placement) = registry.component::<PlacementComponent>(block) else {
        return Some(block);
    };
    let turned = turn(registry, block, &placement.turn, placer, &block_at)?;
    match &placement.second {
        Some(second) => turn(registry, turned, second, placer, &block_at),
        None => Some(turned),
    }
}

fn placed_as(registry: &BlockRegistry, block: BlockId, clicked: BlockFace) -> BlockId {
    let block = registry
        .component::<WallVariantComponent>(block)
        .filter(|_| clicked.is_horizontal())
        .and_then(|wall| registry.get_block_id(&wall.block))
        .unwrap_or(block);
    registry
        .component::<PlacedStateComponent>(block)
        .and_then(|placed| registry.with_state(block, &placed.state, placed.value.clone()))
        .unwrap_or(block)
}

fn turn(registry: &BlockRegistry, block: BlockId, turn: &Turn, placer: &Placer, block_at: &impl Fn(IVec3) -> Option<BlockId>) -> Option<BlockId> {
    let face = placer.facing(turn.facing)?;
    let preferred = turned(registry, block, turn, face, placer.variant(registry, turn.facing, block_at)).unwrap_or(block);
    let fallback_faces: Vec<BlockFace> = match turn.facing {
        Facing::TowardClickedOrSupported => turn.orientation.faces(),
        Facing::ClickedSideOrAnySupportedSide => turn.orientation.faces().into_iter().filter(|face| face.is_horizontal()).collect(),
        _ => return Some(preferred),
    };
    if is_supported(registry, preferred, placer.position, block_at) {
        return Some(preferred);
    }
    let supported = fallback_faces
        .into_iter()
        .filter_map(|face| turned(registry, block, turn, face, None))
        .find(|&candidate| is_supported(registry, candidate, placer.position, block_at));
    Some(supported.unwrap_or(preferred))
}

fn turned(registry: &BlockRegistry, block: BlockId, turn: &Turn, face: BlockFace, variant: Option<usize>) -> Option<BlockId> {
    let permutation = registry.get_permutation(block)?;
    if variant.is_none() && turn.orientation.facing(permutation) == Some(face) {
        return Some(block);
    }
    let state = turn.orientation.state();
    let value = turn.orientation.value_for(face, variant.unwrap_or(0), permutation.get_state_value(state)?)?;
    registry.with_state(block, state, value)
}
