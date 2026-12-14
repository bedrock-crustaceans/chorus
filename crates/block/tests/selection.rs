use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::selection_box_component::{SelectionBoxComponent, ShapeContext};
use chorus_core::math::Aabb;
use chorus_vanilla_data::DEFINITIONS;
use chorus_vanilla_data::blocks::wooden_door::WOODEN_DOOR;
use glam::IVec3;

fn fixed_extents(selection: &SelectionBoxComponent) -> Aabb {
    let registry = BlockRegistry::new();
    let context = ShapeContext {
        registry: &registry,
        block: BlockId(0),
        position: IVec3::ZERO,
        block_at: &|_| None,
    };
    selection.extents(&context)
}

#[test]
fn every_door_state_selects_the_slab_it_collides_with() {
    let (_, permutations, components) = WOODEN_DOOR.generate();
    assert_eq!(permutations.len(), 32);
    for permutation in permutations.values() {
        let components = &components[&permutation.get_hash()];
        let selection = components.get::<SelectionBoxComponent>().unwrap();
        let collision = components.get::<CollisionBoxComponent>().unwrap();
        assert_eq!(Some(fixed_extents(selection)), collision.shape(IVec3::ZERO, None), "{:?}", permutation.get_states());
    }
}

#[test]
fn both_halves_of_a_door_select_the_same_slab() {
    let (_, permutations, components) = WOODEN_DOOR.generate();
    let slab = |upper: bool, direction: &str, open: bool, hinge: bool| {
        let permutation = permutations
            .values()
            .find(|permutation| {
                let states = permutation.get_states();
                states.get("upper_block_bit") == Some(&upper.into())
                    && states.get("minecraft:cardinal_direction") == Some(&direction.into())
                    && states.get("open_bit") == Some(&open.into())
                    && states.get("door_hinge_bit") == Some(&hinge.into())
            })
            .unwrap();
        fixed_extents(components[&permutation.get_hash()].get::<SelectionBoxComponent>().unwrap())
    };
    for direction in ["north", "east", "south", "west"] {
        for open in [false, true] {
            for hinge in [false, true] {
                assert_eq!(slab(false, direction, open, hinge), slab(true, direction, open, hinge));
            }
        }
    }
    assert_ne!(slab(false, "north", true, false), slab(false, "north", true, true));
}

const TIP_X: Range = (0.25, 0.75);
const BODY_X: Range = (0.0625, 0.9375);

type Range = (f32, f32);

fn registry() -> BlockRegistry {
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    registry
}

fn extents(registry: &BlockRegistry, vine: &str, neighbour: IVec3, neighbour_block: &str) -> Aabb {
    let vine = registry.get_block_id(vine).unwrap();
    let other = registry.get_block_id(neighbour_block).unwrap();
    let block_at = |position: IVec3| -> Option<BlockId> { Some(if position == neighbour { other } else { registry.air() }) };
    let context = ShapeContext {
        registry,
        block: vine,
        position: IVec3::ZERO,
        block_at: &block_at,
    };
    registry.component::<SelectionBoxComponent>(vine).unwrap().extents(&context)
}

fn x_range(shape: Aabb) -> Range {
    (shape.min.x, shape.max.x)
}

#[test]
fn weeping_vines_are_a_tip_unless_another_weeping_vine_hangs_below() {
    let registry = registry();
    let vine = "minecraft:weeping_vines";
    let tip = extents(&registry, vine, IVec3::NEG_Y, "minecraft:stone");
    assert_eq!((x_range(tip), tip.min.y, tip.max.y), (TIP_X, 0.5625, 1.0));
    let tip_above = extents(&registry, vine, IVec3::Y, vine);
    assert_eq!(tip_above, tip);
    let body = extents(&registry, vine, IVec3::NEG_Y, vine);
    assert_eq!((x_range(body), body.min.y, body.max.y), (BODY_X, 0.0, 1.0));
}

#[test]
fn twisting_vines_are_a_tip_unless_another_twisting_vine_grows_above() {
    let registry = registry();
    let vine = "minecraft:twisting_vines";
    let tip = extents(&registry, vine, IVec3::Y, "minecraft:stone");
    assert_eq!((x_range(tip), tip.min.y, tip.max.y), (TIP_X, 0.0, 0.9375));
    let tip_below = extents(&registry, vine, IVec3::NEG_Y, vine);
    assert_eq!(tip_below, tip);
    let body = extents(&registry, vine, IVec3::Y, vine);
    assert_eq!((x_range(body), body.min.y, body.max.y), (BODY_X, 0.0, 1.0));
}

#[test]
fn a_weeping_vine_does_not_join_a_twisting_vine() {
    let registry = registry();
    let tip = extents(&registry, "minecraft:weeping_vines", IVec3::NEG_Y, "minecraft:stone");
    assert_eq!(extents(&registry, "minecraft:weeping_vines", IVec3::NEG_Y, "minecraft:twisting_vines"), tip);
}
