use bevy_app::{App, Plugin, Startup};
use chorus_core::config::{AppConfigExt, ConfigSection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

use bevy_ecs::prelude::*;
use tracing::{debug, info, warn};

use crate::resource::resource_pack::ResourcePack;

pub mod resource_pack;

pub struct ResourcePacksPlugin;

impl Plugin for ResourcePacksPlugin {
    fn build(&self, app: &mut App) {
        app.init_config::<PackConfig>().add_systems(Startup, ResourcePacks::load);
    }
}

#[derive(Resource, Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct PackConfig {
    pub resource_directory: PathBuf,
    pub behavior_directory: PathBuf,
    pub force_accept: bool,
    pub force_disable_vibrant_visuals: bool,
}

impl Default for PackConfig {
    fn default() -> Self {
        Self {
            resource_directory: PathBuf::from("resource_packs"),
            behavior_directory: PathBuf::from("behavior_packs"),
            force_accept: false,
            force_disable_vibrant_visuals: false,
        }
    }
}

impl ConfigSection for PackConfig {
    const NAME: &'static str = "packs";
}

#[derive(Resource, Default)]
pub struct ResourcePacks {
    packs: Vec<ResourcePack>,
    by_id: HashMap<String, usize>,
}

impl ResourcePacks {
    pub fn from_packs(packs: Vec<ResourcePack>) -> Self {
        let mut res = Self::default();
        for pack in packs {
            let idx = res.packs.len();
            res.by_id.insert(pack.pack_id(), idx);
            res.packs.push(pack);
        }
        res
    }

    pub fn push(&mut self, pack: ResourcePack) {
        let idx = self.packs.len();
        self.by_id.insert(pack.pack_id(), idx);
        self.packs.push(pack);
    }

    pub fn packs(&self) -> &[ResourcePack] {
        &self.packs
    }

    pub fn get(&self, id: &str) -> Option<&ResourcePack> {
        if let Some(&idx) = self.by_id.get(id) {
            return Some(&self.packs[idx]);
        }
        let uuid_part = id.split('_').next().unwrap_or(id);
        self.packs.iter().find(|p| p.uuid.to_string() == uuid_part)
    }

    #[tracing::instrument(name = "resources", skip_all)]
    pub fn load(packs: Res<PackConfig>, mut commands: Commands) {
        let mut res = ResourcePacks::default();

        for directory in [&packs.resource_directory, &packs.behavior_directory] {
            if let Err(err) = std::fs::create_dir_all(directory) {
                warn!("could not create {}: {err}", directory.display());
            }
        }

        let entries = match std::fs::read_dir(&packs.resource_directory) {
            Ok(e) => e,
            Err(err) => {
                warn!("could not read the resource packs directory: {err}");
                commands.insert_resource(res);
                return;
            }
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if ext != "mcpack" && ext != "zip" {
                continue;
            }

            match ResourcePack::from_zip(&path) {
                Ok(pack) => {
                    debug!("Loaded resource pack '{}' ({})", pack.name, pack.uuid);
                    let idx = res.packs.len();
                    res.by_id.insert(pack.pack_id(), idx);
                    res.packs.push(pack);
                }
                Err(err) => {
                    warn!("skipping {}: {err}", path.file_name().unwrap_or_default().to_string_lossy());
                }
            }
        }

        info!("loaded {} pack(s)", res.packs.len());
        commands.insert_resource(res);
    }
}
