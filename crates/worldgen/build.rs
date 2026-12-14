use std::collections::BTreeMap;
use std::env;
use std::fmt::Write;
use std::fs;
use std::path::{MAIN_SEPARATOR, PathBuf};

use walkdir::WalkDir;

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    embed_resources(&out);
    generate_biomes(&out);
}

fn embed_resources(out: &std::path::Path) {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR")).join("resources");
    println!("cargo:rerun-if-changed=resources");
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for entry in WalkDir::new(&root).into_iter().map(|entry| entry.expect("readable resource")) {
        if !entry.file_type().is_file() || entry.file_name() == "README.md" {
            continue;
        }
        let name = entry.path().strip_prefix(&root).expect("file under resources").to_string_lossy().replace(MAIN_SEPARATOR, "/");
        files.push((name, entry.into_path()));
    }
    files.sort();
    let mut source = String::from(
        "pub static CHORUS_FILES: &[(&str, &[u8])] = &[
",
    );
    for (name, path) in files {
        writeln!(source, "    ({name:?}, include_bytes!({:?})),", path.to_string_lossy()).expect("table row");
    }
    source.push_str(
        "];
",
    );
    fs::write(out.join("chorus_files.rs"), source).expect("resource table");
}

fn generate_biomes(out: &std::path::Path) {
    let ids: BTreeMap<String, i32> = serde_json::from_slice(bedrock_vanilla::get(bedrock_vanilla::ids(), "ids/biomes.json").expect("ids/biomes.json")).expect("biome ids are json");
    let climate: BTreeMap<String, serde_json::Value> =
        serde_json::from_slice(bedrock_vanilla::get(bedrock_vanilla::climate(), "climate/biome_climate.json").expect("climate/biome_climate.json")).expect("biome climate is json");
    let mut generated: Vec<(&str, i32)> = climate
        .keys()
        .map(|name| (name.as_str(), *ids.get(name).unwrap_or_else(|| panic!("the climate biome {name} has no id"))))
        .collect();
    generated.sort_by_key(|&(_, id)| id);
    let mut source = String::from("impl Biome {\n");
    for (name, _) in &generated {
        writeln!(source, "    pub const {}: Biome = Biome::new({name:?});", name.to_ascii_uppercase()).expect("constant");
    }
    let all: Vec<String> = generated.iter().map(|(name, _)| format!("Biome::{}", name.to_ascii_uppercase())).collect();
    writeln!(source, "    pub const ALL: [Biome; {}] = [{}];\n}}", generated.len(), all.join(", ")).expect("list");
    source.push_str("\npub mod pack_ids {\n");
    for (name, id) in &ids {
        writeln!(source, "    pub const {}: i32 = {id};", name.to_ascii_uppercase()).expect("pack id");
    }
    source.push_str("}\n");
    fs::write(out.join("biome_constants.rs"), source).expect("biome constants");
}
