use crate::block::BlockId;
use crate::block::state::block_state::BlockState;
use crate::block_edit::block_use::BlockUsed;
use crate::entity::components::transform::Transform;
use crate::level::{BlockUpdated, DimensionAccess, DimensionAccessMut, DimensionsMut, LevelSoundRequest};
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::hunger::{Hunger, MAX_FOOD};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{PlayerStage, Players};
use crate::world::behavior::BlockUpdates;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Query, Res, ResMut, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use chorus_vanilla_data::block_id;

const BITES: &str = "bite_counter";
const LAST_BITE: i32 = 6;
const NUTRITION: f32 = 2.0;
const SATURATION: f32 = 0.4;
const BURP: &str = "burp";

/// The block left after one more slice, or `None` when `block` is not a cake.
pub fn bitten(registry: &BlockRegistry, block: BlockId) -> Option<BlockId> {
    let permutation = registry.get_permutation(block)?;
    if permutation.get_identifier() != block_id::CAKE {
        return None;
    }
    let BlockState::Int(bites) = permutation.get_state_value(BITES)? else {
        return None;
    };
    if *bites >= LAST_BITE {
        return Some(registry.air());
    }
    registry.get_block_id_with_states(block_id::CAKE, &[(BITES, BlockState::Int(bites + 1))])
}

type Guest = (&'static mut Hunger, &'static Gamemode, &'static Transform);

#[allow(clippy::too_many_arguments)]
pub fn eat_cake(
    mut uses: MessageReader<BlockUsed>,
    registry: Res<BlockRegistry>,
    mut level: DimensionsMut,
    mut players: Query<Guest, Without<Dead>>,
    mut updates: ResMut<BlockUpdates>,
    mut block_writer: MessageWriter<BlockUpdated>,
    mut sounds: MessageWriter<LevelSoundRequest>,
    mut commands: Commands,
) {
    for used in uses.read() {
        let Some(left) = level.get_block(used.dimension, used.position.into(), 0).and_then(|block| bitten(&registry, block)) else {
            continue;
        };
        let Ok((mut hunger, gamemode, transform)) = players.get_mut(used.entity) else { continue };
        let hungry = match gamemode {
            Gamemode::Creative => true,
            Gamemode::Spectator => false,
            _ => hunger.food < MAX_FOOD,
        };
        if !hungry {
            continue;
        }
        let before = hunger.levels();
        hunger.eat(NUTRITION, SATURATION);
        hunger.review_change(used.entity, before, &mut commands);
        level.set_block(used.dimension, used.position.into(), 0, left, &mut block_writer);
        updates.notify(used.dimension, used.position);
        sounds.write(LevelSoundRequest {
            dimension: used.dimension,
            name: BURP.into(),
            position: transform.position,
            data: -1,
            source: None,
        });
    }
}

pub struct CakePlugin;

impl Plugin for CakePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Players, eat_cake.in_set(PlayerStage::Act));
    }
}
