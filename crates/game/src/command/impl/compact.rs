use crate::command::command_definition::CommandDefinition;
use crate::level::levels;
use chorus_core::permission::PermissionLevel;

pub static COMPACT_COMMAND: CommandDefinition = CommandDefinition::new("compact", "Compacts the level database in the background", |context, _| {
    let storage = levels::default_level(context.world()).storage().cloned().ok_or("this level is not saved to disk")?;
    if !storage.schedule_compaction() {
        return Err("the level database is already being compacted".into());
    }
    context.reply("Compacting the level database in the background");
    Ok(())
})
.style(crate::command::style::CommandStyle::Chorus)
.flags(crate::command::command_definition::CommandFlags::HIGHLIGHTED)
.permission(PermissionLevel::Admin);
