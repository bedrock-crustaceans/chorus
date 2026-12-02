use crate::component::collision_boxes_component::CollisionVolume;
use crate::component::collision_shape_component::BlockStates;
use crate::state::block_state::BlockState;
use glam::Vec3;

const DOOR_THICKNESS: f32 = 0.1825;
const TALL: f32 = 24.0;

fn int(states: &BlockStates, key: &str) -> i32 {
    match states.get(key) {
        Some(BlockState::Int(value)) => *value,
        _ => 0,
    }
}

fn flag(states: &BlockStates, key: &str) -> bool {
    matches!(states.get(key), Some(BlockState::Bool(true)))
}

fn text<'a>(states: &'a BlockStates, key: &str) -> &'a str {
    match states.get(key) {
        Some(BlockState::Enum(value)) => value.as_ref(),
        _ => "",
    }
}

fn blocks(min: [f32; 3], max: [f32; 3]) -> CollisionVolume {
    CollisionVolume::new(Vec3::from(min), Vec3::from(max) - Vec3::from(min))
}

fn sixteenths(min: [f32; 3], max: [f32; 3]) -> CollisionVolume {
    blocks(min.map(|value| value / 16.0), max.map(|value| value / 16.0))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    North,
    South,
    East,
    West,
}

impl Side {
    fn named(name: &str) -> Side {
        match name {
            "north" => Side::North,
            "east" => Side::East,
            "west" => Side::West,
            _ => Side::South,
        }
    }

    fn clockwise(self) -> Side {
        match self {
            Side::North => Side::East,
            Side::East => Side::South,
            Side::South => Side::West,
            Side::West => Side::North,
        }
    }

    fn counter_clockwise(self) -> Side {
        match self {
            Side::North => Side::West,
            Side::West => Side::South,
            Side::South => Side::East,
            Side::East => Side::North,
        }
    }

    fn vector(self) -> (i32, i32) {
        match self {
            Side::North => (0, -1),
            Side::South => (0, 1),
            Side::East => (1, 0),
            Side::West => (-1, 0),
        }
    }

    fn panel(self, thickness: f32, low: f32, high: f32) -> CollisionVolume {
        match self {
            Side::North => blocks([0.0, low, 0.0], [1.0, high, thickness]),
            Side::South => blocks([0.0, low, 1.0 - thickness], [1.0, high, 1.0]),
            Side::West => blocks([0.0, low, 0.0], [thickness, high, 1.0]),
            Side::East => blocks([1.0 - thickness, low, 0.0], [1.0, high, 1.0]),
        }
    }
}

pub fn stairs(states: &BlockStates) -> Vec<CollisionVolume> {
    let facing = match int(states, "weirdo_direction") {
        0 => Side::East,
        1 => Side::West,
        2 => Side::South,
        _ => Side::North,
    };
    let (base, step) = if flag(states, "upside_down_bit") { ((8.0, 16.0), (0.0, 8.0)) } else { ((0.0, 8.0), (8.0, 16.0)) };
    let octant = |x: i32, z: i32| {
        let (min_x, max_x) = if x > 0 { (8.0, 16.0) } else { (0.0, 8.0) };
        let (min_z, max_z) = if z > 0 { (8.0, 16.0) } else { (0.0, 8.0) };
        sixteenths([min_x, step.0, min_z], [max_x, step.1, max_z])
    };
    let (front_x, front_z) = facing.vector();
    let half = if front_x != 0 {
        let (min_x, max_x) = if front_x > 0 { (8.0, 16.0) } else { (0.0, 8.0) };
        sixteenths([min_x, step.0, 0.0], [max_x, step.1, 16.0])
    } else {
        let (min_z, max_z) = if front_z > 0 { (8.0, 16.0) } else { (0.0, 8.0) };
        sixteenths([0.0, step.0, min_z], [16.0, step.1, max_z])
    };
    let (left_x, left_z) = facing.counter_clockwise().vector();
    let (right_x, right_z) = facing.clockwise().vector();
    let mut volumes = vec![sixteenths([0.0, base.0, 0.0], [16.0, base.1, 16.0])];
    match text(states, "minecraft:corner") {
        "outer_left" => volumes.push(octant(front_x + left_x, front_z + left_z)),
        "outer_right" => volumes.push(octant(front_x + right_x, front_z + right_z)),
        "inner_left" => volumes.extend([half, octant(-front_x + left_x, -front_z + left_z)]),
        "inner_right" => volumes.extend([half, octant(-front_x + right_x, -front_z + right_z)]),
        _ => volumes.push(half),
    }
    volumes
}

