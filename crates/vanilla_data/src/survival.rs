use crate::block_id;
use crate::signal::{FACING_DIRECTION, LEVER_MOUNT, TORCH_MOUNT};
use crate::support_kind;
use chorus_block::component::liquid_detection_component::LiquidType;
use chorus_block::component::support_component::SupportFace;
use chorus_block::component::survival_component::{At, Rule};
use chorus_block::orientation::Orientation;
use chorus_block::state::block_state::BlockState;
use chorus_block::state::common::{HANGING, MULTI_FACE_DIRECTION_BITS, UPPER_BLOCK_BIT, VINE_DIRECTION_BITS};
use chorus_core::math::enums::block_face::BlockFace;

const BELOW: At = At::BELOW;
const ABOVE: At = At::ABOVE;
const CORAL_FACING: Orientation = Orientation::Indexed("coral_direction", &[BlockFace::West, BlockFace::East, BlockFace::North, BlockFace::South]);
const DRY: Rule = Rule::Not(&Rule::Fluid { at: At::Here, fluid: None });
const STACKED: Rule = Rule::Itself { at: BELOW };
const UPPER: Rule = Rule::State {
    state: &UPPER_BLOCK_BIT,
    value: BlockState::Bool(true),
};
const AZALEA_GROUND: &[&str] = &[
    block_id::CLAY,
    block_id::COARSE_DIRT,
    block_id::DIRT,
    block_id::DIRT_WITH_ROOTS,
    block_id::FARMLAND,
    block_id::GRASS_BLOCK,
    block_id::MOSS_BLOCK,
    block_id::MUD,
    block_id::MUDDY_MANGROVE_ROOTS,
    block_id::MYCELIUM,
    block_id::PALE_MOSS_BLOCK,
    block_id::PODZOL,
];
const DRY_VEGETATION_GROUND: &[&str] = &[
    block_id::BLACK_TERRACOTTA,
    block_id::BLUE_TERRACOTTA,
    block_id::BROWN_TERRACOTTA,
    block_id::COARSE_DIRT,
    block_id::CYAN_TERRACOTTA,
    block_id::DIRT,
    block_id::DIRT_WITH_ROOTS,
    block_id::FARMLAND,
    block_id::GRASS_BLOCK,
    block_id::GRAY_TERRACOTTA,
    block_id::GREEN_TERRACOTTA,
    block_id::HARDENED_CLAY,
    block_id::LIGHT_BLUE_TERRACOTTA,
    block_id::LIGHT_GRAY_TERRACOTTA,
    block_id::LIME_TERRACOTTA,
    block_id::MAGENTA_TERRACOTTA,
    block_id::MOSS_BLOCK,
    block_id::MUD,
    block_id::MUDDY_MANGROVE_ROOTS,
    block_id::MYCELIUM,
    block_id::ORANGE_TERRACOTTA,
    block_id::PALE_MOSS_BLOCK,
    block_id::PINK_TERRACOTTA,
    block_id::PODZOL,
    block_id::PURPLE_TERRACOTTA,
    block_id::RED_SAND,
    block_id::RED_TERRACOTTA,
    block_id::SAND,
    block_id::SUSPICIOUS_SAND,
    block_id::WHITE_TERRACOTTA,
    block_id::YELLOW_TERRACOTTA,
];
const BAMBOO_GROUND: &[&str] = &[
    block_id::BAMBOO,
    block_id::BAMBOO_SAPLING,
    block_id::COARSE_DIRT,
    block_id::DIRT,
    block_id::DIRT_WITH_ROOTS,
    block_id::GRASS_BLOCK,
    block_id::GRAVEL,
    block_id::MOSS_BLOCK,
    block_id::MUD,
    block_id::MUDDY_MANGROVE_ROOTS,
    block_id::MYCELIUM,
    block_id::PALE_MOSS_BLOCK,
    block_id::PODZOL,
    block_id::RED_SAND,
    block_id::SAND,
    block_id::SUSPICIOUS_GRAVEL,
    block_id::SUSPICIOUS_SAND,
];
const SMALL_DRIPLEAF_GROUND: &[&str] = &[block_id::CLAY, block_id::MOSS_BLOCK];
const BIG_DRIPLEAF_GROUND: &[&str] = &[
    block_id::CLAY,
    block_id::COARSE_DIRT,
    block_id::DIRT,
    block_id::DIRT_WITH_ROOTS,
    block_id::FARMLAND,
    block_id::GRASS_BLOCK,
    block_id::MOSS_BLOCK,
    block_id::MUD,
    block_id::MUDDY_MANGROVE_ROOTS,
    block_id::MYCELIUM,
    block_id::PODZOL,
];
const CACTUS_GROUND: &[&str] = &[block_id::RED_SAND, block_id::SAND, block_id::SUSPICIOUS_SAND];
const SUGAR_CANE_GROUND: &[&str] = &[
    block_id::COARSE_DIRT,
    block_id::DIRT,
    block_id::DIRT_WITH_ROOTS,
    block_id::GRASS_BLOCK,
    block_id::MOSS_BLOCK,
    block_id::MUD,
    block_id::MUDDY_MANGROVE_ROOTS,
    block_id::MYCELIUM,
    block_id::PALE_MOSS_BLOCK,
    block_id::PODZOL,
    block_id::RED_SAND,
    block_id::SAND,
    block_id::SUSPICIOUS_SAND,
];
const VEGETATION_GROUND: &[&str] = &[
    block_id::COARSE_DIRT,
    block_id::DIRT,
    block_id::DIRT_WITH_ROOTS,
    block_id::FARMLAND,
    block_id::GRASS_BLOCK,
    block_id::MOSS_BLOCK,
    block_id::MUD,
    block_id::MUDDY_MANGROVE_ROOTS,
    block_id::MYCELIUM,
    block_id::PALE_MOSS_BLOCK,
    block_id::PODZOL,
];
const WATERLILY_GROUND: &[&str] = &[block_id::FROSTED_ICE, block_id::ICE, block_id::WATER];
const KELP_REFUSED: &[&str] = &[block_id::MAGMA, block_id::SOUL_SAND];
const SEAGRASS_REFUSED: &[&str] = &[
    block_id::ACACIA_FENCE,
    block_id::BAMBOO_FENCE,
    block_id::BIRCH_FENCE,
    block_id::CHERRY_FENCE,
    block_id::CRIMSON_FENCE,
    block_id::DARK_OAK_FENCE,
    block_id::JUNGLE_FENCE,
    block_id::MAGMA,
    block_id::MANGROVE_FENCE,
    block_id::NETHER_BRICK_FENCE,
    block_id::OAK_FENCE,
    block_id::PALE_OAK_FENCE,
    block_id::POPLAR_FENCE,
    block_id::SOUL_SAND,
    block_id::SPRUCE_FENCE,
    block_id::WARPED_FENCE,
];
const PROPAGULE_GROUND: &[&str] = &[
    block_id::CLAY,
    block_id::COARSE_DIRT,
    block_id::DIRT,
    block_id::DIRT_WITH_ROOTS,
    block_id::FARMLAND,
    block_id::GRASS_BLOCK,
    block_id::MOSS_BLOCK,
    block_id::MUD,
    block_id::MUDDY_MANGROVE_ROOTS,
    block_id::MYCELIUM,
    block_id::PALE_MOSS_BLOCK,
    block_id::PODZOL,
];
const PROPAGULE_CEILING: &[&str] = &[block_id::MANGROVE_LEAVES];

