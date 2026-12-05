use std::fmt;
use std::fs;
use std::io::Read;
use std::path::Path;

use facet::Facet;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Size of each pack chunk sent to the client, the same as gophertunnel's default. RakNet refuses
/// messages over 512 fragments (about 186 KB at the smallest MTU), and pack archives barely compress.
pub const CHUNK_SIZE: u64 = 128 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackKind {
    WorldTemplate,
    Addon,
    Behavior,
    Resources,
    Skins,
}

#[derive(Clone, Debug)]
pub struct ResourcePack {
    pub uuid: Uuid,
    pub name: String,
    pub version: String,
    pub has_scripts: bool,
    /// What the manifest's modules make this pack.
    pub kind: PackKind,
    /// SHA-256 of the pack archive, sent to the client in `ResourcePackDataInfo`.
    pub hash: Vec<u8>,
    data: Vec<u8>,
}

#[derive(Debug)]
pub enum ResourcePackError {
    Io(std::io::Error),
    Zip(zip::result::ZipError),
    Json(facet_json::DeserializeError),
    Version(semver::Error),
    MissingManifest,
}

impl fmt::Display for ResourcePackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "IO error: {e}"),
            Self::Zip(e) => write!(f, "zip error: {e}"),
            Self::Json(e) => write!(f, "JSON error: {e}"),
            Self::Version(e) => write!(f, "invalid version: {e}"),
            Self::MissingManifest => write!(f, "manifest.json not found in archive"),
        }
    }
}

/// The subset of a pack's `manifest.json` the server needs to identify it.
#[derive(Facet, Debug, Clone)]
struct Manifest {
    header: ManifestHeader,
    modules: Vec<ManifestModule>,
}

#[derive(Facet, Debug, Clone)]
struct ManifestHeader {
    name: String,
    version: ManifestVersion,
    uuid: Uuid,
}

#[derive(Facet, Debug, Clone)]
struct ManifestModule {
    #[facet(rename = "type")]
    module_type: String,
}

/// A manifest version, either a vector `[a, b, c]` or a SemVer string.
#[derive(Facet, Debug, Clone)]
#[facet(untagged)]
#[repr(u8)]
enum ManifestVersion {
    Vector([u32; 3]),
    SemVer(String),
}

impl ResourcePack {
    pub fn from_zip(path: impl AsRef<Path>) -> Result<Self, ResourcePackError> {
        let data = fs::read(path.as_ref()).map_err(ResourcePackError::Io)?;
        Self::from_bytes(data)
    }

    pub fn from_bytes(data: Vec<u8>) -> Result<Self, ResourcePackError> {
        let cursor = std::io::Cursor::new(&data);
        let mut archive = zip::ZipArchive::new(cursor).map_err(ResourcePackError::Zip)?;

        let manifest_str = {
            let manifest_name = (0..archive.len())
                .find(|&i| archive.by_index(i).and_then(|f| Ok(f.name()?.ends_with("manifest.json"))).unwrap_or(false))
                .ok_or(ResourcePackError::MissingManifest)?;

            let mut file = archive.by_index(manifest_name).map_err(ResourcePackError::Zip)?;
            let mut s = String::new();
            file.read_to_string(&mut s).map_err(ResourcePackError::Io)?;
            s
        };

        let manifest: Manifest = facet_json::from_str_jsonc(&manifest_str).map_err(ResourcePackError::Json)?;

        let version = format_version(&manifest.header.version).map_err(ResourcePackError::Version)?;
        let has_scripts = manifest.modules.iter().any(|m| m.module_type == "script");
        let kind = pack_kind(&manifest.modules);
        let hash = Sha256::digest(&data).to_vec();

        Ok(Self {
            uuid: manifest.header.uuid,
            name: manifest.header.name,
            version,
            has_scripts,
            kind,
            hash,
            data,
        })
    }

    /// Returns the identifier used in protocol chunk requests: `{uuid}_{version}`.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn pack_id(&self) -> String {
        format!("{}_{}", self.uuid, self.version)
    }

    pub fn size(&self) -> u64 {
        self.data.len() as u64
    }

    pub fn chunk_count(&self) -> u32 {
        self.size().div_ceil(CHUNK_SIZE) as u32
    }

    pub fn get_chunk(&self, chunk_id: u32) -> &[u8] {
        let start = (chunk_id as u64 * CHUNK_SIZE) as usize;
        let end = (start + CHUNK_SIZE as usize).min(self.data.len());
        &self.data[start..end]
    }
}

/// Picks the pack type from the manifest's module types, the way gophertunnel does.
fn pack_kind(modules: &[ManifestModule]) -> PackKind {
    let has = |kind: &str| modules.iter().any(|m| m.module_type == kind);
    let textures = has("resources");
    let behaviours = has("data") || has("script") || has("javascript");

    if has("world_template") {
        PackKind::WorldTemplate
    } else if textures && behaviours {
        PackKind::Addon
    } else if behaviours {
        PackKind::Behavior
    } else if textures {
        PackKind::Resources
    } else {
        PackKind::Skins
    }
}

fn format_version(ver: &ManifestVersion) -> Result<String, semver::Error> {
    match ver {
        ManifestVersion::Vector([a, b, c]) => Ok(format!("{a}.{b}.{c}")),
        ManifestVersion::SemVer(v) => {
            let v = semver::Version::parse(v)?;
            Ok(format!("{}.{}.{}", v.major, v.minor, v.patch))
        }
    }
}