pub fn trapdoor(states: &BlockStates) -> Vec<CollisionVolume> {
    if flag(states, "open_bit") {
        let side = match int(states, "direction") {
            0 => Side::West,
            1 => Side::East,
            2 => Side::North,
            _ => Side::South,
        };
        vec![side.panel(DOOR_THICKNESS, 0.0, 1.0)]
    } else if flag(states, "upside_down_bit") {
        vec![blocks([0.0, 1.0 - DOOR_THICKNESS, 0.0], [1.0, 1.0, 1.0])]
    } else {
        vec![blocks([0.0, 0.0, 0.0], [1.0, DOOR_THICKNESS, 1.0])]
    }
}

pub fn door(states: &BlockStates) -> Vec<CollisionVolume> {
    let cardinal = Side::named(text(states, "minecraft:cardinal_direction"));
    let side = match (flag(states, "open_bit"), flag(states, "door_hinge_bit")) {
        (false, _) => cardinal.clockwise(),
        (true, true) => cardinal,
        (true, false) => cardinal.clockwise().clockwise(),
    };
    vec![side.panel(DOOR_THICKNESS, 0.0, 1.0)]
}

pub fn fence_gate(states: &BlockStates) -> Vec<CollisionVolume> {
    if flag(states, "open_bit") {
        return Vec::new();
    }
    match Side::named(text(states, "minecraft:cardinal_direction")) {
        Side::North | Side::South => vec![sixteenths([0.0, 0.0, 6.0], [16.0, TALL, 10.0])],
        Side::East | Side::West => vec![sixteenths([6.0, 0.0, 0.0], [10.0, TALL, 16.0])],
    }
}

fn connected(states: &BlockStates, side: &str) -> bool {
    flag(states, &format!("minecraft:connection_{side}"))
}

pub fn fence(states: &BlockStates) -> Vec<CollisionVolume> {
    let mut volumes = vec![sixteenths([6.0, 0.0, 6.0], [10.0, TALL, 10.0])];
    let arms = [
        ("north", [6.0, 0.0, 0.0], [10.0, TALL, 6.0]),
        ("south", [6.0, 0.0, 10.0], [10.0, TALL, 16.0]),
        ("east", [10.0, 0.0, 6.0], [16.0, TALL, 10.0]),
        ("west", [0.0, 0.0, 6.0], [6.0, TALL, 10.0]),
    ];
    for (side, min, max) in arms {
        if connected(states, side) {
            volumes.push(sixteenths(min, max));
        }
    }
    volumes
}

pub fn pane(states: &BlockStates) -> Vec<CollisionVolume> {
    let (north, south, east, west) = (connected(states, "north"), connected(states, "south"), connected(states, "east"), connected(states, "west"));
    if !(north || south || east || west) {
        return vec![sixteenths([7.0, 0.0, 7.0], [9.0, 16.0, 9.0])];
    }
    let mut volumes = Vec::new();
    if east || west {
        let min_x = if west { 0.0 } else { 8.0 };
        let max_x = if east { 16.0 } else { 8.0 };
        volumes.push(sixteenths([min_x, 0.0, 7.0], [max_x, 16.0, 9.0]));
    }
    if north || south {
        let min_z = if north { 0.0 } else { 8.0 };
        let max_z = if south { 16.0 } else { 8.0 };
        volumes.push(sixteenths([7.0, 0.0, min_z], [9.0, 16.0, max_z]));
    }
    volumes
}

pub fn wall(states: &BlockStates) -> Vec<CollisionVolume> {
    let arm = |side: &str| text(states, &format!("wall_connection_type_{side}")) != "none";
    let (north, south, east, west) = (arm("north"), arm("south"), arm("east"), arm("west"));
    let mut min_x = if west { 0.0 } else { 4.0 };
    let mut min_z = if north { 0.0 } else { 4.0 };
    let mut max_x = if east { 16.0 } else { 12.0 };
    let mut max_z = if south { 16.0 } else { 12.0 };
    if !flag(states, "wall_post_bit") {
        if north && south && !east && !west {
            min_x = 5.0;
            max_x = 11.0;
        } else {
            min_z = 0.0;
            if !north {
                if south {
                    min_z = 4.0;
                    max_z = 16.0;
                } else if west {
                    min_x = 0.0;
                    min_z = if east { 5.0 } else { 4.0 };
                    max_z = if east { 11.0 } else { 12.0 };
                } else {
                    min_x = 4.0;
                    min_z = 4.0;
                    max_z = 12.0;
                }
            }
        }
    }
    vec![sixteenths([min_x, 0.0, min_z], [max_x, TALL, max_z])]
}

