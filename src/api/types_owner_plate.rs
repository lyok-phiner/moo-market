use super::types::Security;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OwnerPlateType {
    Industry,
    Region,
    Concept,
    Other,
    Unknown(i32),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OwnerPlateEntry {
    pub security: Security,
    pub stock_name: String,
    pub plate_code: String,
    pub plate_name: String,
    pub plate_type: OwnerPlateType,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GetOwnerPlateResult {
    pub entries: Vec<OwnerPlateEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PlateRefView {
    pub plate_code: String,
    pub plate_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndustryPlateView {
    pub security: Security,
    pub primary_plate_code: Option<String>,
    pub primary_plate_name: Option<String>,
    pub all_industry_plates: Vec<PlateRefView>,
}