pub const FLOOR: Rule = Rule::held(BELOW);
pub const TORCH: Rule = Rule::held(At::Facing(TORCH_MOUNT));
pub const LEVER: Rule = Rule::held(At::Facing(LEVER_MOUNT));
pub const BUTTON: Rule = Rule::held(At::AwayFrom(FACING_DIRECTION));
pub const VINE: Rule = Rule::OnFaces {
    bits: &VINE_DIRECTION_BITS,
    faces: &[BlockFace::South, BlockFace::West, BlockFace::North, BlockFace::East],
    rule: &Rule::Any(&[Rule::needs_as(At::Attached, SupportFace::All, support_kind::CLING), Rule::ItselfOnFace { at: ABOVE }]),
};
pub const MULTIFACE: Rule = Rule::OnFaces {
    bits: &MULTI_FACE_DIRECTION_BITS,
    faces: &[BlockFace::Down, BlockFace::Up, BlockFace::South, BlockFace::West, BlockFace::North, BlockFace::East],
    rule: &Rule::needs_as(At::Attached, SupportFace::All, support_kind::MULTIFACE),
};
pub const SNOW_LAYER: Rule = Rule::needs_as(BELOW, SupportFace::Inner, support_kind::SETTLE);

pub const AZALEA: Rule = Rule::on(AZALEA_GROUND);
pub const DRY_VEGETATION: Rule = Rule::on(DRY_VEGETATION_GROUND);
pub const BAMBOO: Rule = Rule::on(BAMBOO_GROUND);
pub const VEGETATION: Rule = Rule::on(VEGETATION_GROUND);
pub const DOUBLE_VEGETATION: Rule = Rule::Any(&[Rule::All(&[UPPER, STACKED]), Rule::All(&[Rule::Not(&UPPER), VEGETATION])]);
pub const SMALL_DRIPLEAF: Rule = Rule::Any(&[Rule::All(&[UPPER, STACKED]), Rule::All(&[Rule::Not(&UPPER), Rule::on(SMALL_DRIPLEAF_GROUND)])]);
pub const BIG_DRIPLEAF: Rule = Rule::Any(&[STACKED, Rule::on(BIG_DRIPLEAF_GROUND)]);
pub const WATERLILY: Rule = Rule::All(&[Rule::on(WATERLILY_GROUND), DRY]);
pub const MANGROVE_PROPAGULE: Rule = Rule::Any(&[
    Rule::All(&[
        Rule::State {
            state: &HANGING,
            value: BlockState::Bool(true),
        },
        Rule::Named { at: ABOVE, blocks: PROPAGULE_CEILING },
    ]),
    Rule::All(&[
        Rule::Not(&Rule::State {
            state: &HANGING,
            value: BlockState::Bool(true),
        }),
        Rule::on(PROPAGULE_GROUND),
    ]),
]);
pub const SUGAR_CANE: Rule = Rule::Any(&[
    STACKED,
    Rule::All(&[
        Rule::on(SUGAR_CANE_GROUND),
        Rule::From {
            at: BELOW,
            rule: &Rule::AnySide(&Rule::Any(&[
                Rule::Fluid {
                    at: At::Attached,
                    fluid: Some(LiquidType::WATER),
                },
                Rule::Named {
                    at: At::Attached,
                    blocks: &[block_id::FROSTED_ICE],
                },
            ])),
        },
    ]),
]);
pub const CACTUS: Rule = Rule::All(&[
    Rule::Not(&Rule::AnySide(&Rule::Any(&[
        Rule::Solid { at: At::Attached },
        Rule::Fluid {
            at: At::Attached,
            fluid: Some(LiquidType::LAVA),
        },
    ]))),
    Rule::Any(&[STACKED, Rule::on(CACTUS_GROUND)]),
    Rule::Not(&Rule::Fluid { at: ABOVE, fluid: None }),
]);
pub const CACTUS_FLOWER: Rule = Rule::Any(&[Rule::on(&[block_id::CACTUS, block_id::FARMLAND]), Rule::needs(BELOW, SupportFace::Inner)]);
pub const MUSHROOM: Rule = Rule::All(&[DRY, Rule::needs(BELOW, SupportFace::Inner)]);
pub const SEAGRASS: Rule = Rule::All(&[Rule::needs(BELOW, SupportFace::Inner), Rule::Not(&Rule::on(SEAGRASS_REFUSED))]);
pub const KELP: Rule = Rule::All(&[Rule::Any(&[STACKED, Rule::needs_as(BELOW, SupportFace::All, support_kind::ROOT)]), Rule::Not(&Rule::on(KELP_REFUSED))]);
pub const SEA_PICKLE: Rule = Rule::needs(BELOW, SupportFace::Inner);
pub const STURDY_FLOOR: Rule = Rule::needs(BELOW, SupportFace::All);
pub const STURDY_CEILING: Rule = Rule::needs(ABOVE, SupportFace::All);
pub const ANY_FLOOR: Rule = Rule::Not(&Rule::Empty { at: BELOW });
pub const SPORE_BLOSSOM: Rule = Rule::All(&[STURDY_CEILING, DRY]);
pub const PALE_HANGING_MOSS: Rule = Rule::Any(&[
    STURDY_CEILING,
    Rule::Itself { at: ABOVE },
    Rule::Tagged {
        at: ABOVE,
        tags: &["minecraft:leaves"],
    },
]);
pub const CORAL: Rule = STURDY_FLOOR;
pub const WALL_CORAL: Rule = Rule::needs(At::AwayFrom(CORAL_FACING), SupportFace::All);