pub fn hopper(states: &BlockStates) -> Vec<CollisionVolume> {
    let spout = match int(states, "facing_direction") {
        2 => sixteenths([6.0, 4.0, 0.0], [10.0, 8.0, 4.0]),
        3 => sixteenths([6.0, 4.0, 12.0], [10.0, 8.0, 16.0]),
        4 => sixteenths([0.0, 4.0, 6.0], [4.0, 8.0, 10.0]),
        5 => sixteenths([12.0, 4.0, 6.0], [16.0, 8.0, 10.0]),
        _ => sixteenths([6.0, 0.0, 6.0], [10.0, 4.0, 10.0]),
    };
    vec![
        sixteenths([0.0, 10.0, 0.0], [16.0, 11.0, 16.0]),
        sixteenths([0.0, 11.0, 0.0], [2.0, 16.0, 16.0]),
        sixteenths([14.0, 11.0, 0.0], [16.0, 16.0, 16.0]),
        sixteenths([2.0, 11.0, 0.0], [14.0, 16.0, 2.0]),
        sixteenths([2.0, 11.0, 14.0], [14.0, 16.0, 16.0]),
        sixteenths([4.0, 4.0, 4.0], [12.0, 10.0, 12.0]),
        spout,
    ]
}

fn vessel(floor: f32) -> Vec<CollisionVolume> {
    vec![
        sixteenths([0.0, 0.0, 0.0], [16.0, floor, 16.0]),
        sixteenths([0.0, 0.0, 0.0], [2.0, 16.0, 16.0]),
        sixteenths([14.0, 0.0, 0.0], [16.0, 16.0, 16.0]),
        sixteenths([2.0, 0.0, 0.0], [14.0, 16.0, 2.0]),
        sixteenths([2.0, 0.0, 14.0], [14.0, 16.0, 16.0]),
    ]
}

pub fn cauldron(_: &BlockStates) -> Vec<CollisionVolume> {
    vessel(5.0)
}

pub fn composter(states: &BlockStates) -> Vec<CollisionVolume> {
    const FLOORS: [f32; 9] = [2.0, 3.0, 5.0, 7.0, 9.0, 11.0, 13.0, 15.0, 15.0];
    vessel(FLOORS[int(states, "composter_fill_level").clamp(0, 8) as usize])
}

pub fn brewing_stand(_: &BlockStates) -> Vec<CollisionVolume> {
    vec![sixteenths([7.0, 0.0, 7.0], [9.0, 14.0, 9.0]), sixteenths([0.0, 0.0, 0.0], [16.0, 2.0, 16.0])]
}

fn growth(states: &BlockStates, height: f32, inset: f32) -> Vec<CollisionVolume> {
    let far = 16.0 - inset;
    let volume = match text(states, "minecraft:block_face") {
        "down" => sixteenths([inset, 16.0 - height, inset], [far, 16.0, far]),
        "north" => sixteenths([inset, inset, 16.0 - height], [far, far, 16.0]),
        "south" => sixteenths([inset, inset, 0.0], [far, far, height]),
        "west" => sixteenths([16.0 - height, inset, inset], [16.0, far, far]),
        "east" => sixteenths([0.0, inset, inset], [height, far, far]),
        _ => sixteenths([inset, 0.0, inset], [far, height, far]),
    };
    vec![volume]
}

pub fn amethyst_cluster(states: &BlockStates) -> Vec<CollisionVolume> {
    growth(states, 7.0, 3.0)
}

pub fn large_amethyst_bud(states: &BlockStates) -> Vec<CollisionVolume> {
    growth(states, 5.0, 3.0)
}

pub fn medium_amethyst_bud(states: &BlockStates) -> Vec<CollisionVolume> {
    growth(states, 4.0, 3.0)
}

pub fn small_amethyst_bud(states: &BlockStates) -> Vec<CollisionVolume> {
    growth(states, 3.0, 4.0)
}

