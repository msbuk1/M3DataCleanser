use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
pub struct AdapterRequest {
    pub id: String,
    pub op: String,
    pub path: String,
    pub output_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadTableResult {
    pub table_path: String,
    pub row_count: u64,
    pub raw_row_count: u64,
    pub column_count: u64,
    #[serde(default)]
    pub source_type: Option<String>,
    #[serde(default)]
    pub encoding: Option<String>,
    #[serde(default)]
    pub delimiter: Option<String>,
    #[serde(default)]
    pub sheet: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AdapterResponse {
    pub id: String,
    pub ok: bool,
    #[serde(default)]
    pub result: Option<ReadTableResult>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ColumnInfo {
    pub name: String,
    pub dtype: String,
}

#[derive(Debug, Serialize)]
pub struct Issue {
    pub severity: String,
    pub kind: String,
    pub row: Option<i64>,
    pub field: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct Inspection {
    pub source_path: String,
    pub table_path: String,
    pub row_count: usize,
    pub columns: Vec<ColumnInfo>,
    pub issues: Vec<Issue>,
    pub preview: Vec<serde_json::Value>,
    pub elapsed_ms: u128,
}
