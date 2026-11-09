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
    xp::XP_COMMAND,
    dimension::DIMENSION_COMMAND,
    tp::TP_COMMAND,
    transfer::TRANSFER_COMMAND,
    permission::PERMISSION_COMMAND,

    aimassist::AIMASSIST_COMMAND,
    camera::CAMERA_COMMAND,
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
}