pub fn candle(states: &BlockStates) -> Vec<CollisionVolume> {
    vec![match int(states, "candles") {
        0 => sixteenths([7.0, 0.0, 7.0], [9.0, 6.0, 9.0]),
        1 => sixteenths([5.0, 0.0, 7.0], [11.0, 6.0, 10.0]),
        2 => sixteenths([5.0, 0.0, 6.0], [10.0, 6.0, 11.0]),
        _ => sixteenths([5.0, 0.0, 5.0], [11.0, 6.0, 10.0]),
    }]
}

pub fn snow_layer(states: &BlockStates) -> Vec<CollisionVolume> {
    match int(states, "height") {
        0 => Vec::new(),
        height => vec![sixteenths([0.0, 0.0, 0.0], [16.0, height as f32 * 2.0, 16.0])],
    }
}

pub fn cake(states: &BlockStates) -> Vec<CollisionVolume> {
    let eaten = int(states, "bite_counter").clamp(0, 6) as f32;
    vec![sixteenths([1.0 + 2.0 * eaten, 0.0, 1.0], [15.0, 8.0, 15.0])]
}

pub fn lantern(states: &BlockStates) -> Vec<CollisionVolume> {
    if flag(states, "hanging") {
        vec![sixteenths([5.0, 2.0, 5.0], [11.0, 10.0, 11.0])]
    } else {
        vec![sixteenths([5.0, 0.0, 5.0], [11.0, 8.0, 11.0])]
    }
}

pub fn chain(states: &BlockStates) -> Vec<CollisionVolume> {
    vec![match text(states, "pillar_axis") {
        "x" => sixteenths([0.0, 6.5, 6.5], [16.0, 9.5, 9.5]),
        "z" => sixteenths([6.5, 6.5, 0.0], [9.5, 9.5, 16.0]),
        _ => sixteenths([6.5, 0.0, 6.5], [9.5, 16.0, 9.5]),
    }]
}

pub fn rod(states: &BlockStates) -> Vec<CollisionVolume> {
    vec![match int(states, "facing_direction") {
        2 | 3 => sixteenths([6.0, 6.0, 0.0], [10.0, 10.0, 16.0]),
        4 | 5 => sixteenths([0.0, 6.0, 6.0], [16.0, 10.0, 10.0]),
        _ => sixteenths([6.0, 0.0, 6.0], [10.0, 16.0, 10.0]),
    }]
}

pub fn dripstone(states: &BlockStates) -> Vec<CollisionVolume> {
    let (inset, tip) = match text(states, "dripstone_thickness") {
        "tip" => (5.0, true),
        "merge" => (5.0, false),
        "frustum" => (4.0, false),
        "middle" => (3.0, false),
        _ => (2.0, false),
    };
    let far = 16.0 - inset;
    let hanging = flag(states, "hanging");
    let (low, high) = match (tip, hanging) {
        (true, true) => (5.0, 16.0),
        (true, false) => (0.0, 11.0),
        _ => (0.0, 16.0),
    };
    vec![sixteenths([inset, low, inset], [far, high, far])]
}

pub fn grindstone(states: &BlockStates) -> Vec<CollisionVolume> {
    if text(states, "attachment") != "side" {
        return vec![sixteenths([2.0, 0.0, 2.0], [14.0, 16.0, 14.0])];
    }
    vec![match int(states, "direction") {
        0 | 2 => sixteenths([2.0, 2.0, 0.0], [14.0, 14.0, 16.0]),
        _ => sixteenths([0.0, 2.0, 2.0], [16.0, 14.0, 14.0]),
    }]
}

pub fn shelf(states: &BlockStates) -> Vec<CollisionVolume> {
    vec![match Side::named(text(states, "minecraft:cardinal_direction")) {
        Side::South => sixteenths([0.0, 0.0, 0.0], [16.0, 16.0, 5.0]),
        Side::West => sixteenths([11.0, 0.0, 0.0], [16.0, 16.0, 16.0]),
        Side::North => sixteenths([0.0, 0.0, 11.0], [16.0, 16.0, 16.0]),
        Side::East => sixteenths([0.0, 0.0, 0.0], [5.0, 16.0, 16.0]),
    }]
}

