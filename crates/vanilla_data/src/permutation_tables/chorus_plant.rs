use atomicow::CowArc;
use chorus_block::block_definition::BlockPermutationDefinition;
use chorus_block::component::selection_box_component::SelectionBoxComponent;
use chorus_block::const_permutation;
use glam::Vec3;

pub static PERMUTATIONS: &[CowArc<'static, BlockPermutationDefinition>] = &[
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.875, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.875, 0.875, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.875, 1.0, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.875, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.875, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.125), Vec3::new(0.875, 0.875, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.125), Vec3::new(0.875, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.125), Vec3::new(0.875, 1.0, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.125), Vec3::new(0.875, 1.0, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.125), Vec3::new(1.0, 0.875, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.125), Vec3::new(1.0, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.125), Vec3::new(1.0, 1.0, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.0, 0.125), Vec3::new(1.0, 1.0, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.0), Vec3::new(0.875, 0.75, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.0), Vec3::new(0.875, 0.75, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.0), Vec3::new(0.875, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.0), Vec3::new(0.875, 0.875, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.0), Vec3::new(1.0, 0.75, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.0), Vec3::new(1.0, 0.75, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.0), Vec3::new(1.0, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.0), Vec3::new(1.0, 0.875, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.125), Vec3::new(0.875, 0.75, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.125), Vec3::new(0.875, 0.75, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.125), Vec3::new(0.875, 0.875, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.125), Vec3::new(0.875, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.125), Vec3::new(1.0, 0.75, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.125), Vec3::new(1.0, 0.75, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.125), Vec3::new(1.0, 0.875, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == true,
        components: [SelectionBoxComponent::new(Vec3::new(0.0, 0.125, 0.125), Vec3::new(1.0, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 0.875, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 1.0, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.75, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.875, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.875, 0.875, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.875, 1.0, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.875, 1.0, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.75, 0.875, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.75, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.75, 1.0, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.75, 1.0, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.875, 0.875, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.875, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.875, 1.0, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == true && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.0, 0.125), Vec3::new(0.875, 1.0, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.0), Vec3::new(0.75, 0.75, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.0), Vec3::new(0.75, 0.75, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.0), Vec3::new(0.75, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.0), Vec3::new(0.75, 0.875, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.0), Vec3::new(0.875, 0.75, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.0), Vec3::new(0.875, 0.75, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.0), Vec3::new(0.875, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == true && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.0), Vec3::new(0.875, 0.875, 1.0))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.125), Vec3::new(0.75, 0.75, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.125), Vec3::new(0.75, 0.875, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == false && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.125), Vec3::new(0.75, 0.875, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.125), Vec3::new(0.875, 0.75, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == false && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.125), Vec3::new(0.875, 0.75, 0.875))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == false && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.125), Vec3::new(0.875, 0.875, 0.75))]
    }),
    CowArc::Static(&const_permutation! {
        condition: |it| it["minecraft:connection_down"] == false && it["minecraft:connection_east"] == true && it["minecraft:connection_north"] == false && it["minecraft:connection_south"] == true && it["minecraft:connection_up"] == true && it["minecraft:connection_west"] == false,
        components: [SelectionBoxComponent::new(Vec3::new(0.125, 0.125, 0.125), Vec3::new(0.875, 0.875, 0.875))]
    }),
];
