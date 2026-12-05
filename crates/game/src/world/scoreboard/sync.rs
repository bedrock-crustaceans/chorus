use crate::entity::components::actor_id::ActorId;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::Player;
use crate::player::gamemode::sync::SentGamemode;
use crate::protocol::BedrockProtocol;
use crate::world::scoreboard::{DisplaySlot, ScoreHolder, Scoreboard, ScoreboardChange, SortOrder};
use bedrock::protocol::v662::enums::ObjectiveSortOrder;
use bedrock::protocol::v662::packets::RemoveObjectivePacket;
use bedrock::protocol::v662::packets::SetDisplayObjectivePacket;
use bedrock::protocol::v662::types::ScoreboardId;
use bedrock::protocol::v2168::packets::ScorePacketEntry;
use bedrock::protocol::v2168::packets::SetScorePacket;
use bevy_ecs::prelude::*;

type Holders<'w, 's> = Query<'w, 's, (&'static ActorId, Has<Player>)>;

fn score_entry(board: &Scoreboard, objective: &str, holder: &ScoreHolder, score: i32, holders: &Holders) -> Option<ScorePacketEntry<BedrockProtocol>> {
    let scoreboard_id = ScoreboardId { id: board.holder_id(holder)? };
    let objective_name = objective.to_owned();
    Some(match holder {
        ScoreHolder::Name(name) => ScorePacketEntry::ChangeFakePlayer {
            scoreboard_id,
            objective_name,
            score_value: score,
            fake_player_name: name.clone(),
        },
        ScoreHolder::Actor(entity) => {
            let (actor, is_player) = holders.get(*entity).ok()?;
            if is_player {
                ScorePacketEntry::ChangePlayer {
                    scoreboard_id,
                    objective_name,
                    score_value: score,
                    player_unique_id: actor.unique_id,
                }
            } else {
                ScorePacketEntry::ChangeEntity {
                    scoreboard_id,
                    objective_name,
                    score_value: score,
                    actor_id: actor.unique_id,
                }
            }
        }
    })
}

fn scores(entries: Vec<ScorePacketEntry<BedrockProtocol>>) -> Option<BedrockProtocol> {
    (!entries.is_empty()).then(|| BedrockProtocol::SetScorePacket(SetScorePacket { score_info: entries }.into()))
}

fn remove_objective(objective: &str) -> BedrockProtocol {
    BedrockProtocol::RemoveObjectivePacket(RemoveObjectivePacket { objective_name: objective.to_owned() }.into())
}

fn show_slot(board: &Scoreboard, slot: DisplaySlot, holders: &Holders, packets: &mut Vec<BedrockProtocol>) {
    let Some((name, order)) = board.display(slot) else { return };
    let Some(objective) = board.objective(name) else { return };
    packets.push(BedrockProtocol::SetDisplayObjectivePacket(
        SetDisplayObjectivePacket {
            display_slot_name: slot.name().to_owned(),
            objective_name: name.to_owned(),
            objective_display_name: objective.display_name.clone(),
            criteria_name: objective.criteria.clone(),
            sort_order: match order {
                SortOrder::Ascending => ObjectiveSortOrder::Ascending,
                SortOrder::Descending => ObjectiveSortOrder::Descending,
            },
        }
        .into(),
    ));
    packets.extend(scores(objective.scores().filter_map(|(holder, score)| score_entry(board, name, holder, score, holders)).collect()));
}

pub fn scoreboard_packets(board: &Scoreboard, changes: &[ScoreboardChange], holders: &Holders) -> Vec<BedrockProtocol> {
    let mut packets = Vec::new();
    for change in changes {
        match change {
            ScoreboardChange::Displayed(slot) => show_slot(board, *slot, holders, &mut packets),
            ScoreboardChange::Hidden { objective, .. } => {
                packets.push(remove_objective(objective));
                for slot in DisplaySlot::ALL.into_iter().filter(|slot| board.display(*slot).is_some_and(|(shown, _)| shown == objective)) {
                    show_slot(board, slot, holders, &mut packets);
                }
            }
            ScoreboardChange::ObjectiveRemoved(objective) => packets.push(remove_objective(objective)),
            ScoreboardChange::Score { objective, holder } if board.is_displayed(objective) => {
                let entry = board.get(objective, holder).and_then(|score| score_entry(board, objective, holder, score, holders));
                packets.extend(scores(entry.into_iter().collect()));
            }
            ScoreboardChange::ScoreReset { objective, holder } if board.is_displayed(objective) => {
                let entry = board.holder_id(holder).map(|id| ScorePacketEntry::Remove {
                    scoreboard_id: ScoreboardId { id },
                    objective_name: Some(objective.clone()),
                });
                packets.extend(scores(entry.into_iter().collect()));
            }
            ScoreboardChange::Score { .. } | ScoreboardChange::ScoreReset { .. } => {}
        }
    }
    packets
}

pub fn sync_scoreboard(board: Option<ResMut<Scoreboard>>, holders: Holders, mut sessions: Query<(&mut Session, Ref<SentGamemode>)>) {
    let Some(mut board) = board else { return };
    let changes = board.take_changes();
    let updates = scoreboard_packets(&board, &changes, &holders);
    let mut joined = Vec::new();
    for (mut session, sent) in &mut sessions {
        if session.get_state() != SessionState::Play {
            continue;
        }
        if sent.is_added() {
            if joined.is_empty() {
                DisplaySlot::ALL.into_iter().for_each(|slot| show_slot(&board, slot, &holders, &mut joined));
            }
            joined.iter().cloned().for_each(|packet| session.send(packet));
            continue;
        }
        updates.iter().cloned().for_each(|packet| session.send(packet));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::system::RunSystemOnce;

    fn packets(board: &mut Scoreboard) -> Vec<BedrockProtocol> {
        let changes = board.take_changes();
        let mut world = World::new();
        world.insert_resource(std::mem::take(board));
        let packets = world
            .run_system_once(move |board: Res<Scoreboard>, holders: Holders| scoreboard_packets(&board, &changes, &holders))
            .unwrap();
        *board = world.remove_resource().unwrap();
        packets
    }

    fn kinds(packets: &[BedrockProtocol]) -> Vec<&'static str> {
        packets
            .iter()
            .map(|packet| match packet {
                BedrockProtocol::SetDisplayObjectivePacket(_) => "display",
                BedrockProtocol::SetScorePacket(_) => "score",
                BedrockProtocol::RemoveObjectivePacket(_) => "remove",
                _ => "other",
            })
            .collect()
    }

    #[test]
    fn scores_of_hidden_objectives_are_not_sent() {
        let mut board = Scoreboard::default();
        board.add_objective("kills", "Kills");
        board.set("kills", "Steve", 2);
        assert!(kinds(&packets(&mut board)).is_empty());

        board.set_display(DisplaySlot::Sidebar, "kills", SortOrder::Descending);
        board.set("kills", "Alex", 1);
        assert_eq!(kinds(&packets(&mut board)), vec!["display", "score", "score"]);
    }

    #[test]
    fn clearing_a_slot_removes_the_objective_from_the_client() {
        let mut board = Scoreboard::default();
        board.add_objective("kills", "Kills");
        board.set_display(DisplaySlot::Sidebar, "kills", SortOrder::Descending);
        board.set_display(DisplaySlot::List, "kills", SortOrder::Descending);
        board.take_changes();
        board.clear_display(DisplaySlot::Sidebar);
        assert_eq!(kinds(&packets(&mut board)), vec!["remove", "display"]);
    }
}
