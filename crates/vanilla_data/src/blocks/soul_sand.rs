use crate::block_id;
use crate::tick::SOUL_SAND_UPDATE;
use atomicow::CowArc;
use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::explosion_resistance_component::ExplosionResistanceComponent;
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::mineable_component::MineableComponent;
use chorus_block::component::movement_component::MovementComponent;
use chorus_block::component::note_instrument_component::{Instrument, NoteInstrumentComponent};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::component::support_component::SupportComponent;
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::const_block;
use chorus_block::tick::{ColumnDrag, FeedsBubbleColumn};
use glam::Vec3;

pub static SOUL_SAND: BlockDefinition = const_block! {
    identifier: block_id::SOUL_SAND,
    states: [],
    components: [
        ExplosionResistanceComponent { resistance: 0.5 },
        FeedsBubbleColumn {
            column: CowArc::Static(block_id::BUBBLE_COLUMN),
            drag: ColumnDrag::Up,
        },
        SOUL_SAND_UPDATE,
        MovementComponent {
            ground_speed_friction_scale: 1.225,
            soul_speed_surface: true,
            ..MovementComponent::DEFAULT
        },
        NoteInstrumentComponent { instrument: Instrument::CowBell },
        CollisionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.875, 1.0)),
        MapColorComponent { r: 102, g: 76, b: 51, a: 255 },
        MineableComponent::hardness(0.5),
        TagsComponent::new(&[CowArc::Static("minecraft:is_shovel_item_destructible")]),
        SupportComponent::ALL,
        SelectionBoxComponent::full(),
    ],
    permutations: [],
};
