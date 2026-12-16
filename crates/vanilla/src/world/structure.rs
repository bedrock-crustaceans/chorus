use crate::block::BlockId;
use crate::level::DimensionId;
use crate::level::{BlockUpdated, DimensionAccessMut, DimensionsMut};
use crate::schedule::{PlayerStage, Players};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::IVec3;
use nbtx::{Compound, Value, ValueList};
use std::fmt;
use std::sync::Arc;

const STRUCTURE_VOID: i32 = -1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StructureError {
    Nbt(String),
    Missing(&'static str),
    Invalid(&'static str),
}

impl fmt::Display for StructureError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Nbt(message) => write!(formatter, "unreadable structure nbt: {message}"),
            Self::Missing(field) => write!(formatter, "structure is missing `{field}`"),
            Self::Invalid(field) => write!(formatter, "structure field `{field}` is invalid"),
        }
    }
}

impl std::error::Error for StructureError {}

#[derive(Debug, Clone, PartialEq)]
pub struct McStructure {
    pub size: IVec3,
    pub palette: Vec<Compound>,
    pub layers: Vec<Vec<i32>>,
}

fn field<'a>(compound: &'a Compound, key: &'static str) -> Result<&'a Value, StructureError> {
    compound.get(key.as_bytes()).ok_or(StructureError::Missing(key))
}

fn compound<'a>(compound: &'a Compound, key: &'static str) -> Result<&'a Compound, StructureError> {
    match field(compound, key)? {
        Value::Compound(inner) => Ok(inner),
        _ => Err(StructureError::Invalid(key)),
    }
}

impl McStructure {
    pub fn parse(bytes: &[u8]) -> Result<Self, StructureError> {
        let root = match nbtx::from_le_bytes::<Value>(&mut &*bytes).map_err(|error| StructureError::Nbt(error.to_string()))? {
            Value::Compound(root) => root,
            _ => return Err(StructureError::Invalid("root")),
        };
        let size = match field(&root, "size")? {
            Value::List(ValueList::Int(size)) if size.len() == 3 && size.iter().all(|axis| *axis >= 0) => IVec3::new(size[0], size[1], size[2]),
            _ => return Err(StructureError::Invalid("size")),
        };
        let structure = compound(&root, "structure")?;
        let layers = match field(structure, "block_indices")? {
            Value::List(ValueList::List(layers)) => layers
                .iter()
                .map(|layer| match layer {
                    ValueList::Int(indices) => Ok(indices.clone()),
                    _ => Err(StructureError::Invalid("block_indices")),
                })
                .collect::<Result<Vec<_>, _>>()?,
            _ => return Err(StructureError::Invalid("block_indices")),
        };
        let volume = (size.x * size.y * size.z) as usize;
        if layers.iter().any(|layer| layer.len() != volume) {
            return Err(StructureError::Invalid("block_indices"));
        }
        let palette = match field(compound(compound(structure, "palette")?, "default")?, "block_palette")? {
            Value::List(ValueList::Compound(entries)) => entries.clone(),
            Value::List(_) => Vec::new(),
            _ => return Err(StructureError::Invalid("block_palette")),
        };
        if layers.iter().flatten().any(|index| *index != STRUCTURE_VOID && (*index < 0 || *index as usize >= palette.len())) {
            return Err(StructureError::Invalid("block_indices"));
        }
        Ok(Self { size, palette, layers })
    }

    pub fn offset(&self, index: usize) -> IVec3 {
        let index = index as i32;
        let (height, depth) = (self.size.y.max(1), self.size.z.max(1));
        IVec3::new(index / (height * depth), (index / depth) % height, index % depth)
    }

    pub fn blocks(&self) -> impl Iterator<Item = (usize, IVec3, &Compound)> + '_ {
        self.layers.iter().enumerate().flat_map(move |(layer, indices)| {
            indices
                .iter()
                .enumerate()
                .filter(|(_, index)| **index != STRUCTURE_VOID)
                .map(move |(position, index)| (layer, self.offset(position), &self.palette[*index as usize]))
        })
    }
}

