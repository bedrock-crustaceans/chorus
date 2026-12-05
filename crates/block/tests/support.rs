use chorus_block::component::support_component::*;

#[test]
fn the_constants_carry_their_faces() {
    assert_eq!(SupportComponent::TOP.faces, SupportFaces::Top);
    assert_eq!(SupportComponent::ALL.faces, SupportFaces::All);
}

#[test]
fn faces_are_distinct() {
    assert_ne!(SupportFaces::None, SupportFaces::Top);
    assert_ne!(SupportFaces::Top, SupportFaces::All);
    assert_ne!(SupportFaces::None, SupportFaces::All);
}

#[test]
fn blocks_declare_the_support_they_give() {
    use chorus_block::block_registry::BlockRegistry;
    use chorus_vanilla_data::DEFINITIONS;
    use chorus_vanilla_data::block_id;
    let mut registry = BlockRegistry::new();
    registry.register_all(DEFINITIONS.iter().copied());
    let faces = |identifier: &str| {
        let id = registry.get_block_id(identifier)?;
        registry.get_components(id)?.get::<SupportComponent>().map(|support| support.faces)
    };
    assert_eq!(faces(block_id::GRASS_BLOCK), Some(SupportFaces::All));
    assert_eq!(faces(block_id::HOPPER), Some(SupportFaces::Top));
    assert_eq!(faces(block_id::AIR), None);
}