pub fn hanging_sign(states: &BlockStates) -> Vec<CollisionVolume> {
    if flag(states, "hanging") {
        return Vec::new();
    }
    vec![match int(states, "facing_direction") {
        2 | 3 => sixteenths([0.0, 14.0, 6.0], [16.0, 16.0, 10.0]),
        _ => sixteenths([6.0, 14.0, 0.0], [10.0, 16.0, 16.0]),
    }]
}

pub fn big_dripleaf(states: &BlockStates) -> Vec<CollisionVolume> {
    if !flag(states, "big_dripleaf_head") {
        return Vec::new();
    }
    match text(states, "big_dripleaf_tilt") {
        "full_tilt" => Vec::new(),
        "partial_tilt" => vec![sixteenths([0.0, 11.0, 0.0], [16.0, 13.0, 16.0])],
        _ => vec![sixteenths([0.0, 11.0, 0.0], [16.0, 15.0, 16.0])],
    }
}

pub fn pale_moss_carpet(states: &BlockStates) -> Vec<CollisionVolume> {
    if flag(states, "upper_block_bit") {
        Vec::new()
    } else {
        vec![sixteenths([0.0, 0.0, 0.0], [16.0, 1.0, 16.0])]
    }
}

#[cfg(test)]
mod tests {
    use crate::block_definition::BlockDefinition;
    use crate::component::collision_box_component::CollisionBoxComponent;
    use crate::component::collision_boxes_component::CollisionBoxesComponent;
    use crate::r#impl::allium::ALLIUM;
    use crate::r#impl::amethyst_cluster::AMETHYST_CLUSTER;
    use crate::r#impl::cobblestone_wall::COBBLESTONE_WALL;
    use crate::r#impl::fence_gate::FENCE_GATE;
    use crate::r#impl::large_amethyst_bud::LARGE_AMETHYST_BUD;
    use crate::r#impl::oak_fence::OAK_FENCE;
    use crate::r#impl::polished_andesite_stairs::POLISHED_ANDESITE_STAIRS;
    use crate::r#impl::small_amethyst_bud::SMALL_AMETHYST_BUD;
    use crate::r#impl::snow_layer::SNOW_LAYER;
    use crate::r#impl::trapdoor::TRAPDOOR;
    use crate::r#impl::white_carpet::WHITE_CARPET;
    use crate::r#impl::white_stained_glass_pane::WHITE_STAINED_GLASS_PANE;
    use crate::r#impl::wooden_door::WOODEN_DOOR;
    use crate::state::block_state::BlockState;
    use glam::Vec3;

    type Box16 = ([f32; 3], [f32; 3]);

    fn shape(definition: &BlockDefinition, wanted: &[(&str, BlockState)]) -> Vec<Box16> {
        let (_, permutations, components) = definition.generate();
        let permutation = permutations
            .values()
            .find(|permutation| wanted.iter().all(|(key, value)| permutation.get_states().get(*key) == Some(value)))
            .expect("permutation");
        let components = &components[&permutation.get_hash()];
        let sixteenths = |origin: Vec3, size: Vec3| ((origin * 16.0).to_array(), ((origin + size) * 16.0).to_array());
        if let Some(boxes) = components.get::<CollisionBoxesComponent>() {
            return boxes.volumes.iter().map(|volume| sixteenths(volume.origin, volume.size)).collect();
        }
        match components.get::<CollisionBoxComponent>() {
            Some(single) if !single.enabled => Vec::new(),
            Some(single) => vec![sixteenths(single.origin, single.size)],
            None => vec![([0.0; 3], [16.0; 3])],
        }
    }

    fn sorted(mut boxes: Vec<Box16>) -> Vec<Box16> {
        boxes.sort_by(|first, second| first.partial_cmp(second).unwrap());
        boxes
    }

    fn stairs(direction: i32, upside_down: bool, corner: &str) -> Vec<Box16> {
        sorted(shape(
            &POLISHED_ANDESITE_STAIRS,
            &[("weirdo_direction", direction.into()), ("upside_down_bit", upside_down.into()), ("minecraft:corner", corner.into())],
        ))
    }