pub fn paste_structure(level: &mut dyn DimensionAccessMut, dimension: DimensionId, origin: IVec3, structure: &McStructure, writer: &mut MessageWriter<BlockUpdated>) -> usize {
    let ids: Vec<Option<i32>> = structure.palette.iter().map(|tag| level.resolve_block_tag(dimension, tag)).collect();
    let mut placed = 0;
    for (layer, indices) in structure.layers.iter().enumerate() {
        for (position, index) in indices.iter().enumerate() {
            let Some(id) = usize::try_from(*index).ok().and_then(|index| ids[index]) else { continue };
            let at = origin + structure.offset(position);
            if level.set_block(dimension, at.into(), layer, BlockId(id), writer) {
                placed += 1;
            }
        }
    }
    placed
}

#[derive(Message, Clone, Debug)]
pub struct PasteStructureRequest {
    pub dimension: DimensionId,
    pub origin: IVec3,
    pub structure: Arc<McStructure>,
}

pub fn paste_requested_structures(mut requests: MessageReader<PasteStructureRequest>, level: Option<DimensionsMut>, mut writer: MessageWriter<BlockUpdated>) {
    let Some(mut level) = level else { return };
    for request in requests.read() {
        paste_structure(&mut level, request.dimension, request.origin, &request.structure, &mut writer);
    }
}

pub struct StructurePlugin;

impl Plugin for StructurePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PasteStructureRequest>().add_systems(Players, paste_requested_structures.in_set(PlayerStage::Edit));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str) -> Compound {
        let mut entry = Compound::new();
        entry.insert("name".into(), Value::String(name.into()));
        entry.insert("states".into(), Value::Compound(Compound::new()));
        entry.insert("version".into(), Value::Int(18_100_737));
        entry
    }

    fn structure_bytes(size: [i32; 3], indices: Vec<i32>, palette: Vec<Compound>) -> Vec<u8> {
        let mut default = Compound::new();
        default.insert("block_palette".into(), Value::List(ValueList::Compound(palette)));
        let mut palettes = Compound::new();
        palettes.insert("default".into(), Value::Compound(default));
        let mut structure = Compound::new();
        let void = vec![STRUCTURE_VOID; indices.len()];
        structure.insert("block_indices".into(), Value::List(ValueList::List(vec![ValueList::Int(indices), ValueList::Int(void)])));
        structure.insert("palette".into(), Value::Compound(palettes));
        let mut root = Compound::new();
        root.insert("format_version".into(), Value::Int(1));
        root.insert("size".into(), Value::List(ValueList::Int(size.to_vec())));
        root.insert("structure".into(), Value::Compound(structure));
        nbtx::to_le_bytes(&Value::Compound(root)).unwrap()
    }

    #[test]
    fn blocks_are_laid_out_x_then_y_then_z() {
        let bytes = structure_bytes([2, 2, 2], vec![0, 1, -1, -1, -1, -1, -1, 0], vec![entry("minecraft:stone"), entry("minecraft:dirt")]);
        let structure = McStructure::parse(&bytes).unwrap();
        let blocks: Vec<(usize, IVec3, String)> = structure
            .blocks()
            .map(|(layer, offset, tag)| {
                (
                    layer,
                    offset,
                    match tag.get("name".as_bytes()) {
                        Some(Value::String(name)) => name.to_string(),
                        _ => String::new(),
                    },
                )
            })
            .collect();
        assert_eq!(
            blocks,
            vec![
                (0, IVec3::new(0, 0, 0), "minecraft:stone".into()),
                (0, IVec3::new(0, 0, 1), "minecraft:dirt".into()),
                (0, IVec3::new(1, 1, 1), "minecraft:stone".into()),
            ]
        );
    }

    #[test]
    fn indices_outside_the_palette_are_rejected() {
        let bytes = structure_bytes([1, 1, 1], vec![3], vec![entry("minecraft:stone")]);
        assert_eq!(McStructure::parse(&bytes), Err(StructureError::Invalid("block_indices")));
    }
}
