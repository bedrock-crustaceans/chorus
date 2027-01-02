use crate::block_id;
use crate::orientation::{BLOCK_FACE, DIRECTION, FACING_DIRECTION, LEVER_MOUNT, TORCH_MOUNT};
use crate::support_kind;
use atomicow::CowArc;
use chorus_block::component::liquid_detection_component::LiquidType;
use chorus_block::component::support_component::SupportFace;
use chorus_block::component::survival_component::{At, Rule};
use chorus_block::orientation::Orientation;
use chorus_block::state::block_state::BlockState;
use chorus_block::state::common::{self, BIG_DRIPLEAF_HEAD, HANGING, MULTI_FACE_DIRECTION_BITS, RAIL_DIRECTION_10, UPPER_BLOCK_BIT, VINE_DIRECTION_BITS};
use chorus_core::math::enums::block_face::BlockFace;

macro_rules! raised_side {
    ($direction:expr, $face:expr) => {
        Rule::Any(CowArc::Static(&[
            Rule::Not(CowArc::Static(&Rule::State {
                state: CowArc::Static(&RAIL_DIRECTION_10),
                value: BlockState::Int($direction),
            })),
            Rule::held(At::Beside($face)),
        ]))
    };
}

const BELOW: At = At::BELOW;
const ABOVE: At = At::ABOVE;
const CORAL_FACING: Orientation = Orientation::Indexed(
    CowArc::Static("coral_direction"),
    CowArc::Static(&[BlockFace::West, BlockFace::East, BlockFace::North, BlockFace::South]),
);
const DRY: Rule = Rule::Not(CowArc::Static(&Rule::Fluid { at: At::Here, fluid: None }));
const STACKED: Rule = Rule::Itself { at: BELOW };
const UPPER: Rule = Rule::State {
    state: CowArc::Static(&UPPER_BLOCK_BIT),
    value: BlockState::Bool(true),
};
const AZALEA_GROUND: &[CowArc<'static, str>] = &[
    CowArc::Static(block_id::CLAY),
    CowArc::Static(block_id::COARSE_DIRT),
    CowArc::Static(block_id::DIRT),
    CowArc::Static(block_id::DIRT_WITH_ROOTS),
    CowArc::Static(block_id::FARMLAND),
    CowArc::Static(block_id::GRASS_BLOCK),
    CowArc::Static(block_id::MOSS_BLOCK),
    CowArc::Static(block_id::MUD),
    CowArc::Static(block_id::MUDDY_MANGROVE_ROOTS),
    CowArc::Static(block_id::MYCELIUM),
    CowArc::Static(block_id::PALE_MOSS_BLOCK),
    CowArc::Static(block_id::PODZOL),
];
const DRY_VEGETATION_GROUND: &[CowArc<'static, str>] = &[
    CowArc::Static(block_id::BLACK_TERRACOTTA),
    CowArc::Static(block_id::BLUE_TERRACOTTA),
    CowArc::Static(block_id::BROWN_TERRACOTTA),
    CowArc::Static(block_id::COARSE_DIRT),
    CowArc::Static(block_id::CYAN_TERRACOTTA),
    CowArc::Static(block_id::DIRT),
    CowArc::Static(block_id::DIRT_WITH_ROOTS),
    CowArc::Static(block_id::FARMLAND),
    CowArc::Static(block_id::GRASS_BLOCK),
    CowArc::Static(block_id::GRAY_TERRACOTTA),
    CowArc::Static(block_id::GREEN_TERRACOTTA),
    CowArc::Static(block_id::HARDENED_CLAY),
    CowArc::Static(block_id::LIGHT_BLUE_TERRACOTTA),
    CowArc::Static(block_id::LIGHT_GRAY_TERRACOTTA),
    CowArc::Static(block_id::LIME_TERRACOTTA),
    CowArc::Static(block_id::MAGENTA_TERRACOTTA),
    CowArc::Static(block_id::MOSS_BLOCK),
    CowArc::Static(block_id::MUD),
    CowArc::Static(block_id::MUDDY_MANGROVE_ROOTS),
    CowArc::Static(block_id::MYCELIUM),
    CowArc::Static(block_id::ORANGE_TERRACOTTA),
    CowArc::Static(block_id::PALE_MOSS_BLOCK),
    CowArc::Static(block_id::PINK_TERRACOTTA),
    CowArc::Static(block_id::PODZOL),
    CowArc::Static(block_id::PURPLE_TERRACOTTA),
    CowArc::Static(block_id::RED_SAND),
    CowArc::Static(block_id::RED_TERRACOTTA),
    CowArc::Static(block_id::SAND),
    CowArc::Static(block_id::SUSPICIOUS_SAND),
    CowArc::Static(block_id::WHITE_TERRACOTTA),
    CowArc::Static(block_id::YELLOW_TERRACOTTA),
];
const DOOR_PATH_GROUND: &[CowArc<'static, str>] = &[CowArc::Static(block_id::FARMLAND), CowArc::Static(block_id::GRASS_PATH)];
const BAMBOO_GROUND: &[CowArc<'static, str>] = &[
    CowArc::Static(block_id::BAMBOO),
    CowArc::Static(block_id::BAMBOO_SAPLING),
    CowArc::Static(block_id::COARSE_DIRT),
    CowArc::Static(block_id::DIRT),
    CowArc::Static(block_id::DIRT_WITH_ROOTS),
    CowArc::Static(block_id::GRASS_BLOCK),
    CowArc::Static(block_id::GRAVEL),
    CowArc::Static(block_id::MOSS_BLOCK),
    CowArc::Static(block_id::MUD),
    CowArc::Static(block_id::MUDDY_MANGROVE_ROOTS),
    CowArc::Static(block_id::MYCELIUM),
    CowArc::Static(block_id::PALE_MOSS_BLOCK),
    CowArc::Static(block_id::PODZOL),
    CowArc::Static(block_id::RED_SAND),
    CowArc::Static(block_id::SAND),
    CowArc::Static(block_id::SUSPICIOUS_GRAVEL),
    CowArc::Static(block_id::SUSPICIOUS_SAND),
];
const SMALL_DRIPLEAF_GROUND: &[CowArc<'static, str>] = &[CowArc::Static(block_id::CLAY), CowArc::Static(block_id::MOSS_BLOCK)];
const BIG_DRIPLEAF_GROUND: &[CowArc<'static, str>] = &[
    CowArc::Static(block_id::CLAY),
    CowArc::Static(block_id::COARSE_DIRT),
    CowArc::Static(block_id::DIRT),
    CowArc::Static(block_id::DIRT_WITH_ROOTS),
    CowArc::Static(block_id::FARMLAND),
    CowArc::Static(block_id::GRASS_BLOCK),
    CowArc::Static(block_id::MOSS_BLOCK),
    CowArc::Static(block_id::MUD),
    CowArc::Static(block_id::MUDDY_MANGROVE_ROOTS),
    CowArc::Static(block_id::MYCELIUM),
    CowArc::Static(block_id::PODZOL),
];
const CACTUS_GROUND: &[CowArc<'static, str>] = &[CowArc::Static(block_id::RED_SAND), CowArc::Static(block_id::SAND), CowArc::Static(block_id::SUSPICIOUS_SAND)];
const SUGAR_CANE_GROUND: &[CowArc<'static, str>] = &[
    CowArc::Static(block_id::COARSE_DIRT),
    CowArc::Static(block_id::DIRT),
    CowArc::Static(block_id::DIRT_WITH_ROOTS),
    CowArc::Static(block_id::GRASS_BLOCK),
    CowArc::Static(block_id::MOSS_BLOCK),
    CowArc::Static(block_id::MUD),
    CowArc::Static(block_id::MUDDY_MANGROVE_ROOTS),
    CowArc::Static(block_id::MYCELIUM),
    CowArc::Static(block_id::PALE_MOSS_BLOCK),
    CowArc::Static(block_id::PODZOL),
    CowArc::Static(block_id::RED_SAND),
    CowArc::Static(block_id::SAND),
    CowArc::Static(block_id::SUSPICIOUS_SAND),
];
const VEGETATION_GROUND: &[CowArc<'static, str>] = &[
    CowArc::Static(block_id::COARSE_DIRT),
    CowArc::Static(block_id::DIRT),
    CowArc::Static(block_id::DIRT_WITH_ROOTS),
    CowArc::Static(block_id::FARMLAND),
    CowArc::Static(block_id::GRASS_BLOCK),
    CowArc::Static(block_id::MOSS_BLOCK),
    CowArc::Static(block_id::MUD),
    CowArc::Static(block_id::MUDDY_MANGROVE_ROOTS),
    CowArc::Static(block_id::MYCELIUM),
    CowArc::Static(block_id::PALE_MOSS_BLOCK),
    CowArc::Static(block_id::PODZOL),
];
const NETHER_VEGETATION_GROUND: &[CowArc<'static, str>] = &[
    CowArc::Static(block_id::COARSE_DIRT),
    CowArc::Static(block_id::CRIMSON_NYLIUM),
    CowArc::Static(block_id::DIRT),
    CowArc::Static(block_id::DIRT_WITH_ROOTS),
    CowArc::Static(block_id::FARMLAND),
    CowArc::Static(block_id::GRASS_BLOCK),
    CowArc::Static(block_id::MOSS_BLOCK),
    CowArc::Static(block_id::MUD),
    CowArc::Static(block_id::MUDDY_MANGROVE_ROOTS),
    CowArc::Static(block_id::MYCELIUM),
    CowArc::Static(block_id::PALE_MOSS_BLOCK),
    CowArc::Static(block_id::PODZOL),
    CowArc::Static(block_id::SOUL_SOIL),
    CowArc::Static(block_id::WARPED_NYLIUM),
];
const NETHER_WART_GROUND: &[CowArc<'static, str>] = &[CowArc::Static(block_id::SOUL_SAND)];
const WATERLILY_GROUND: &[CowArc<'static, str>] = &[CowArc::Static(block_id::FROSTED_ICE), CowArc::Static(block_id::ICE), CowArc::Static(block_id::WATER)];
const KELP_REFUSED: &[CowArc<'static, str>] = &[CowArc::Static(block_id::MAGMA), CowArc::Static(block_id::SOUL_SAND)];
const SEAGRASS_REFUSED: &[CowArc<'static, str>] = &[
    CowArc::Static(block_id::ACACIA_FENCE),
    CowArc::Static(block_id::BAMBOO_FENCE),
    CowArc::Static(block_id::BIRCH_FENCE),
    CowArc::Static(block_id::CHERRY_FENCE),
    CowArc::Static(block_id::CRIMSON_FENCE),
    CowArc::Static(block_id::DARK_OAK_FENCE),
    CowArc::Static(block_id::JUNGLE_FENCE),
    CowArc::Static(block_id::MAGMA),
    CowArc::Static(block_id::MANGROVE_FENCE),
    CowArc::Static(block_id::NETHER_BRICK_FENCE),
    CowArc::Static(block_id::OAK_FENCE),
    CowArc::Static(block_id::PALE_OAK_FENCE),
    CowArc::Static(block_id::POPLAR_FENCE),
    CowArc::Static(block_id::SOUL_SAND),
    CowArc::Static(block_id::SPRUCE_FENCE),
    CowArc::Static(block_id::WARPED_FENCE),
];
const PROPAGULE_GROUND: &[CowArc<'static, str>] = &[
    CowArc::Static(block_id::CLAY),
    CowArc::Static(block_id::COARSE_DIRT),
    CowArc::Static(block_id::DIRT),
    CowArc::Static(block_id::DIRT_WITH_ROOTS),
    CowArc::Static(block_id::FARMLAND),
    CowArc::Static(block_id::GRASS_BLOCK),
    CowArc::Static(block_id::MOSS_BLOCK),
    CowArc::Static(block_id::MUD),
    CowArc::Static(block_id::MUDDY_MANGROVE_ROOTS),
    CowArc::Static(block_id::MYCELIUM),
    CowArc::Static(block_id::PALE_MOSS_BLOCK),
    CowArc::Static(block_id::PODZOL),
];
const JUNGLE_TRUNK: &[CowArc<'static, str>] = &[
    CowArc::Static(block_id::JUNGLE_LOG),
    CowArc::Static(block_id::JUNGLE_WOOD),
    CowArc::Static(block_id::STRIPPED_JUNGLE_LOG),
    CowArc::Static(block_id::STRIPPED_JUNGLE_WOOD),
];
const HOPPER: &[CowArc<'static, str>] = &[CowArc::Static(block_id::HOPPER)];
const CHAINS: &[CowArc<'static, str>] = &[
    CowArc::Static(block_id::COPPER_CHAIN),
    CowArc::Static(block_id::EXPOSED_COPPER_CHAIN),
    CowArc::Static(block_id::IRON_CHAIN),
    CowArc::Static(block_id::OXIDIZED_COPPER_CHAIN),
    CowArc::Static(block_id::WAXED_COPPER_CHAIN),
    CowArc::Static(block_id::WAXED_EXPOSED_COPPER_CHAIN),
    CowArc::Static(block_id::WAXED_OXIDIZED_COPPER_CHAIN),
    CowArc::Static(block_id::WAXED_WEATHERED_COPPER_CHAIN),
    CowArc::Static(block_id::WEATHERED_COPPER_CHAIN),
];
const HANGS: Rule = Rule::State {
    state: CowArc::Static(&HANGING),
    value: BlockState::Bool(true),
};
const PROPAGULE_CEILING: &[CowArc<'static, str>] = &[CowArc::Static(block_id::MANGROVE_LEAVES)];

pub const FLOOR: Rule = Rule::held(BELOW);
pub const RAIL: Rule = Rule::All(CowArc::Static(&[
    FLOOR,
    raised_side!(2, BlockFace::East),
    raised_side!(3, BlockFace::West),
    raised_side!(4, BlockFace::North),
    raised_side!(5, BlockFace::South),
]));
pub const TORCH: Rule = Rule::held(At::Facing(TORCH_MOUNT));
pub const LEVER: Rule = Rule::held(At::Facing(LEVER_MOUNT));
pub const BUTTON: Rule = Rule::held(At::AwayFrom(FACING_DIRECTION));
pub const TRIPWIRE_HOOK: Rule = Rule::held(At::AwayFrom(DIRECTION));
pub const VINE: Rule = Rule::OnFaces {
    bits: CowArc::Static(&VINE_DIRECTION_BITS),
    faces: CowArc::Static(&[BlockFace::South, BlockFace::West, BlockFace::North, BlockFace::East]),
    rule: CowArc::Static(&Rule::Any(CowArc::Static(&[
        Rule::needs_as(At::Attached, SupportFace::All, support_kind::CLING),
        Rule::ItselfOnFace { at: ABOVE },
    ]))),
};
pub const MULTIFACE: Rule = Rule::OnFaces {
    bits: CowArc::Static(&MULTI_FACE_DIRECTION_BITS),
    faces: CowArc::Static(&[BlockFace::Down, BlockFace::Up, BlockFace::South, BlockFace::West, BlockFace::North, BlockFace::East]),
    rule: CowArc::Static(&Rule::needs_as(At::Attached, SupportFace::All, support_kind::MULTIFACE)),
};
pub const SNOW_LAYER: Rule = Rule::needs_as(BELOW, SupportFace::Inner, support_kind::SETTLE);

pub const AZALEA: Rule = Rule::on(AZALEA_GROUND);
pub const DRY_VEGETATION: Rule = Rule::on(DRY_VEGETATION_GROUND);
pub const BAMBOO: Rule = Rule::on(BAMBOO_GROUND);
pub const VEGETATION: Rule = Rule::on(VEGETATION_GROUND);
pub const DOUBLE_VEGETATION: Rule = Rule::Any(CowArc::Static(&[
    Rule::All(CowArc::Static(&[UPPER, STACKED])),
    Rule::All(CowArc::Static(&[Rule::Not(CowArc::Static(&UPPER)), VEGETATION])),
]));
pub const DOOR: Rule = Rule::Any(CowArc::Static(&[UPPER, Rule::needs(BELOW, SupportFace::Outer), Rule::on(DOOR_PATH_GROUND)]));
pub const SMALL_DRIPLEAF: Rule = Rule::Any(CowArc::Static(&[
    Rule::All(CowArc::Static(&[UPPER, STACKED])),
    Rule::All(CowArc::Static(&[Rule::Not(CowArc::Static(&UPPER)), Rule::on(SMALL_DRIPLEAF_GROUND)])),
]));
pub const BIG_DRIPLEAF: Rule = Rule::All(CowArc::Static(&[
    Rule::Any(CowArc::Static(&[STACKED, Rule::on(BIG_DRIPLEAF_GROUND)])),
    Rule::Any(CowArc::Static(&[
        Rule::State {
            state: CowArc::Static(&BIG_DRIPLEAF_HEAD),
            value: BlockState::Bool(true),
        },
        Rule::Itself { at: ABOVE },
    ])),
]));
pub const WATERLILY: Rule = Rule::All(CowArc::Static(&[Rule::on(WATERLILY_GROUND), DRY]));
pub const MANGROVE_PROPAGULE: Rule = Rule::Any(CowArc::Static(&[
    Rule::All(CowArc::Static(&[
        Rule::State {
            state: CowArc::Static(&HANGING),
            value: BlockState::Bool(true),
        },
        Rule::named(ABOVE, PROPAGULE_CEILING),
    ])),
    Rule::All(CowArc::Static(&[
        Rule::Not(CowArc::Static(&Rule::State {
            state: CowArc::Static(&HANGING),
            value: BlockState::Bool(true),
        })),
        Rule::on(PROPAGULE_GROUND),
    ])),
]));
pub const SUGAR_CANE: Rule = Rule::Any(CowArc::Static(&[
    STACKED,
    Rule::All(CowArc::Static(&[
        Rule::on(SUGAR_CANE_GROUND),
        Rule::From {
            at: BELOW,
            rule: CowArc::Static(&Rule::AnySide(CowArc::Static(&Rule::Any(CowArc::Static(&[
                Rule::Fluid {
                    at: At::Attached,
                    fluid: Some(LiquidType::WATER),
                },
                Rule::named(At::Attached, &[CowArc::Static(block_id::FROSTED_ICE)]),
            ]))))),
        },
    ])),
]));
pub const CACTUS: Rule = Rule::All(CowArc::Static(&[
    Rule::Not(CowArc::Static(&Rule::AnySide(CowArc::Static(&Rule::Any(CowArc::Static(&[
        Rule::Solid { at: At::Attached },
        Rule::Fluid {
            at: At::Attached,
            fluid: Some(LiquidType::LAVA),
        },
    ])))))),
    Rule::Any(CowArc::Static(&[STACKED, Rule::on(CACTUS_GROUND)])),
    Rule::Not(CowArc::Static(&Rule::Fluid { at: ABOVE, fluid: None })),
]));
pub const CACTUS_FLOWER: Rule = Rule::Any(CowArc::Static(&[
    Rule::on(&[CowArc::Static(block_id::CACTUS), CowArc::Static(block_id::FARMLAND)]),
    Rule::needs(BELOW, SupportFace::Inner),
]));
pub const MUSHROOM: Rule = Rule::All(CowArc::Static(&[DRY, Rule::needs(BELOW, SupportFace::Inner)]));
pub const SEAGRASS: Rule = Rule::All(CowArc::Static(&[Rule::needs(BELOW, SupportFace::Inner), Rule::Not(CowArc::Static(&Rule::on(SEAGRASS_REFUSED)))]));
pub const KELP: Rule = Rule::All(CowArc::Static(&[
    Rule::Any(CowArc::Static(&[STACKED, Rule::needs_as(BELOW, SupportFace::All, support_kind::ROOT)])),
    Rule::Not(CowArc::Static(&Rule::on(KELP_REFUSED))),
]));
pub const SEA_PICKLE: Rule = Rule::needs(BELOW, SupportFace::Inner);
pub const STURDY_FLOOR: Rule = Rule::needs(BELOW, SupportFace::All);
pub const STURDY_CEILING: Rule = Rule::needs(ABOVE, SupportFace::All);
pub const ANY_FLOOR: Rule = Rule::Not(CowArc::Static(&Rule::Empty { at: BELOW }));
pub const PALE_MOSS_CARPET: Rule = Rule::Any(CowArc::Static(&[UPPER, ANY_FLOOR]));
pub const SPORE_BLOSSOM: Rule = Rule::All(CowArc::Static(&[STURDY_CEILING, DRY]));
pub const PALE_HANGING_MOSS: Rule = Rule::Any(CowArc::Static(&[
    STURDY_CEILING,
    Rule::Itself { at: ABOVE },
    Rule::Tagged {
        at: ABOVE,
        tags: CowArc::Static(&[CowArc::Static("minecraft:leaves")]),
    },
]));
pub const SOLID_FLOOR: Rule = Rule::Solid { at: BELOW };
pub const SOLID_BACKING: Rule = Rule::Solid { at: At::AwayFrom(FACING_DIRECTION) };
pub const HANGING_SIGN: Rule = Rule::Any(CowArc::Static(&[
    Rule::Not(CowArc::Static(&Rule::State {
        state: CowArc::Static(&HANGING),
        value: BlockState::Bool(true),
    })),
    Rule::needs(ABOVE, SupportFace::Inner),
]));
pub const LADDER: Rule = Rule::needs_as(At::AwayFrom(FACING_DIRECTION), SupportFace::All, support_kind::BUILDABLE);
pub const NETHER_WART: Rule = Rule::on(NETHER_WART_GROUND);
pub const NETHER_FUNGUS: Rule = Rule::All(CowArc::Static(&[DRY, Rule::on(NETHER_VEGETATION_GROUND)]));
pub const CORAL: Rule = STURDY_FLOOR;
pub const WALL_CORAL: Rule = Rule::needs(At::AwayFrom(CORAL_FACING), SupportFace::All);
pub const LANTERN: Rule = Rule::Any(CowArc::Static(&[
    Rule::All(CowArc::Static(&[Rule::Not(CowArc::Static(&HANGS)), Rule::needs(BELOW, SupportFace::Inner)])),
    Rule::All(CowArc::Static(&[
        HANGS,
        Rule::Any(CowArc::Static(&[
            Rule::needs(ABOVE, SupportFace::Inner),
            Rule::named(ABOVE, CHAINS),
            Rule::named_in(ABOVE, HOPPER, &common::FACING_DIRECTION, BlockState::Int(0)),
        ])),
    ])),
]));
pub const COCOA: Rule = Rule::All(CowArc::Static(&[DRY, Rule::named(At::Facing(DIRECTION), JUNGLE_TRUNK)]));
pub const CRYSTAL_CLUSTER: Rule = Rule::needs(At::AwayFrom(BLOCK_FACE), SupportFace::Inner);
