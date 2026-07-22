use std::collections::BTreeMap;

pub fn parse_json<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    serde_json::from_slice(bytes).map_err(|err| format!("failed to parse persisted JSON: {err}"))
}

pub fn serialize_json<T: serde::Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(value)
        .map_err(|err| format!("failed to serialize persisted JSON: {err}"))
}

pub fn parse_string_map(bytes: &[u8]) -> Result<BTreeMap<String, String>, String> {
    parse_json(bytes)
}

pub fn serialize_string_map(value: &BTreeMap<String, String>) -> Result<Vec<u8>, String> {
    serialize_json(value)
}
