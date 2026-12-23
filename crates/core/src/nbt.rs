use nbtx::{Compound, DecodeOptions, Value, ValueList};

pub const MAX_BYTES: usize = 64 * 1024;
const MAX_NODES: usize = 4096;
const MAX_DEPTH: usize = 32;
pub const ITEM_HEADER: [u8; 3] = [0xff, 0xff, 1];

pub fn read_item_tag(rest: &mut &[u8]) -> Option<Compound> {
    let options = DecodeOptions {
        max_bytes: MAX_BYTES,
        max_nodes: MAX_NODES,
        max_depth: MAX_DEPTH,
    };
    let Value::Compound(tag) = nbtx::from_le_bytes_with::<Value>(rest, options).ok()? else {
        return None;
    };
    valid_compound(tag.iter().map(|(key, value)| (key.len(), value))).then_some(tag)
}

enum Node<'a> {
    Value(&'a Value),
    List(&'a ValueList),
    Compound(&'a Compound),
}

pub fn valid_compound<'a>(entries: impl ExactSizeIterator<Item = (usize, &'a Value)>) -> bool {
    let mut nodes = 1;
    let mut bytes = 1usize;
    let mut pending = Vec::new();
    if entries.len() >= MAX_NODES {
        return false;
    }
    for (key, value) in entries {
        bytes = bytes.saturating_add(key).saturating_add(3);
        pending.push((1, Node::Value(value)));
        nodes += 1;
    }
    while let Some((depth, node)) = pending.pop() {
        if bytes > MAX_BYTES || nodes > MAX_NODES {
            return false;
        }
        let list = match node {
            Node::Value(Value::Compound(map)) | Node::Compound(map) => {
                if depth >= MAX_DEPTH || map.len() > MAX_NODES - nodes {
                    return false;
                }
                nodes += map.len();
                bytes += 1;
                for (key, value) in map {
                    bytes = bytes.saturating_add(key.len()).saturating_add(3);
                    pending.push((depth + 1, Node::Value(value)));
                }
                continue;
            }
            Node::Value(Value::List(list)) | Node::List(list) => list,
            Node::Value(value) => {
                let (count, size) = match value {
                    Value::Byte(_) => (0, 1),
                    Value::Short(_) => (0, 2),
                    Value::Int(_) | Value::Float(_) => (0, 4),
                    Value::Long(_) | Value::Double(_) => (0, 8),
                    Value::String(s) => (0, 2 + s.len()),
                    Value::ByteArray(v) => (v.len(), 4 + v.len()),
                    Value::IntArray(v) => (v.len(), 4 + v.len() * 4),
                    Value::LongArray(v) => (v.len(), 4 + v.len() * 8),
                    Value::List(_) | Value::Compound(_) => unreachable!(),
                };
                nodes += count;
                bytes += size;
                continue;
            }
        };
        if depth >= MAX_DEPTH || list.len() > MAX_NODES - nodes {
            return false;
        }
        nodes += list.len();
        bytes += 5;
        match list {
            ValueList::End => {}
            ValueList::Byte(v) => bytes += v.len(),
            ValueList::Short(v) => bytes += v.len() * 2,
            ValueList::Int(v) => bytes += v.len() * 4,
            ValueList::Float(v) => bytes += v.len() * 4,
            ValueList::Long(v) => bytes += v.len() * 8,
            ValueList::Double(v) => bytes += v.len() * 8,
            ValueList::String(v) => bytes += v.iter().map(|s| 2 + s.len()).sum::<usize>(),
            ValueList::List(v) => pending.extend(v.iter().map(|child| (depth + 1, Node::List(child)))),
            ValueList::Compound(v) => pending.extend(v.iter().map(|child| (depth + 1, Node::Compound(child)))),
            ValueList::ByteArray(v) => count_arrays(v, &mut nodes, &mut bytes),
            ValueList::IntArray(v) => count_arrays(v, &mut nodes, &mut bytes),
            ValueList::LongArray(v) => count_arrays(v, &mut nodes, &mut bytes),
        }
    }
    bytes <= MAX_BYTES && nodes <= MAX_NODES
}

fn count_arrays<T>(arrays: &[Vec<T>], nodes: &mut usize, bytes: &mut usize) {
    for array in arrays {
        *nodes += array.len();
        *bytes += 4 + size_of_val(array.as_slice());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid(value: &Value) -> bool {
        valid_compound([(1, value)].into_iter())
    }

    #[test]
    fn compound_limits_include_the_root_and_all_children() {
        for count in [MAX_NODES - 1, MAX_NODES, MAX_NODES + 1] {
            assert_eq!(valid(&Value::List(ValueList::Byte(vec![0; count - 2]))), count <= MAX_NODES);
            assert_eq!(valid(&Value::List(ValueList::LongArray(vec![vec![0; count - 3]]))), count <= MAX_NODES);
        }
        for depth in [MAX_DEPTH - 1, MAX_DEPTH, MAX_DEPTH + 1] {
            let mut list = ValueList::End;
            for _ in 2..depth {
                list = ValueList::List(vec![list]);
            }
            assert_eq!(valid(&Value::List(list)), depth <= MAX_DEPTH);
        }
        for bytes in [MAX_BYTES - 1, MAX_BYTES, MAX_BYTES + 1] {
            let list = ValueList::String(vec!["a".repeat(32760).into(), "b".repeat(bytes - 32760 - 14).into()]);
            assert_eq!(valid(&Value::List(list)), bytes <= MAX_BYTES);
        }
    }
}
