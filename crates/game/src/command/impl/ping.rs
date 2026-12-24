use crate::command::command_definition::CommandDefinition;
use crate::network::session::SessionLatency;

pub const PING_COMMAND: CommandDefinition = CommandDefinition::new("ping", "Shows your round-trip time to the server", |context, _| {
    if context.is_console() {
        return Err("Only a player has a ping.".into());
    }
    let round_trip = context.get::<SessionLatency>().and_then(|latency| latency.round_trip).ok_or("Your ping has not been measured yet.")?;
    context.reply(format!("Your ping is {} ms", round_trip.as_millis()));
    Ok(())
});
