#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    Pickaxe,
    Axe,
    Shovel,
    Hoe,
    Sword,
    Shears,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToolTier {
    Wood,
    Gold,
    Stone,
    Copper,
    Iron,
    Diamond,
    Netherite,
}

impl ToolTier {
    pub const fn speed(self) -> f32 {
        match self {
            ToolTier::Wood => 2.,
            ToolTier::Stone => 4.,
            ToolTier::Copper => 5.,
            ToolTier::Iron => 6.,
            ToolTier::Diamond => 8.,
            ToolTier::Netherite => 9.,
            ToolTier::Gold => 12.,
        }
    }

    pub const fn harvest_level(self) -> u8 {
        match self {
            ToolTier::Wood | ToolTier::Gold => 1,
            ToolTier::Stone | ToolTier::Copper => 2,
            ToolTier::Iron => 3,
            ToolTier::Diamond | ToolTier::Netherite => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tool {
    pub kind: ToolKind,
    pub tier: Option<ToolTier>,
}

const TIER_PREFIXES: [(&str, ToolTier); 7] = [
    ("wooden_", ToolTier::Wood),
    ("golden_", ToolTier::Gold),
    ("stone_", ToolTier::Stone),
    ("copper_", ToolTier::Copper),
    ("iron_", ToolTier::Iron),
    ("diamond_", ToolTier::Diamond),
    ("netherite_", ToolTier::Netherite),
];

const KIND_SUFFIXES: [(&str, ToolKind); 5] = [
    ("pickaxe", ToolKind::Pickaxe),
    ("axe", ToolKind::Axe),
    ("shovel", ToolKind::Shovel),
    ("hoe", ToolKind::Hoe),
    ("sword", ToolKind::Sword),
];

impl Tool {
    pub fn from_item(identifier: &str) -> Option<Self> {
        let name = identifier.strip_prefix("minecraft:")?;
        if name == "shears" {
            return Some(Self { kind: ToolKind::Shears, tier: None });
        }
        let (tier, rest) = TIER_PREFIXES.iter().find_map(|(prefix, tier)| name.strip_prefix(prefix).map(|rest| (*tier, rest)))?;
        let (_, kind) = KIND_SUFFIXES.iter().find(|(suffix, _)| *suffix == rest)?;
        Some(Self { kind: *kind, tier: Some(tier) })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockTool {
    pub kind: ToolKind,
    pub requirement: Option<ToolTier>,
}

const WOOD_TYPES: [&str; 11] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak", "crimson", "warped"];

const WOODEN_PARTS: [&str; 15] = [
    "planks",
    "log",
    "wood",
    "stem",
    "hyphae",
    "fence",
    "fence_gate",
    "door",
    "trapdoor",
    "sign",
    "slab",
    "stairs",
    "button",
    "pressure_plate",
    "shelf",
];

const AXE_BLOCKS: [&str; 10] = [
    "chest",
    "trapped_chest",
    "crafting_table",
    "bookshelf",
    "barrel",
    "ladder",
    "pumpkin",
    "carved_pumpkin",
    "lit_pumpkin",
    "melon_block",
];

const SHOVEL_BLOCKS: [&str; 18] = [
    "dirt",
    "grass_block",
    "dirt_path",
    "grass_path",
    "coarse_dirt",
    "rooted_dirt",
    "farmland",
    "podzol",
    "mycelium",
    "mud",
    "sand",
    "red_sand",
    "gravel",
    "clay",
    "soul_sand",
    "soul_soil",
    "snow",
    "snow_layer",
];

const HOE_BLOCKS: [&str; 9] = [
    "hay_block",
    "sculk",
    "nether_wart_block",
    "warped_wart_block",
    "shroomlight",
    "target",
    "sponge",
    "moss_block",
    "dried_kelp_block",
];

const PICKAXE_PARTS: [&str; 33] = [
    "stone",
    "cobble",
    "deepslate",
    "andesite",
    "granite",
    "diorite",
    "blackstone",
    "basalt",
    "netherrack",
    "brick",
    "terracotta",
    "concrete",
    "_ore",
    "furnace",
    "smoker",
    "ice",
    "prismarine",
    "purpur",
    "quartz",
    "rail",
    "anvil",
    "iron_bars",
    "cauldron",
    "hopper",
    "tuff",
    "calcite",
    "dripstone",
    "amethyst",
    "coral_block",
    "copper",
    "obsidian",
    "bell",
    "end_rod",
];

const IRON_ORES: [&str; 4] = ["diamond_ore", "emerald_ore", "gold_ore", "redstone_ore"];
const IRON_BLOCKS: [&str; 4] = ["diamond_block", "emerald_block", "gold_block", "raw_gold_block"];
const DIAMOND_BLOCKS: [&str; 5] = ["obsidian", "crying_obsidian", "respawn_anchor", "ancient_debris", "netherite_block"];
const STONE_BLOCKS: [&str; 5] = ["iron_block", "lapis_block", "raw_iron_block", "raw_copper_block", "lightning_rod"];
const WOOD_PICKAXE_BLOCKS: [&str; 1] = ["redstone_block"];
const COPPER_ANY_TIER: [&str; 6] = ["copper_door", "copper_lantern", "copper_golem_statue", "copper_bars", "copper_chain", "copper_torch"];
const NOT_PICKAXE_BLOCKS: [&str; 7] = [
    "redstone_torch",
    "unlit_redstone_torch",
    "redstone_wall_torch",
    "redstone_wire",
    "redstone_lamp",
    "lit_redstone_lamp",
    "glowstone",
];

fn is_exact_pickaxe_block(name: &str) -> bool {
    IRON_BLOCKS.contains(&name) || DIAMOND_BLOCKS.contains(&name) || STONE_BLOCKS.contains(&name) || WOOD_PICKAXE_BLOCKS.contains(&name)
}

fn matches_any(name: &str, parts: &[&str]) -> bool {
    parts.iter().any(|part| name.contains(part))
}

fn is_wooden(name: &str) -> bool {
    WOOD_TYPES
        .iter()
        .filter_map(|wood| name.strip_prefix(wood).and_then(|rest| rest.strip_prefix('_')))
        .any(|rest| WOODEN_PARTS.contains(&rest) || rest.starts_with("stripped_") || rest.ends_with("_sign"))
        || name.starts_with("stripped_")
        || AXE_BLOCKS.contains(&name)
}

fn is_stone_tier_copper(name: &str) -> bool {
    name.contains("copper") && !COPPER_ANY_TIER.iter().any(|base| name.ends_with(base))
}

fn pickaxe_requirement(name: &str) -> Option<ToolTier> {
    let stripped = name.strip_prefix("deepslate_").unwrap_or(name);
    if DIAMOND_BLOCKS.contains(&name) {
        Some(ToolTier::Diamond)
    } else if IRON_ORES.contains(&stripped) || IRON_BLOCKS.contains(&name) {
        Some(ToolTier::Iron)
    } else if matches!(stripped, "iron_ore" | "lapis_ore" | "copper_ore") || STONE_BLOCKS.contains(&name) || is_stone_tier_copper(name) {
        Some(ToolTier::Stone)
    } else if name == "ice" || name == "packed_ice" || name == "blue_ice" || name.contains("leaves") || name.contains("glass") {
        None
    } else {
        Some(ToolTier::Wood)
    }
}

fn shears_speed(name: &str) -> f32 {
    if name.ends_with("wool") {
        5.
    } else if name.ends_with("leaves") || name.ends_with("web") {
        15.
    } else if name == "vine" {
        2.
    } else {
        1.
    }
}

impl BlockTool {
    pub fn for_block(identifier: &str) -> Option<Self> {
        let name = identifier.strip_prefix("minecraft:")?;
        if name == "web" || name == "cobweb" {
            return Some(Self {
                kind: ToolKind::Sword,
                requirement: Some(ToolTier::Wood),
            });
        }
        if name.ends_with("_leaves") || name == "leaves" || name == "vine" || name.ends_with("_wool") || name == "wool" {
            return Some(Self {
                kind: if name.contains("wool") { ToolKind::Shears } else { ToolKind::Hoe },
                requirement: None,
            });
        }
        if name.contains("concrete_powder") {
            return Some(Self {
                kind: ToolKind::Shovel,
                requirement: None,
            });
        }
        if name == "snow" || name == "snow_layer" || name.starts_with("snow_brick") {
            return Some(Self {
                kind: ToolKind::Shovel,
                requirement: Some(ToolTier::Wood),
            });
        }
        if name == "chiseled_soulshale" {
            return Some(Self {
                kind: ToolKind::Pickaxe,
                requirement: None,
            });
        }
        if name == "iron_door" || name == "iron_trapdoor" {
            return Some(Self {
                kind: ToolKind::Pickaxe,
                requirement: Some(ToolTier::Wood),
            });
        }
        if is_wooden(name) {
            return Some(Self {
                kind: ToolKind::Axe,
                requirement: None,
            });
        }
        if SHOVEL_BLOCKS.contains(&name) {
            return Some(Self {
                kind: ToolKind::Shovel,
                requirement: None,
            });
        }
        if HOE_BLOCKS.contains(&name) {
            return Some(Self {
                kind: ToolKind::Hoe,
                requirement: None,
            });
        }
        if is_exact_pickaxe_block(name) || (!NOT_PICKAXE_BLOCKS.contains(&name) && matches_any(name, &PICKAXE_PARTS)) {
            let requirement = pickaxe_requirement(name);
            return Some(Self { kind: ToolKind::Pickaxe, requirement });
        }
        None
    }

    pub fn is_harvested_by(self, tool: Option<Tool>) -> bool {
        let Some(required) = self.requirement else {
            return true;
        };
        let Some(tool) = tool else {
            return false;
        };
        if self.kind == ToolKind::Sword && tool.kind == ToolKind::Shears {
            return true;
        }
        if tool.kind != self.kind {
            return false;
        }
        tool.tier.is_some_and(|tier| tier.harvest_level() >= required.harvest_level())
    }

    pub fn speed(self, name: &str, tool: Option<Tool>) -> f32 {
        let Some(tool) = tool else {
            return 1.;
        };
        if tool.kind == ToolKind::Shears {
            return shears_speed(name);
        }
        if tool.kind == self.kind {
            return tool.tier.map_or(1., ToolTier::speed);
        }
        1.
    }
}

pub fn efficiency_speed(speed: f32, level: u16) -> f32 {
    if speed > 1. && level > 0 { speed + (level as f32).powi(2) + 1. } else { speed }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mining {
    pub speed: f32,
    pub can_harvest: bool,
}

pub fn mining(block_identifier: &str, tool: Option<Tool>) -> Mining {
    let Some(block_tool) = BlockTool::for_block(block_identifier) else {
        return Mining { speed: 1., can_harvest: true };
    };

    Mining {
        speed: block_tool.speed(block_identifier.strip_prefix("minecraft:").unwrap_or(block_identifier), tool),
        can_harvest: block_tool.is_harvested_by(tool),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(identifier: &str) -> Option<Tool> {
        Tool::from_item(identifier)
    }

    #[test]
    fn parses_tool_items() {
        assert_eq!(
            tool("minecraft:diamond_pickaxe"),
            Some(Tool {
                kind: ToolKind::Pickaxe,
                tier: Some(ToolTier::Diamond)
            })
        );
        assert_eq!(
            tool("minecraft:golden_axe"),
            Some(Tool {
                kind: ToolKind::Axe,
                tier: Some(ToolTier::Gold)
            })
        );
        assert_eq!(tool("minecraft:shears"), Some(Tool { kind: ToolKind::Shears, tier: None }));
        assert_eq!(tool("minecraft:stick"), None);
        assert_eq!(tool("minecraft:iron_ingot"), None);
    }

    #[test]
    fn tier_speeds_match_vanilla() {
        let speeds: Vec<f32> = [ToolTier::Wood, ToolTier::Stone, ToolTier::Iron, ToolTier::Gold, ToolTier::Diamond, ToolTier::Netherite]
            .iter()
            .map(|tier| tier.speed())
            .collect();
        assert_eq!(speeds, [2., 4., 6., 12., 8., 9.]);
    }

    #[test]
    fn stone_needs_a_pickaxe() {
        assert!(!mining("minecraft:stone", None).can_harvest);
        assert!(!mining("minecraft:stone", tool("minecraft:wooden_shovel")).can_harvest);
        assert!(mining("minecraft:stone", tool("minecraft:wooden_pickaxe")).can_harvest);
        assert_eq!(mining("minecraft:stone", tool("minecraft:iron_pickaxe")).speed, 6.);
        assert_eq!(mining("minecraft:stone", tool("minecraft:iron_shovel")).speed, 1.);
    }

    #[test]
    fn ore_tiers() {
        assert!(!mining("minecraft:iron_ore", tool("minecraft:wooden_pickaxe")).can_harvest);
        assert!(mining("minecraft:iron_ore", tool("minecraft:stone_pickaxe")).can_harvest);
        assert!(!mining("minecraft:diamond_ore", tool("minecraft:stone_pickaxe")).can_harvest);
        assert!(mining("minecraft:deepslate_diamond_ore", tool("minecraft:iron_pickaxe")).can_harvest);
        assert!(!mining("minecraft:obsidian", tool("minecraft:iron_pickaxe")).can_harvest);
        assert!(mining("minecraft:obsidian", tool("minecraft:diamond_pickaxe")).can_harvest);
    }

    #[test]
    fn metal_and_gem_blocks_need_their_pickaxe() {
        assert!(!mining("minecraft:iron_block", None).can_harvest);
        assert!(!mining("minecraft:iron_block", tool("minecraft:wooden_pickaxe")).can_harvest);
        assert!(mining("minecraft:iron_block", tool("minecraft:stone_pickaxe")).can_harvest);
        assert_eq!(mining("minecraft:iron_block", tool("minecraft:iron_pickaxe")).speed, 6.);
        assert!(!mining("minecraft:diamond_block", tool("minecraft:stone_pickaxe")).can_harvest);
        assert!(mining("minecraft:diamond_block", tool("minecraft:iron_pickaxe")).can_harvest);
        assert!(!mining("minecraft:netherite_block", tool("minecraft:iron_pickaxe")).can_harvest);
        assert!(mining("minecraft:netherite_block", tool("minecraft:diamond_pickaxe")).can_harvest);
        assert!(!mining("minecraft:ancient_debris", None).can_harvest);
        assert!(!mining("minecraft:redstone_block", None).can_harvest);
        assert!(mining("minecraft:redstone_block", tool("minecraft:wooden_pickaxe")).can_harvest);
    }

    #[test]
    fn copper_blocks_need_a_stone_tier_pickaxe() {
        for block in ["minecraft:copper_block", "minecraft:waxed_oxidized_cut_copper_slab", "minecraft:copper_bulb", "minecraft:lightning_rod"] {
            assert!(!mining(block, tool("minecraft:wooden_pickaxe")).can_harvest, "{block}");
            assert!(mining(block, tool("minecraft:stone_pickaxe")).can_harvest, "{block}");
            assert!(mining(block, tool("minecraft:copper_pickaxe")).can_harvest, "{block}");
        }
        assert!(mining("minecraft:copper_chain", tool("minecraft:wooden_pickaxe")).can_harvest);
    }

    #[test]
    fn redstone_components_and_glowstone_break_by_hand() {
        for block in ["minecraft:redstone_torch", "minecraft:redstone_wire", "minecraft:glowstone", "minecraft:redstone_lamp"] {
            assert_eq!(mining(block, None), Mining { speed: 1., can_harvest: true }, "{block}");
        }
        assert!(!mining("minecraft:redstone_ore", None).can_harvest);
        assert!(!mining("minecraft:lodestone", None).can_harvest);
    }

    #[test]
    fn soft_blocks_always_harvest() {
        for block in [
            "minecraft:dirt",
            "minecraft:sand",
            "minecraft:oak_log",
            "minecraft:oak_planks",
            "minecraft:white_wool",
            "minecraft:oak_leaves",
            "minecraft:glass",
        ] {
            assert!(mining(block, None).can_harvest, "{block}");
        }
        assert_eq!(mining("minecraft:dirt", tool("minecraft:stone_shovel")).speed, 4.);
        assert_eq!(mining("minecraft:oak_log", tool("minecraft:golden_axe")).speed, 12.);
        assert_eq!(mining("minecraft:white_wool", tool("minecraft:shears")).speed, 5.);
    }

    #[test]
    fn efficiency_only_helps_effective_tools() {
        assert_eq!(efficiency_speed(6., 0), 6.);
        assert_eq!(efficiency_speed(6., 1), 8.);
        assert_eq!(efficiency_speed(6., 3), 16.);
        assert_eq!(efficiency_speed(6., 5), 32.);
        assert_eq!(efficiency_speed(1., 5), 1.);
    }

    #[test]
    fn cobweb_takes_sword_or_shears() {
        assert!(!mining("minecraft:web", None).can_harvest);
        assert!(mining("minecraft:web", tool("minecraft:wooden_sword")).can_harvest);
        assert!(mining("minecraft:web", tool("minecraft:shears")).can_harvest);
    }

    #[test]
    fn unknown_blocks_are_plain() {
        assert_eq!(mining("minecraft:torch", tool("minecraft:diamond_pickaxe")), Mining { speed: 1., can_harvest: true });
    }
}
