use super::*;
use crate::block::state::block_state::BlockState;
use crate::player::hunger::Hunger;
use crate::registry::block_registry::BlockRegistry;

fn cake(client: &Client, at: IVec3) -> Option<i32> {
    let block = levels::dimension(client.app.world(), DimensionId(0))?.get_block(at.into(), 0)?;
    let permutation = client.app.world().resource::<BlockRegistry>().get_permutation(block)?;
    match permutation.get_state_value("bite_counter")? {
        BlockState::Int(bites) => Some(*bites),
        _ => None,
    }
}

fn food(client: &Client) -> f32 {
    client.app.world().get::<Hunger>(client.app.session).expect("hunger").food
}

#[test]
fn a_cake_feeds_hungry_players_slice_by_slice() {
    let mut client = join(TestApp::new());
    let floor = FLOOR_HEIGHT as i32 - 1;
    let at = IVec3::new(2, floor + 1, 0);
    client.command("/gamemode creative");
    client.step(2);
    client.take_creative("minecraft:cake", 0);
    client.step(2);
    client.select(0);
    client.step(1);
    client.click(IVec3::new(2, floor, 0), UP, 0);
    client.step(3);
    assert_eq!(cake(&client, at), Some(0));

    client.command("/gamemode survival");
    client.step(3);
    client.select(4);
    client.step(1);
    client.click(at, UP, 4);
    client.step(5);
    assert_eq!(cake(&client, at), Some(0), "a full player ate");

    let session = client.app.session;
    *client.app.app.world_mut().get_mut::<Hunger>(session).expect("hunger") = Hunger::restored(Some(2.0), Some(0.0), Some(0.0));
    for slice in 1..=6 {
        client.click(at, UP, 4);
        client.step(5);
        assert_eq!(cake(&client, at), Some(slice));
        assert_eq!(food(&client), 2.0 + 2.0 * slice as f32);
    }
    client.click(at, UP, 4);
    client.step(5);
    assert_eq!(cake(&client, at), None);
    assert_eq!(food(&client), 16.0);
}
