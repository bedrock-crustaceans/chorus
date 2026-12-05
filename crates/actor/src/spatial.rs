use bevy_ecs::prelude::Entity;
use chorus_level::DimensionId;
use glam::{IVec3, Vec3};
use rustc_hash::FxHashMap;

const BUCKET_SIZE: f32 = 2.0;

pub type Bucket = (DimensionId, IVec3);

pub fn bucket(dimension: DimensionId, position: Vec3) -> Bucket {
    (dimension, (position / BUCKET_SIZE).floor().as_ivec3())
}

pub fn around(bucket: Bucket) -> impl Iterator<Item = Bucket> {
    (-1..=1).flat_map(move |x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| (bucket.0, bucket.1 + IVec3::new(x, y, z)))))
}

pub fn buckets<T>(entries: impl Iterator<Item = (T, Bucket)>) -> FxHashMap<Bucket, Vec<T>> {
    let mut buckets: FxHashMap<Bucket, Vec<T>> = FxHashMap::default();
    for (entry, bucket) in entries {
        buckets.entry(bucket).or_default().push(entry);
    }
    buckets
}

pub fn for_each_nearby_pair(located: &[(Entity, Bucket)], mut visit: impl FnMut(Entity, Entity)) {
    let indexed = buckets(located.iter().enumerate().map(|(index, &(_, bucket))| (index, bucket)));
    for (index, &(first, home)) in located.iter().enumerate() {
        for nearby in around(home) {
            for &other in indexed.get(&nearby).into_iter().flatten().filter(|&&other| other > index) {
                visit(first, located[other].0);
            }
        }
    }
}
