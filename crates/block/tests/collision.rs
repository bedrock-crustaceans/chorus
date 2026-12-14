use chorus_block::block_definition::BlockDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::collision_boxes_component::CollisionBoxesComponent;
use chorus_block::state::block_state::BlockState;
use chorus_vanilla_data::blocks::allium::ALLIUM;
use chorus_vanilla_data::blocks::amethyst_cluster::AMETHYST_CLUSTER;
use chorus_vanilla_data::blocks::cobblestone_wall::COBBLESTONE_WALL;
use chorus_vanilla_data::blocks::fence_gate::FENCE_GATE;
use chorus_vanilla_data::blocks::large_amethyst_bud::LARGE_AMETHYST_BUD;
use chorus_vanilla_data::blocks::oak_fence::OAK_FENCE;
use chorus_vanilla_data::blocks::polished_andesite_stairs::POLISHED_ANDESITE_STAIRS;
use chorus_vanilla_data::blocks::small_amethyst_bud::SMALL_AMETHYST_BUD;
use chorus_vanilla_data::blocks::snow_layer::SNOW_LAYER;
use chorus_vanilla_data::blocks::trapdoor::TRAPDOOR;
use chorus_vanilla_data::blocks::white_carpet::WHITE_CARPET;
use chorus_vanilla_data::blocks::white_stained_glass_pane::WHITE_STAINED_GLASS_PANE;
use chorus_vanilla_data::blocks::wooden_door::WOODEN_DOOR;
use glam::{IVec3, Vec3};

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
        Some(single) => single.shape(IVec3::ZERO, None).map(|shape| sixteenths(shape.min, shape.max - shape.min)).into_iter().collect(),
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
