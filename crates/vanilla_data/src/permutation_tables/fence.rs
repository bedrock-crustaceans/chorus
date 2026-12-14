use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::collision_boxes_component::{CollisionBoxesComponent, CollisionVolume};
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
        components: [CollisionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
            CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
            CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
            CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
            CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
            CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
        components: [CollisionBoxesComponent::new(&[
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.5, 0.375)),
            CollisionVolume::new(Vec3::new(0.375, 0.0, 0.625), Vec3::new(0.25, 1.5, 0.375)),
            CollisionVolume::new(Vec3::new(0.625, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
            CollisionVolume::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.375, 1.5, 0.25)),
        ])]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.625, 1.0, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.625, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.625, 1.0, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(0.625, 1.0, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(1.0, 1.0, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.375), Vec3::new(1.0, 1.0, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.0, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.25, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.625, 1.0, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.0), Vec3::new(0.625, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.25, 1.0, 0.625))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.625, 1.0, 0.25))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.375, 0.0, 0.375), Vec3::new(0.625, 1.0, 0.625))]
    }),
];
