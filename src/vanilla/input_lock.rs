use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::player::input_lock::InputLocks;
use crate::vanilla::gamemode::SentGamemode;
use bedrock::protocol::v944::packets::UpdateClientInputLocksPacket;
use bevy_ecs::prelude::*;

pub fn input_locks_packet(locks: InputLocks) -> BedrockProtocol {
    BedrockProtocol::UpdateClientInputLocksPacket(
        UpdateClientInputLocksPacket {
            input_lock_component_data: locks.bits(),
        }
        .into(),
    )
}

pub fn sync_input_locks(mut players: Query<(&InputLocks, &mut Session, Ref<SentGamemode>), Or<(Changed<InputLocks>, Added<SentGamemode>)>>) {
    for (locks, mut session, joined) in &mut players {
        if joined.is_added() && locks.is_empty() {
            continue;
        }
        session.send(input_locks_packet(*locks));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bedrock::protocol::ProtoVersionPackets;
    use bedrock::protocol::codec::Packet;

    #[test]
    fn locks_go_out_as_one_replacing_mask() {
        let BedrockProtocol::UpdateClientInputLocksPacket(packet) = input_locks_packet(InputLocks::CAMERA | InputLocks::MOVE_RIGHT) else {
            panic!("expected an input locks packet")
        };
        assert_eq!(packet.input_lock_component_data, 0x1002);
        assert_eq!(<<BedrockProtocol as ProtoVersionPackets>::UpdateClientInputLocksPacket as Packet>::ID, 196);
    }
}
