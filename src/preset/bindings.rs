//! Pre-PEQ presets store six extra CC slots and nine expression ranges.
//! Keep their exact wire shape when the five new slots are unused.
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const ADDED: usize = super::MAX_PARAMS - 9;

pub(super) fn serialize<S: Serializer, T: Serialize, const N: usize>(
    slots: &[Option<T>; N],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let old = N - ADDED;
    let len = if slots[old..].iter().all(Option::is_none) {
        old
    } else {
        N
    };
    slots[..len].serialize(serializer)
}

pub(super) fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>, const N: usize>(
    deserializer: D,
) -> Result<[Option<T>; N], D::Error> {
    let mut slots = Vec::<Option<T>>::deserialize(deserializer)?;
    if slots.len() == N - ADDED {
        slots.resize_with(N, || None);
    }
    slots
        .try_into()
        .map_err(|_| serde::de::Error::custom("Invalid MIDI binding count"))
}
