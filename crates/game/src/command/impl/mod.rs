use crate::command::command_definition::CommandDefinition;

macro_rules! commands {
    ($($module:ident::$command:ident),* $(,)?) => {
        $(pub mod $module;)*

        pub const DEFINITIONS: &[&CommandDefinition] = &[$(&$module::$command),*];
    };
}

commands! {
    help::HELP_COMMAND,
    status::STATUS_COMMAND,
    list::LIST_COMMAND,
    ping::PING_COMMAND,
    say::SAY_COMMAND,
    save::SAVE_COMMAND,
    stop::STOP_COMMAND,
    compact::COMPACT_COMMAND,
    generate::GENERATE_COMMAND,
    locate::LOCATE_COMMAND,

    gamemode::GAMEMODE_COMMAND,
    kill::KILL_COMMAND,
    summon::SUMMON_COMMAND,
    damage::DAMAGE_COMMAND,
    effect::EFFECT_COMMAND,
    give::GIVE_COMMAND,
    xp::XP_COMMAND,
    dimension::DIMENSION_COMMAND,
    tp::TP_COMMAND,
    permission::PERMISSION_COMMAND,

    aimassist::AIMASSIST_COMMAND,
    camerashake::CAMERASHAKE_COMMAND,
    daylock::DAYLOCK_COMMAND,
    weather::WEATHER_COMMAND,

    gamerule::GAMERULE_COMMAND,
    difficulty::DIFFICULTY_COMMAND,
    defaultgamemode::DEFAULTGAMEMODE_COMMAND,
    toggledownfall::TOGGLEDOWNFALL_COMMAND,
    time::TIME_COMMAND,
    setworldspawn::SETWORLDSPAWN_COMMAND,
    spawnpoint::SPAWNPOINT_COMMAND,

    camera::CAMERA_COMMAND,
    transfer::TRANSFER_COMMAND,
}

#[cfg(test)]
mod tests {
    use crate::registry::command_registry::CommandRegistry;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;

    #[test]
    fn the_bedrock_only_commands_are_registered_with_the_others() {
        let mut world = World::new();
        world.run_system_once(CommandRegistry::init).unwrap();
        let registry = world.resource::<CommandRegistry>();
        assert!(registry.get("camera").is_some());
        assert!(registry.get("transfer").is_some());
    }
}
