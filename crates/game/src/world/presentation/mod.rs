pub mod sync;

use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use bedrock::protocol::v766::enums::LevelEvent;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::{Entity, EntityCommands, EntityWorldMut};
use glam::Vec3;

#[derive(Clone, Debug, PartialEq)]
pub struct Title {
    pub text: String,
    pub subtitle: Option<String>,
    pub fade: Option<TitleFade>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TitleFade {
    pub fade_in: i32,
    pub stay: i32,
    pub fade_out: i32,
}

impl Title {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            subtitle: None,
            fade: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn fade(mut self, fade_in: i32, stay: i32, fade_out: i32) -> Self {
        self.fade = Some(TitleFade { fade_in, stay, fade_out });
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TitleDisplay {
    Title(Title),
    Subtitle(String),
    ActionBar(String),
    Times(TitleFade),
    Clear,
    Reset,
}

#[derive(Message, Clone, Debug)]
pub struct TitleRequest {
    pub entity: Entity,
    pub display: TitleDisplay,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub title: String,
    pub content: String,
}

impl Toast {
    pub fn new(title: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            content: content.into(),
        }
    }
}

#[derive(Message, Clone, Debug)]
pub struct ToastRequest {
    pub entity: Entity,
    pub toast: Toast,
}

impl ToastRequest {
    pub fn new(entity: Entity, toast: Toast) -> Self {
        Self { entity, toast }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HudElement {
    PaperDoll,
    Armor,
    ToolTips,
    TouchControls,
    Crosshair,
    HotBar,
    Health,
    ProgressBar,
    Hunger,
    AirBubbles,
    HorseHealth,
    StatusEffects,
    ItemText,
}

impl HudElement {
    pub const ALL: [Self; 13] = [
        Self::PaperDoll,
        Self::Armor,
        Self::ToolTips,
        Self::TouchControls,
        Self::Crosshair,
        Self::HotBar,
        Self::Health,
        Self::ProgressBar,
        Self::Hunger,
        Self::AirBubbles,
        Self::HorseHealth,
        Self::StatusEffects,
        Self::ItemText,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HudVisibility {
    Hide,
    Reset,
}

#[derive(Message, Clone, Debug)]
pub struct HudRequest {
    pub entity: Entity,
    pub elements: Vec<HudElement>,
    pub visibility: HudVisibility,
}

impl HudRequest {
    pub fn hide(entity: Entity, elements: impl IntoIterator<Item = HudElement>) -> Self {
        Self {
            entity,
            elements: elements.into_iter().collect(),
            visibility: HudVisibility::Hide,
        }
    }

    pub fn reset(entity: Entity, elements: impl IntoIterator<Item = HudElement>) -> Self {
        Self {
            entity,
            elements: elements.into_iter().collect(),
            visibility: HudVisibility::Reset,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub name: String,
    pub volume: f32,
    pub pitch: f32,
}

impl Sound {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            volume: 1.0,
            pitch: 1.0,
        }
    }

    pub fn volume(mut self, volume: f32) -> Self {
        self.volume = volume;
        self
    }

    pub fn pitch(mut self, pitch: f32) -> Self {
        self.pitch = pitch;
        self
    }
}

pub trait PresentationCommandsExt {
    fn send_title(&mut self, title: Title) -> &mut Self;
    fn send_subtitle(&mut self, text: impl Into<String>) -> &mut Self;
    fn send_action_bar(&mut self, text: impl Into<String>) -> &mut Self;
    fn set_title_times(&mut self, fade_in: i32, stay: i32, fade_out: i32) -> &mut Self;
    fn clear_title(&mut self) -> &mut Self;
    fn reset_title(&mut self) -> &mut Self;
    fn send_toast(&mut self, toast: Toast) -> &mut Self;
    fn hide_hud(&mut self, elements: impl IntoIterator<Item = HudElement>) -> &mut Self;
    fn reset_hud(&mut self, elements: impl IntoIterator<Item = HudElement>) -> &mut Self;
    fn play_sound(&mut self, sound: Sound) -> &mut Self;
}

fn write_title(entity: EntityWorldMut, display: TitleDisplay) {
    let id = entity.id();
    entity.into_world_mut().write_message(TitleRequest { entity: id, display });
}

impl PresentationCommandsExt for EntityCommands<'_> {
    fn send_title(&mut self, title: Title) -> &mut Self {
        self.queue(move |entity: EntityWorldMut| write_title(entity, TitleDisplay::Title(title)))
    }

    fn send_subtitle(&mut self, text: impl Into<String>) -> &mut Self {
        let text = text.into();
        self.queue(move |entity: EntityWorldMut| write_title(entity, TitleDisplay::Subtitle(text)))
    }

    fn send_action_bar(&mut self, text: impl Into<String>) -> &mut Self {
        let text = text.into();
        self.queue(move |entity: EntityWorldMut| write_title(entity, TitleDisplay::ActionBar(text)))
    }

    fn set_title_times(&mut self, fade_in: i32, stay: i32, fade_out: i32) -> &mut Self {
        self.queue(move |entity: EntityWorldMut| write_title(entity, TitleDisplay::Times(TitleFade { fade_in, stay, fade_out })))
    }

    fn clear_title(&mut self) -> &mut Self {
        self.queue(|entity: EntityWorldMut| write_title(entity, TitleDisplay::Clear))
    }

    fn reset_title(&mut self) -> &mut Self {
        self.queue(|entity: EntityWorldMut| write_title(entity, TitleDisplay::Reset))
    }

    fn send_toast(&mut self, toast: Toast) -> &mut Self {
        self.queue(move |entity: EntityWorldMut| {
            let id = entity.id();
            entity.into_world_mut().write_message(ToastRequest::new(id, toast));
        })
    }

    fn hide_hud(&mut self, elements: impl IntoIterator<Item = HudElement>) -> &mut Self {
        let elements: Vec<HudElement> = elements.into_iter().collect();
        self.queue(move |entity: EntityWorldMut| {
            let id = entity.id();
            entity.into_world_mut().write_message(HudRequest::hide(id, elements));
        })
    }

    fn reset_hud(&mut self, elements: impl IntoIterator<Item = HudElement>) -> &mut Self {
        let elements: Vec<HudElement> = elements.into_iter().collect();
        self.queue(move |entity: EntityWorldMut| {
            let id = entity.id();
            entity.into_world_mut().write_message(HudRequest::reset(id, elements));
        })
    }

    fn play_sound(&mut self, sound: Sound) -> &mut Self {
        self.queue(move |entity: EntityWorldMut| {
            let id = entity.id();
            let position = entity.get::<Transform>().map_or(Vec3::ZERO, |transform| transform.position);
            entity
                .into_world_mut()
                .write_message(PlaySoundRequest::new(Audience::Player(id), sound.name, position).volume(sound.volume).pitch(sound.pitch));
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Audience {
    Player(Entity),
    Dimension(DimensionId),
    Nearby { dimension: DimensionId, radius: f32 },
}

impl Audience {
    pub fn reaches(&self, player: Entity, dimension: DimensionId, eye: Vec3, origin: Vec3) -> bool {
        match *self {
            Self::Player(target) => target == player,
            Self::Dimension(target) => target == dimension,
            Self::Nearby { dimension: target, radius } => target == dimension && eye.distance_squared(origin) <= radius * radius,
        }
    }
}

#[derive(Message, Clone, Debug)]
pub struct PlaySoundRequest {
    pub audience: Audience,
    pub name: String,
    pub position: Vec3,
    pub volume: f32,
    pub pitch: f32,
}

impl PlaySoundRequest {
    pub fn new(audience: Audience, name: impl Into<String>, position: Vec3) -> Self {
        Self {
            audience,
            name: name.into(),
            position,
            volume: 1.0,
            pitch: 1.0,
        }
    }

    pub fn volume(mut self, volume: f32) -> Self {
        self.volume = volume;
        self
    }

    pub fn pitch(mut self, pitch: f32) -> Self {
        self.pitch = pitch;
        self
    }
}

#[derive(Message, Clone, Debug)]
pub struct ParticleRequest {
    pub audience: Audience,
    pub effect: String,
    pub position: Vec3,
}

impl ParticleRequest {
    pub fn new(audience: Audience, effect: impl Into<String>, position: Vec3) -> Self {
        Self {
            audience,
            effect: effect.into(),
            position,
        }
    }
}

#[derive(Message, Clone, Debug)]
pub struct LevelEventDataRequest {
    pub dimension: DimensionId,
    pub event: LevelEvent,
    pub data: nbtx::Value,
}

#[derive(bevy_ecs::system::SystemParam)]
pub struct Presentation<'w> {
    sounds: bevy_ecs::message::MessageWriter<'w, PlaySoundRequest>,
    particles: bevy_ecs::message::MessageWriter<'w, ParticleRequest>,
    titles: bevy_ecs::message::MessageWriter<'w, TitleRequest>,
    toasts: bevy_ecs::message::MessageWriter<'w, ToastRequest>,
    hud: bevy_ecs::message::MessageWriter<'w, HudRequest>,
}

impl Presentation<'_> {
    pub fn play_sound(&mut self, audience: Audience, sound: Sound, position: Vec3) {
        self.sounds.write(PlaySoundRequest::new(audience, sound.name, position).volume(sound.volume).pitch(sound.pitch));
    }

    pub fn spawn_particle(&mut self, audience: Audience, effect: impl Into<String>, position: Vec3) {
        self.particles.write(ParticleRequest::new(audience, effect, position));
    }

    pub fn show_title(&mut self, player: Entity, title: Title) {
        self.titles.write(TitleRequest {
            entity: player,
            display: TitleDisplay::Title(title),
        });
    }

    pub fn show_subtitle(&mut self, player: Entity, text: impl Into<String>) {
        self.titles.write(TitleRequest {
            entity: player,
            display: TitleDisplay::Subtitle(text.into()),
        });
    }

    pub fn show_action_bar(&mut self, player: Entity, text: impl Into<String>) {
        self.titles.write(TitleRequest {
            entity: player,
            display: TitleDisplay::ActionBar(text.into()),
        });
    }

    pub fn set_title_times(&mut self, player: Entity, fade_in: i32, stay: i32, fade_out: i32) {
        self.titles.write(TitleRequest {
            entity: player,
            display: TitleDisplay::Times(TitleFade { fade_in, stay, fade_out }),
        });
    }

    pub fn clear_title(&mut self, player: Entity) {
        self.titles.write(TitleRequest {
            entity: player,
            display: TitleDisplay::Clear,
        });
    }

    pub fn reset_title(&mut self, player: Entity) {
        self.titles.write(TitleRequest {
            entity: player,
            display: TitleDisplay::Reset,
        });
    }

    pub fn show_toast(&mut self, player: Entity, toast: Toast) {
        self.toasts.write(ToastRequest::new(player, toast));
    }

    pub fn hide_hud(&mut self, player: Entity, elements: impl IntoIterator<Item = HudElement>) {
        self.hud.write(HudRequest::hide(player, elements));
    }

    pub fn reset_hud(&mut self, player: Entity, elements: impl IntoIterator<Item = HudElement>) {
        self.hud.write(HudRequest::reset(player, elements));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::world::World;

    #[test]
    fn an_audience_picks_who_hears_it() {
        let mut world = World::new();
        let (near, far) = (world.spawn_empty().id(), world.spawn_empty().id());
        let origin = Vec3::ZERO;
        let nearby = Audience::Nearby {
            dimension: DimensionId(0),
            radius: 16.0,
        };
        assert!(nearby.reaches(near, DimensionId(0), Vec3::new(10.0, 0.0, 0.0), origin));
        assert!(!nearby.reaches(far, DimensionId(0), Vec3::new(20.0, 0.0, 0.0), origin));
        assert!(!nearby.reaches(near, DimensionId(1), Vec3::ZERO, origin));
        assert!(Audience::Player(near).reaches(near, DimensionId(1), Vec3::splat(100.0), origin));
        assert!(!Audience::Player(near).reaches(far, DimensionId(0), Vec3::ZERO, origin));
        assert!(Audience::Dimension(DimensionId(1)).reaches(far, DimensionId(1), Vec3::splat(100.0), origin));
    }
}
