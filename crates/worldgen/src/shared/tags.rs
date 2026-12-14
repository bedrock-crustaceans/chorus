use chorus_vanilla_data::block_id;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tag {
    Air,
    Corals,
    FeaturesCannotReplace,
    Leaves,
    Logs,
    Mud,
    SulfurSpikeReplaceableBlocks,
    WallCorals,
    SupportsSugarCaneAdjacently,
}

impl Tag {
    pub const ALL: [Tag; 9] = [
        Tag::Air,
        Tag::Corals,
        Tag::FeaturesCannotReplace,
        Tag::Leaves,
        Tag::Logs,
        Tag::Mud,
        Tag::SulfurSpikeReplaceableBlocks,
        Tag::WallCorals,
        Tag::SupportsSugarCaneAdjacently,
    ];

    pub fn block_tag(self) -> Option<&'static str> {
        match self {
            Tag::FeaturesCannotReplace => Some("not_feature_replaceable"),
            Tag::Leaves => Some("minecraft:leaves"),
            _ => None,
        }
    }

    pub fn members(self) -> &'static [&'static str] {
        match self {
            Tag::FeaturesCannotReplace | Tag::Leaves => &[],
            Tag::Air => &[block_id::AIR],
            Tag::Corals => &[
                block_id::BRAIN_CORAL,
                block_id::BRAIN_CORAL_FAN,
                block_id::BUBBLE_CORAL,
                block_id::BUBBLE_CORAL_FAN,
                block_id::FIRE_CORAL,
                block_id::FIRE_CORAL_FAN,
                block_id::HORN_CORAL,
                block_id::HORN_CORAL_FAN,
                block_id::TUBE_CORAL,
                block_id::TUBE_CORAL_FAN,
            ],
            Tag::Logs => &[
                block_id::ACACIA_LOG,
                block_id::ACACIA_WOOD,
                block_id::BIRCH_LOG,
                block_id::BIRCH_WOOD,
                block_id::CHERRY_LOG,
                block_id::CHERRY_WOOD,
                block_id::CRIMSON_HYPHAE,
                block_id::CRIMSON_STEM,
                block_id::DARK_OAK_LOG,
                block_id::DARK_OAK_WOOD,
                block_id::JUNGLE_LOG,
                block_id::JUNGLE_WOOD,
                block_id::MANGROVE_LOG,
                block_id::MANGROVE_WOOD,
                block_id::OAK_LOG,
                block_id::OAK_WOOD,
                block_id::PALE_OAK_LOG,
                block_id::PALE_OAK_WOOD,
                block_id::POPLAR_LOG,
                block_id::POPLAR_WOOD,
                block_id::SPRUCE_LOG,
                block_id::SPRUCE_WOOD,
                block_id::STRIPPED_ACACIA_LOG,
                block_id::STRIPPED_ACACIA_WOOD,
                block_id::STRIPPED_BIRCH_LOG,
                block_id::STRIPPED_BIRCH_WOOD,
                block_id::STRIPPED_CHERRY_LOG,
                block_id::STRIPPED_CHERRY_WOOD,
                block_id::STRIPPED_CRIMSON_HYPHAE,
                block_id::STRIPPED_CRIMSON_STEM,
                block_id::STRIPPED_DARK_OAK_LOG,
                block_id::STRIPPED_DARK_OAK_WOOD,
                block_id::STRIPPED_JUNGLE_LOG,
                block_id::STRIPPED_JUNGLE_WOOD,
                block_id::STRIPPED_MANGROVE_LOG,
                block_id::STRIPPED_MANGROVE_WOOD,
                block_id::STRIPPED_OAK_LOG,
                block_id::STRIPPED_OAK_WOOD,
                block_id::STRIPPED_PALE_OAK_LOG,
                block_id::STRIPPED_PALE_OAK_WOOD,
                block_id::STRIPPED_POPLAR_LOG,
                block_id::STRIPPED_POPLAR_WOOD,
                block_id::STRIPPED_SPRUCE_LOG,
                block_id::STRIPPED_SPRUCE_WOOD,
                block_id::STRIPPED_WARPED_HYPHAE,
                block_id::STRIPPED_WARPED_STEM,
                block_id::WARPED_HYPHAE,
                block_id::WARPED_STEM,
            ],
            Tag::Mud => &[block_id::MUD, block_id::MUDDY_MANGROVE_ROOTS],
            Tag::SulfurSpikeReplaceableBlocks => &[block_id::CINNABAR, block_id::SULFUR],
            Tag::WallCorals => &[
                block_id::BRAIN_CORAL_WALL_FAN,
                block_id::BUBBLE_CORAL_WALL_FAN,
                block_id::FIRE_CORAL_WALL_FAN,
                block_id::HORN_CORAL_WALL_FAN,
                block_id::TUBE_CORAL_WALL_FAN,
            ],
            Tag::SupportsSugarCaneAdjacently => &[block_id::FROSTED_ICE],
        }
    }
}
