use serde_json::{Map, Value, json};

const SHAPED: u64 = 0;
const SHAPELESS: u64 = 1;
const CRAFTING_TABLE: &str = "crafting_table";
const ANY_AUX: i64 = -1;

pub fn convert(source: &[u8]) -> Vec<u8> {
    let document: Value = serde_json::from_slice(source).expect("the recipes file is JSON");
    let recipes = document["recipes"].as_array().expect("the recipes file has a recipe list");
    let mut lines = Vec::new();
    let mut skipped = 0;
    for recipe in recipes.iter().filter(|recipe| recipe["block"] == CRAFTING_TABLE) {
        match convert_recipe(recipe) {
            Some(line) => lines.push(line.to_string()),
            None if matches!(recipe["type"].as_u64(), Some(SHAPELESS | SHAPED)) => skipped += 1,
            None => {}
        }
    }
    println!(
        "converted {} crafting table recipes, skipped {skipped} with extra outputs, item data or unknown ingredients",
        lines.len()
    );
    format!("{{\"recipes\":[\n    {}\n]}}\n", lines.join(",\n    ")).into_bytes()
}

fn convert_recipe(recipe: &Value) -> Option<Value> {
    let [output] = recipe["output"].as_array()?.as_slice() else {
        return None;
    };
    if output.get("nbt_b64").is_some() {
        return None;
    }
    let mut entry = Map::new();
    match recipe["type"].as_u64()? {
        SHAPED => {
            entry.insert("type".into(), json!("shaped"));
            entry.insert("pattern".into(), recipe["shape"].clone());
            let key = recipe["input"]
                .as_object()?
                .iter()
                .map(|(symbol, ingredient)| Some((symbol.clone(), ingredient_of(ingredient)?)))
                .collect::<Option<Map<_, _>>>()?;
            entry.insert("key".into(), Value::Object(key));
        }
        SHAPELESS => {
            entry.insert("type".into(), json!("shapeless"));
            let ingredients = recipe["input"].as_array()?.iter().map(ingredient_of).collect::<Option<Vec<_>>>()?;
            entry.insert("ingredients".into(), Value::Array(ingredients));
        }
        _ => return None,
    }
    entry.insert("output".into(), output["id"].clone());
    entry.insert("count".into(), output["count"].clone());
    if let Some(aux) = output.get("damage").and_then(Value::as_i64).filter(|aux| *aux != 0) {
        entry.insert("aux".into(), json!(aux));
    }
    if let Some(priority) = recipe["priority"].as_i64().filter(|priority| *priority != 0) {
        entry.insert("priority".into(), json!(priority));
    }
    Some(Value::Object(entry))
}

fn ingredient_of(ingredient: &Value) -> Option<Value> {
    if ingredient["count"].as_u64() != Some(1) {
        return None;
    }
    match ingredient["type"].as_str()? {
        "name" => {
            let item = ingredient["itemId"].clone();
            match ingredient["auxValue"].as_i64().unwrap_or(ANY_AUX) {
                ANY_AUX => Some(item),
                aux => Some(json!({ "item": item, "aux": aux })),
            }
        }
        "item_tag" => Some(json!({ "tag": ingredient["itemTag"] })),
        _ => None,
    }
}
