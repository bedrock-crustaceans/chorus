use crate::block::component::skull_component::SkullComponent;
use crate::block_edit::{BlockEditStage, BlockPlaced};
use crate::core::math::enums::block_face::BlockFace;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::block_entity::{BlockEntityAt, BlockEntityPlugin, BlockEntitySyncPlugin, Stored};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::Players;
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Component, Query, Res};
use bevy_ecs::schedule::IntoScheduleConfigs;

const SKULL_TYPE: &str = "SkullType";
const ROTATION: &str = "Rotation";
const LEGACY_ROTATION: &str = "Rot";
const MOUTH_MOVING: &str = "MouthMoving";
const MOUTH_TICKS: &str = "MouthTickCount";
const ROTATION_STEPS: f32 = 16.0;
const STEP_DEGREES: f32 = 360.0 / ROTATION_STEPS;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Skull {
    pub kind: i8,
    pub rotation: f32,
    pub mouth_moving: bool,
    pub mouth_ticks: i32,
}

impl Skull {
    pub fn load(component: &SkullComponent, stored: &Stored, _: ()) -> Option<Self> {
        Some(Self::read(component, stored.nbt))
    }

    fn read(component: &SkullComponent, nbt: Option<&nbtx::Compound>) -> Self {
        let blank = Self {
            kind: component.kind,
            ..Self::default()
        };
        let Some(nbt) = nbt else { return blank };
        let byte = |key: &str| match nbt.get(key.as_bytes()) {
            Some(nbtx::Value::Byte(value)) => Some(*value),
            _ => None,
        };
        let rotation = match nbt.get(ROTATION.as_bytes()) {
            Some(nbtx::Value::Float(degrees)) if degrees.is_finite() => *degrees,
            _ => byte(LEGACY_ROTATION).map_or(0.0, |steps| f32::from(steps) * STEP_DEGREES),
        };
        Self {
            kind: byte(SKULL_TYPE).unwrap_or(component.kind),
            rotation,
            mouth_moving: byte(MOUTH_MOVING).is_some_and(|moving| moving != 0),
            mouth_ticks: match nbt.get(MOUTH_TICKS.as_bytes()) {
                Some(nbtx::Value::Int(ticks)) => *ticks,
                _ => 0,
            },
        }
    }

    pub fn save(&self, tag: &mut nbtx::Compound, _: ()) {
        tag.insert(SKULL_TYPE.into(), nbtx::Value::Byte(self.kind));
        tag.insert(ROTATION.into(), nbtx::Value::Float(self.rotation));
        tag.insert(MOUTH_MOVING.into(), nbtx::Value::Byte(self.mouth_moving.into()));
        tag.insert(MOUTH_TICKS.into(), nbtx::Value::Int(self.mouth_ticks));
    }
}

pub struct SkullPlugin;

impl Plugin for SkullPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((BlockEntityPlugin::<SkullComponent, Skull>::new(Skull::load, Skull::save), BlockEntitySyncPlugin::<Skull>::default()))
            .add_systems(Players, turn_placed_skulls.in_set(BlockEditStage::Done));
    }
}

pub fn placed_rotation(yaw: f32) -> f32 {
    (yaw / STEP_DEGREES + 0.5).floor() * STEP_DEGREES
}

pub fn turn_placed_skulls(mut placed: MessageReader<BlockPlaced>, blocks: Res<BlockRegistry>, players: Query<(&DimensionId, &Transform)>, at: BlockEntityAt, mut skulls: Query<&mut Skull>) {
    for message in placed.read() {
        if message.face != BlockFace::Up as i32 || !blocks.has_component::<SkullComponent>(message.block_id) {
            continue;
        }
        let Ok((&dimension, transform)) = players.get(message.entity) else { continue };
        let Some(entity) = at.get(dimension, message.position) else { continue };
        if let Ok(mut skull) = skulls.get_mut(entity) {
            skull.rotation = placed_rotation(transform.rotation.y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: SkullComponent = SkullComponent { kind: 3 };

    fn loaded(nbt: Option<&nbtx::Compound>) -> Skull {
        Skull::read(&HEAD, nbt)
    }

    #[test]
    fn a_placed_head_turns_with_the_player_in_sixteen_steps() {
        for (yaw, rotation) in [(0.0, 0.0), (90.0, 90.0), (-90.0, -90.0), (179.0, 180.0), (30.0, 22.5)] {
            assert_eq!(placed_rotation(yaw), rotation, "{yaw}");
        }
    }

    #[test]
    fn a_head_keeps_its_rotation_and_reads_the_old_steps() {
        let skull = Skull {
            kind: 3,
            rotation: -67.5,
            mouth_moving: true,
            mouth_ticks: 4,
        };
        let mut tag = nbtx::Compound::new();
        skull.save(&mut tag, ());
        assert_eq!(loaded(Some(&tag)), skull);

        let mut old = nbtx::Compound::new();
        old.insert(LEGACY_ROTATION.into(), nbtx::Value::Byte(4));
        assert_eq!(loaded(Some(&old)).rotation, 90.0);
        assert_eq!(loaded(None), Skull { kind: 3, ..Skull::default() });
    }
}