    #[test]
    fn straight_stairs_are_a_slab_and_a_half_step_toward_the_facing() {
        let slab = ([0.0, 0.0, 0.0], [16.0, 8.0, 16.0]);
        assert_eq!(stairs(0, false, "none"), sorted(vec![slab, ([8.0, 8.0, 0.0], [16.0, 16.0, 16.0])]));
        assert_eq!(stairs(1, false, "none"), sorted(vec![slab, ([0.0, 8.0, 0.0], [8.0, 16.0, 16.0])]));
        assert_eq!(stairs(2, false, "none"), sorted(vec![slab, ([0.0, 8.0, 8.0], [16.0, 16.0, 16.0])]));
        assert_eq!(stairs(3, false, "none"), sorted(vec![slab, ([0.0, 8.0, 0.0], [16.0, 16.0, 8.0])]));
    }

    #[test]
    fn upside_down_stairs_hang_the_slab_from_the_top() {
        let slab = ([0.0, 8.0, 0.0], [16.0, 16.0, 16.0]);
        assert_eq!(stairs(0, true, "none"), sorted(vec![slab, ([8.0, 0.0, 0.0], [16.0, 8.0, 16.0])]));
        assert_eq!(stairs(3, true, "none"), sorted(vec![slab, ([0.0, 0.0, 0.0], [16.0, 8.0, 8.0])]));
    }

    #[test]
    fn corner_stairs_keep_one_or_three_octants_of_the_step() {
        let slab = ([0.0, 0.0, 0.0], [16.0, 8.0, 16.0]);
        assert_eq!(stairs(3, false, "outer_left"), sorted(vec![slab, ([0.0, 8.0, 0.0], [8.0, 16.0, 8.0])]));
        assert_eq!(stairs(3, false, "outer_right"), sorted(vec![slab, ([8.0, 8.0, 0.0], [16.0, 16.0, 8.0])]));
        assert_eq!(
            stairs(3, false, "inner_left"),
            sorted(vec![slab, ([0.0, 8.0, 0.0], [16.0, 16.0, 8.0]), ([0.0, 8.0, 8.0], [8.0, 16.0, 16.0])])
        );
        assert_eq!(
            stairs(0, false, "inner_right"),
            sorted(vec![slab, ([8.0, 8.0, 0.0], [16.0, 16.0, 16.0]), ([0.0, 8.0, 8.0], [8.0, 16.0, 16.0])])
        );
    }

    #[test]
    fn amethyst_clusters_point_toward_their_block_face() {
        let cluster = |face: &str| shape(&AMETHYST_CLUSTER, &[("minecraft:block_face", face.into())]);
        assert_eq!(cluster("up"), vec![([3.0, 0.0, 3.0], [13.0, 7.0, 13.0])]);
        assert_eq!(cluster("down"), vec![([3.0, 9.0, 3.0], [13.0, 16.0, 13.0])]);
        assert_eq!(cluster("north"), vec![([3.0, 3.0, 9.0], [13.0, 13.0, 16.0])]);
        assert_eq!(cluster("south"), vec![([3.0, 3.0, 0.0], [13.0, 13.0, 7.0])]);
        assert_eq!(cluster("west"), vec![([9.0, 3.0, 3.0], [16.0, 13.0, 13.0])]);
        assert_eq!(cluster("east"), vec![([0.0, 3.0, 3.0], [7.0, 13.0, 13.0])]);
    }

    #[test]
    fn amethyst_buds_are_smaller_than_the_cluster() {
        let up = [("minecraft:block_face", "up".into())];
        assert_eq!(shape(&LARGE_AMETHYST_BUD, &up), vec![([3.0, 0.0, 3.0], [13.0, 5.0, 13.0])]);
        assert_eq!(shape(&SMALL_AMETHYST_BUD, &up), vec![([4.0, 0.0, 4.0], [12.0, 3.0, 12.0])]);
    }

    #[test]
    fn plants_have_no_collision_and_carpets_and_snow_are_thin() {
        assert!(shape(&ALLIUM, &[]).is_empty());
        assert_eq!(shape(&WHITE_CARPET, &[]), vec![([0.0; 3], [16.0, 1.0, 16.0])]);
        let snow = |height: i32| shape(&SNOW_LAYER, &[("height", height.into()), ("covered_bit", false.into())]);
        assert!(snow(0).is_empty());
        assert_eq!(snow(3), vec![([0.0; 3], [16.0, 6.0, 16.0])]);
        assert_eq!(snow(7), vec![([0.0; 3], [16.0, 14.0, 16.0])]);
    }

