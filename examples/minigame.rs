use chorus::level::dimension_type::DimensionType;
use chorus::prelude::*;

#[derive(Clone)]
struct ArenaMenu {
    arena: DimensionId,
    height: i32,
}

#[derive(CommandArgs)]
struct ArenaArgs {
    height: Option<i32>,
}

struct MinigamePlugin;

impl Plugin for MinigamePlugin {
    fn build(&self, app: &mut App) {
        app.add_command(Command::new("arena").description("Opens the arena menu").permission(PermissionLevel::Member).run(open_menu))
            .add_observer(join_arena)
            .add_observer(welcome);
    }
}

fn welcome(trigger: On<Add<Player>>, mut commands: Commands) {
    commands
        .entity(trigger.entity)
        .set_gamemode(Gamemode::Adventure)
        .send_title(Title::new("Minigame").subtitle("type /arena"));
}

fn open_menu(input: In<CommandInput<ArenaArgs>>, mut worlds: Worlds, mut arena: Local<Option<DimensionId>>, mut commands: Commands) -> Result<(), CommandMessage> {
    if input.is_console() {
        return Err("players only".into());
    }
    let id = match *arena {
        Some(id) => id,
        None => {
            let builder = WorldBuilder::void(DimensionType::Overworld, 1, worlds.blocks());
            *arena.insert(worlds.create(builder).map_err(|err| err.to_string())?)
        }
    };
    let height = input.args.height.unwrap_or(64);
    let form = Form::Simple(SimpleForm {
        title: "Arena".into(),
        body: format!("Start height {height}"),
        buttons: vec![Button { text: "Join".into(), image: None }],
    });
    commands.entity(input.sender).open_form(ArenaMenu { arena: id, height }, form);
    Ok(())
}

fn join_arena(submitted: On<FormSubmitted<ArenaMenu>>, mut commands: Commands) {
    let menu = submitted.context();
    commands
        .entity(submitted.entity)
        .teleport(Teleport::to(Vec3::new(0.0, menu.height as f32, 0.0)).in_dimension(menu.arena));
}

fn main() {
    App::new().add_plugins(ServerPlugins).add_plugins(MinigamePlugin).run();
}
