use crate::actor::display::DisplayActor;
use crate::actor::query::ActorView;
use crate::actor::storage::ActorIdentifier;
use crate::command::context::CommandContext;
use crate::entity::components::transform::Transform;
use crate::entity::entity_id::PLAYER;
use crate::level::DimensionId;
use crate::player::Player;
use crate::player::experience::Experience;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::identity::PlayerIdentity;
use bevy_ecs::prelude::{Entity, World};
use glam::{Vec2, Vec3};
use rand::seq::SliceRandom;

const NAMESPACE: &str = "minecraft:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectorKind {
    AllPlayers,
    NearestPlayer,
    RandomPlayer,
    Sender,
    AllEntities,
    Initiator,
}

impl SelectorKind {
    fn from_variable(variable: &str) -> Option<Self> {
        Some(match variable {
            "a" => Self::AllPlayers,
            "p" => Self::NearestPlayer,
            "r" => Self::RandomPlayer,
            "s" => Self::Sender,
            "e" => Self::AllEntities,
            "initiator" => Self::Initiator,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Coordinate {
    Absolute(f32),
    Relative(f32),
}

impl Coordinate {
    fn parse(text: &str) -> Option<Self> {
        match text.strip_prefix('~') {
            Some("") => Some(Self::Relative(0.0)),
            Some(offset) => offset.parse().ok().map(Self::Relative),
            None => text.parse().ok().map(Self::Absolute),
        }
    }

    fn resolve(self, origin: f32) -> f32 {
        match self {
            Self::Absolute(value) => value,
            Self::Relative(offset) => origin + offset,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Matcher {
    value: String,
    negated: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selector {
    kind: Option<SelectorKind>,
    types: Vec<Matcher>,
    names: Vec<Matcher>,
    tags: Vec<Matcher>,
    gamemodes: Vec<(Gamemode, bool)>,
    origin: [Option<Coordinate>; 3],
    volume: [Option<f32>; 3],
    max_distance: Option<f32>,
    min_distance: Option<f32>,
    count: Option<i32>,
    max_level: Option<i32>,
    min_level: Option<i32>,
    max_pitch: Option<f32>,
    min_pitch: Option<f32>,
    max_yaw: Option<f32>,
    min_yaw: Option<f32>,
}

struct Candidate {
    entity: Entity,
    player: bool,
    dead: bool,
    identifier: String,
    name: String,
    dimension: DimensionId,
    feet: Vec3,
    rotation: Vec2,
    gamemode: Option<Gamemode>,
    level: i32,
}

impl Selector {
    pub fn kind(&self) -> SelectorKind {
        self.kind.unwrap_or(SelectorKind::Sender)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let body = text.strip_prefix('@').ok_or_else(|| format!("\"{text}\" is not a selector"))?;
        let (variable, arguments) = match body.split_once('[') {
            Some((variable, rest)) => (variable, Some(rest.strip_suffix(']').ok_or_else(|| format!("Expected ']' at the end of {text}"))?)),
            None => (body, None),
        };
        let kind = SelectorKind::from_variable(variable).ok_or_else(|| format!("Unknown selector @{variable}"))?;
        let mut selector = Self { kind: Some(kind), ..Self::default() };
        for argument in arguments.map(split_arguments).transpose()?.unwrap_or_default() {
            selector.apply(&argument)?;
        }
        Ok(selector)
    }

    fn apply(&mut self, argument: &str) -> Result<(), String> {
        let (key, value) = argument.split_once('=').ok_or_else(|| format!("Expected '=' in selector argument \"{argument}\""))?;
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        let (negated, value) = match value.strip_prefix('!') {
            Some(rest) => (true, rest.trim()),
            None => (false, value),
        };
        let value = unquote(value);
        let invalid = || format!("Invalid value \"{value}\" for selector argument {key}");
        let number = || value.parse::<f32>().map_err(|_| invalid());
        let integer = || value.parse::<i32>().map_err(|_| invalid());
        let positive_only = |negated: bool| if negated { Err(format!("Selector argument {key} cannot be negated")) } else { Ok(()) };
        match key.as_str() {
            "type" => self.types.push(Matcher {
                value: if value.contains(':') {
                    value.to_ascii_lowercase()
                } else {
                    format!("{NAMESPACE}{}", value.to_ascii_lowercase())
                },
                negated,
            }),
            "name" => self.names.push(Matcher { value: value.to_owned(), negated }),
            "tag" => self.tags.push(Matcher { value: value.to_owned(), negated }),
            "m" => self.gamemodes.push((parse_gamemode(value).ok_or_else(invalid)?, negated)),
            _ => {
                positive_only(negated)?;
                match key.as_str() {
                    "x" => self.origin[0] = Some(Coordinate::parse(value).ok_or_else(invalid)?),
                    "y" => self.origin[1] = Some(Coordinate::parse(value).ok_or_else(invalid)?),
                    "z" => self.origin[2] = Some(Coordinate::parse(value).ok_or_else(invalid)?),
                    "dx" => self.volume[0] = Some(number()?),
                    "dy" => self.volume[1] = Some(number()?),
                    "dz" => self.volume[2] = Some(number()?),
                    "r" => self.max_distance = Some(number()?),
                    "rm" => self.min_distance = Some(number()?),
                    "c" => self.count = Some(integer()?),
                    "l" => self.max_level = Some(integer()?),
                    "lm" => self.min_level = Some(integer()?),
                    "rx" => self.max_pitch = Some(number()?),
                    "rxm" => self.min_pitch = Some(number()?),
                    "ry" => self.max_yaw = Some(number()?),
                    "rym" => self.min_yaw = Some(number()?),
                    _ => return Err(format!("Unsupported selector argument {key}")),
                }
            }
        }
        Ok(())
    }

    fn spatial(&self) -> bool {
        self.origin.iter().any(Option::is_some) || self.volume.iter().any(Option::is_some) || self.max_distance.is_some() || self.min_distance.is_some()
    }

    pub fn select(&self, context: &CommandContext) -> Vec<Entity> {
        let world = context.world();
        let sender = context.sender();
        let sender_place = candidate(world, sender).map(|candidate| (candidate.dimension, candidate.feet));
        let (dimension, sender_feet) = sender_place.unwrap_or((DimensionId::default(), Vec3::ZERO));
        let origin = Vec3::new(
            self.origin[0].map_or(sender_feet.x, |coordinate| coordinate.resolve(sender_feet.x)),
            self.origin[1].map_or(sender_feet.y, |coordinate| coordinate.resolve(sender_feet.y)),
            self.origin[2].map_or(sender_feet.z, |coordinate| coordinate.resolve(sender_feet.z)),
        );
        let kind = self.kind();
        let players_only = match kind {
            SelectorKind::AllPlayers | SelectorKind::NearestPlayer => true,
            SelectorKind::RandomPlayer => self.types.iter().all(|matcher| matcher.negated),
            SelectorKind::Sender | SelectorKind::AllEntities | SelectorKind::Initiator => false,
        };
        let pool: Vec<Candidate> = match kind {
            SelectorKind::Initiator => Vec::new(),
            SelectorKind::Sender => candidate(world, sender).into_iter().collect(),
            _ => world.iter_entities().filter_map(|entity| candidate(world, entity.id())).collect(),
        };
        let nearest_first = matches!(kind, SelectorKind::NearestPlayer) || (self.count.is_some() && matches!(kind, SelectorKind::AllPlayers | SelectorKind::AllEntities));
        let mut selected: Vec<Candidate> = pool
            .into_iter()
            .filter(|candidate| !players_only || candidate.player)
            .filter(|candidate| kind == SelectorKind::AllPlayers || kind == SelectorKind::Sender || !candidate.dead)
            .filter(|candidate| !(self.spatial() || nearest_first) || candidate.dimension == dimension)
            .filter(|candidate| self.matches(candidate, origin))
            .collect();
        if nearest_first {
            selected.sort_by(|a, b| a.feet.distance_squared(origin).total_cmp(&b.feet.distance_squared(origin)));
            if self.count.is_some_and(|count| count < 0) {
                selected.reverse();
            }
        }
        if kind == SelectorKind::RandomPlayer {
            selected.shuffle(&mut rand::rng());
        }
        let default_count = matches!(kind, SelectorKind::NearestPlayer | SelectorKind::RandomPlayer).then_some(1);
        if let Some(count) = self.count.map(i32::unsigned_abs).or(default_count) {
            selected.truncate(count as usize);
        }
        selected.into_iter().map(|candidate| candidate.entity).collect()
    }

    fn matches(&self, candidate: &Candidate, origin: Vec3) -> bool {
        let types = self.types.iter().all(|matcher| (candidate.identifier == matcher.value) != matcher.negated);
        let names = self.names.iter().all(|matcher| (candidate.name == matcher.value) != matcher.negated);
        let tags = self.tags.iter().all(|matcher| matcher.value.is_empty() != matcher.negated);
        let gamemodes = self.gamemodes.iter().all(|(gamemode, negated)| candidate.gamemode.is_some_and(|own| own == *gamemode) != *negated);
        let distance = candidate.feet.distance(origin);
        let within = self.max_distance.is_none_or(|max| distance <= max) && self.min_distance.is_none_or(|min| distance >= min);
        let in_volume = !self.volume.iter().any(Option::is_some) || {
            let size = Vec3::new(self.volume[0].unwrap_or(0.0), self.volume[1].unwrap_or(0.0), self.volume[2].unwrap_or(0.0));
            let (start, end) = (origin.min(origin + size), origin.max(origin + size) + Vec3::ONE);
            candidate.feet.cmpge(start).all() && candidate.feet.cmplt(end).all()
        };
        let levels = self.max_level.is_none_or(|max| candidate.player && candidate.level <= max) && self.min_level.is_none_or(|min| candidate.player && candidate.level >= min);
        let pitch = candidate.rotation.x;
        let yaw = wrap_degrees(candidate.rotation.y);
        let rotation = self.max_pitch.is_none_or(|max| pitch <= max)
            && self.min_pitch.is_none_or(|min| pitch >= min)
            && self.max_yaw.is_none_or(|max| yaw <= wrap_degrees(max))
            && self.min_yaw.is_none_or(|min| yaw >= wrap_degrees(min));
        types && names && tags && gamemodes && within && in_volume && levels && rotation
    }
}

fn wrap_degrees(degrees: f32) -> f32 {
    let wrapped = degrees.rem_euclid(360.0);
    if wrapped >= 180.0 { wrapped - 360.0 } else { wrapped }
}

fn parse_gamemode(value: &str) -> Option<Gamemode> {
    Some(match value.to_ascii_lowercase().as_str() {
        "0" | "s" | "survival" => Gamemode::Survival,
        "1" | "c" | "creative" => Gamemode::Creative,
        "2" | "a" | "adventure" => Gamemode::Adventure,
        "6" | "spectator" => Gamemode::Spectator,
        _ => return None,
    })
}

fn unquote(value: &str) -> &str {
    value.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).unwrap_or(value)
}

fn split_arguments(arguments: &str) -> Result<Vec<String>, String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for character in arguments.chars() {
        match character {
            '"' => {
                quoted = !quoted;
                current.push(character);
            }
            ',' if !quoted => parts.push(std::mem::take(&mut current)),
            _ => current.push(character),
        }
    }
    if quoted {
        return Err("Unterminated quote in selector".to_owned());
    }
    if !current.trim().is_empty() || !parts.is_empty() {
        parts.push(current);
    }
    Ok(parts.into_iter().filter(|part| !part.trim().is_empty()).collect())
}

fn candidate(world: &World, entity: Entity) -> Option<Candidate> {
    let reference = world.get_entity(entity).ok()?;
    let player = reference.contains::<Player>();
    let identifier = if player { PLAYER } else { reference.get::<ActorIdentifier>()?.0 };
    let feet = reference
        .get_components::<ActorView>()
        .ok()
        .map_or_else(|| reference.get::<Transform>().map(|transform| transform.position), |view| Some(view.feet()))?;
    Some(Candidate {
        entity,
        player,
        dead: reference.contains::<Dead>(),
        identifier: identifier.to_owned(),
        name: actor_name(world, entity),
        dimension: reference.get::<DimensionId>().copied().unwrap_or_default(),
        feet,
        rotation: reference.get::<Transform>().map_or(Vec2::ZERO, |transform| transform.rotation),
        gamemode: reference.get::<Gamemode>().copied(),
        level: reference.get::<Experience>().map_or(0, Experience::level),
    })
}

pub fn actor_name(world: &World, entity: Entity) -> String {
    let Ok(reference) = world.get_entity(entity) else {
        return String::new();
    };
    if let Some(identity) = reference.get::<PlayerIdentity>() {
        return identity.name().to_owned();
    }
    if let Some(display) = reference.get::<DisplayActor>().filter(|display| !display.name.is_empty()) {
        return display.name.clone();
    }
    reference.get::<ActorIdentifier>().map_or_else(String::new, |identifier| readable_identifier(identifier.0))
}

fn readable_identifier(identifier: &str) -> String {
    let path = identifier.split_once(':').map_or(identifier, |(_, path)| path);
    path.split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut characters = word.chars();
            characters.next().map_or_else(String::new, |first| first.to_uppercase().chain(characters).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn split_message(message: &str) -> Result<Vec<MessagePart>, String> {
    let mut parts = Vec::new();
    let mut literal = String::new();
    let mut rest = message;
    let mut at_word_start = true;
    while let Some(character) = rest.chars().next() {
        if character == '@'
            && at_word_start
            && let Some(length) = selector_length(rest)
        {
            if !literal.is_empty() {
                parts.push(MessagePart::Text(std::mem::take(&mut literal)));
            }
            parts.push(MessagePart::Selector(Selector::parse(&rest[..length])?));
            rest = &rest[length..];
            at_word_start = false;
            continue;
        }
        literal.push(character);
        at_word_start = character.is_whitespace();
        rest = &rest[character.len_utf8()..];
    }
    if !literal.is_empty() {
        parts.push(MessagePart::Text(literal));
    }
    Ok(parts)
}

fn selector_length(text: &str) -> Option<usize> {
    let body = &text[1..];
    let variable = body.chars().take_while(|character| character.is_ascii_alphanumeric() || *character == '_').collect::<String>();
    SelectorKind::from_variable(&variable)?;
    let mut length = 1 + variable.len();
    if text[length..].starts_with('[') {
        let mut quoted = false;
        let close = text[length..].char_indices().find(|&(_, character)| {
            if character == '"' {
                quoted = !quoted;
            }
            character == ']' && !quoted
        })?;
        length += close.0 + 1;
    }
    Some(length)
}

#[derive(Clone, Debug, PartialEq)]
pub enum MessagePart {
    Text(String),
    Selector(Selector),
}

pub fn expand_message(context: &CommandContext, parts: &[MessagePart]) -> String {
    let world = context.world();
    parts
        .iter()
        .map(|part| match part {
            MessagePart::Text(text) => text.clone(),
            MessagePart::Selector(selector) => selector.select(context).into_iter().map(|entity| actor_name(world, entity)).collect::<Vec<_>>().join(", "),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectors_parse_their_variable_and_arguments() {
        let selector = Selector::parse("@e[type=zombie, name=!\"Big Bob\",r=5,c=-2,x=~1,m=c]").unwrap();
        assert_eq!(selector.kind(), SelectorKind::AllEntities);
        assert_eq!(
            selector.types,
            vec![Matcher {
                value: "minecraft:zombie".into(),
                negated: false
            }]
        );
        assert_eq!(
            selector.names,
            vec![Matcher {
                value: "Big Bob".into(),
                negated: true
            }]
        );
        assert_eq!((selector.max_distance, selector.count), (Some(5.0), Some(-2)));
        assert_eq!(selector.origin[0], Some(Coordinate::Relative(1.0)));
        assert_eq!(selector.gamemodes, vec![(Gamemode::Creative, false)]);
        assert!(Selector::parse("@q").is_err());
        assert!(Selector::parse("@a[scores={x=1}]").is_err());
        assert!(Selector::parse("@a[r=!3]").is_err());
        assert_eq!(Selector::parse("@initiator").unwrap().kind(), SelectorKind::Initiator);
    }

    #[test]
    fn messages_split_into_text_and_selectors_at_word_starts() {
        let parts = split_message("hi @a and @p[r=3], mail@a.com @x").unwrap();
        assert_eq!(parts.len(), 5);
        assert_eq!(parts[0], MessagePart::Text("hi ".into()));
        assert!(matches!(&parts[1], MessagePart::Selector(selector) if selector.kind() == SelectorKind::AllPlayers));
        assert_eq!(parts[2], MessagePart::Text(" and ".into()));
        assert!(matches!(&parts[3], MessagePart::Selector(selector) if selector.max_distance == Some(3.0)));
        assert_eq!(parts[4], MessagePart::Text(", mail@a.com @x".into()));
        assert!(split_message("@a[r=x]").is_err());
    }

    #[test]
    fn unnamed_actors_read_as_their_identifier() {
        assert_eq!(readable_identifier("minecraft:iron_golem"), "Iron Golem");
        assert_eq!(wrap_degrees(270.0), -90.0);
    }
}
