use crate::block_id;
use chorus_block::component::placement_filter_component::{PlacementFace, PlacementRule};

pub const AZALEA: &[PlacementRule] = &[PlacementRule {
    allowed_faces: &[PlacementFace::Up],
    block_filter: &[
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
    ],
}];

pub const DRY_VEGETATION: &[PlacementRule] = &[PlacementRule {
    allowed_faces: &[PlacementFace::Up],
    block_filter: &[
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
    ],
}];

pub const BAMBOO: &[PlacementRule] = &[PlacementRule {
    allowed_faces: &[PlacementFace::Up],
    block_filter: &[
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
    ],
}];

pub const SMALL_DRIPLEAF: &[PlacementRule] = &[PlacementRule {
    allowed_faces: &[PlacementFace::Up],
    block_filter: &[block_id::CLAY, block_id::MOSS_BLOCK],
}];

pub const BIG_DRIPLEAF: &[PlacementRule] = &[PlacementRule {
    allowed_faces: &[PlacementFace::Up],
    block_filter: &[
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
    ],
}];

pub const MANGROVE_PROPAGULE: &[PlacementRule] = &[
    PlacementRule {
        allowed_faces: &[PlacementFace::Up],
        block_filter: &[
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
        ],
    },
    PlacementRule {
        allowed_faces: &[PlacementFace::Down],
        block_filter: &[block_id::MANGROVE_LEAVES],
    },
];

pub const CACTUS: &[PlacementRule] = &[PlacementRule {
    allowed_faces: &[PlacementFace::Up],
    block_filter: &[block_id::RED_SAND, block_id::SAND, block_id::SUSPICIOUS_SAND],
}];

pub const SUGAR_CANE: &[PlacementRule] = &[PlacementRule {
    allowed_faces: &[PlacementFace::Up],
    block_filter: &[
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
    ],
}];

pub const VEGETATION: &[PlacementRule] = &[PlacementRule {
    allowed_faces: &[PlacementFace::Up],
    block_filter: &[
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
    ],
}];

pub const WATERLILY: &[PlacementRule] = &[PlacementRule {
    allowed_faces: &[PlacementFace::Up],
    block_filter: &[block_id::FROSTED_ICE, block_id::ICE, block_id::WATER],
}];

pub const KELP_DENIED: &[&str] = &[block_id::MAGMA];

pub const SEAGRASS_DENIED: &[&str] = &[block_id::MAGMA];

pub const SNOW_LAYER: &[PlacementRule] = &[PlacementRule {
    allowed_faces: &[PlacementFace::Up],
    block_filter: &[block_id::HONEY_BLOCK, block_id::MUD, block_id::SOUL_SAND],
}];

pub const SNOW_LAYER_DENIED: &[&str] = &[block_id::BARRIER, block_id::ICE, block_id::PACKED_ICE];