    #[test]
    fn fences_and_walls_are_one_and_a_half_blocks_tall_with_arms_for_connections() {
        let fence = |north: bool| {
            shape(
                &OAK_FENCE,
                &[
                    ("minecraft:connection_north", north.into()),
                    ("minecraft:connection_south", false.into()),
                    ("minecraft:connection_east", false.into()),
                    ("minecraft:connection_west", false.into()),
                ],
            )
        };
        assert_eq!(fence(false), vec![([6.0, 0.0, 6.0], [10.0, 24.0, 10.0])]);
        let north = fence(true);
        assert_eq!(north.len(), 2);
        assert_eq!(north[1], ([6.0, 0.0, 0.0], [10.0, 24.0, 6.0]));
        let wall = |post: bool, north: &str, south: &str| {
            shape(
                &COBBLESTONE_WALL,
                &[
                    ("wall_post_bit", post.into()),
                    ("wall_connection_type_north", north.into()),
                    ("wall_connection_type_south", south.into()),
                    ("wall_connection_type_east", "none".into()),
                    ("wall_connection_type_west", "none".into()),
                ],
            )
        };
        assert_eq!(wall(true, "none", "none"), vec![([4.0, 0.0, 4.0], [12.0, 24.0, 12.0])]);
        assert_eq!(wall(false, "tall", "short"), vec![([5.0, 0.0, 0.0], [11.0, 24.0, 16.0])]);
        assert_eq!(wall(true, "tall", "short"), vec![([4.0, 0.0, 0.0], [12.0, 24.0, 16.0])]);
        assert_eq!(wall(false, "short", "none"), vec![([4.0, 0.0, 0.0], [12.0, 24.0, 12.0])]);
    }

    #[test]
    fn panes_have_a_thin_post() {
        let pane = |east: bool| {
            shape(
                &WHITE_STAINED_GLASS_PANE,
                &[
                    ("minecraft:connection_north", false.into()),
                    ("minecraft:connection_south", false.into()),
                    ("minecraft:connection_west", false.into()),
                    ("minecraft:connection_east", east.into()),
                ],
            )
        };
        assert_eq!(pane(false), vec![([7.0, 0.0, 7.0], [9.0, 16.0, 9.0])]);
        assert_eq!(pane(true), vec![([8.0, 0.0, 7.0], [16.0, 16.0, 9.0])]);
    }

    #[test]
    fn open_fence_gates_do_not_collide() {
        let gate = |direction: &str, open: bool| shape(&FENCE_GATE, &[("minecraft:cardinal_direction", direction.into()), ("open_bit", open.into())]);
        assert!(gate("south", true).is_empty());
        assert_eq!(gate("south", false), vec![([0.0, 0.0, 6.0], [16.0, 24.0, 10.0])]);
        assert_eq!(gate("east", false), vec![([6.0, 0.0, 0.0], [10.0, 24.0, 16.0])]);
    }

    #[test]
    fn trapdoors_follow_open_direction_and_half() {
        let door = |open: bool, direction: i32, top: bool| shape(&TRAPDOOR, &[("open_bit", open.into()), ("direction", direction.into()), ("upside_down_bit", top.into())]);
        assert_eq!(door(false, 0, false).len(), 1);
        assert!(door(false, 0, false)[0].1[1] < 4.0);
        assert!(door(false, 0, true)[0].0[1] > 12.0);
        assert!(door(true, 0, false)[0].1[0] < 4.0);
        assert!(door(true, 1, false)[0].0[0] > 12.0);
        assert!(door(true, 2, false)[0].1[2] < 4.0);
        assert!(door(true, 3, false)[0].0[2] > 12.0);
    }

    #[test]
    fn closed_doors_sit_clockwise_of_their_cardinal_direction_and_swing_with_the_hinge() {
        let door = |direction: &str, open: bool, hinge: bool| {
            shape(
                &WOODEN_DOOR,
                &[
                    ("minecraft:cardinal_direction", direction.into()),
                    ("open_bit", open.into()),
                    ("door_hinge_bit", hinge.into()),
                    ("upper_block_bit", false.into()),
                ],
            )[0]
        };
        assert!(door("north", false, false).0[0] > 12.0);
        assert!(door("east", false, false).0[2] > 12.0);
        assert!(door("south", false, false).1[0] < 4.0);
        assert!(door("west", false, false).1[2] < 4.0);
        assert!(door("north", true, true).1[2] < 4.0);
        assert!(door("north", true, false).0[2] > 12.0);
    }
}
