use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Serialize)]
pub struct AdapterRequest {
    pub id: String,
    pub op: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<Value>,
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
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepRunSummary {
    pub step_id: String,
    pub op: String,
    pub column: Option<String>,
    pub status: String,
    pub rows_before: u64,
    pub rows_after: u64,
    pub changed: u64,
    pub removed: u64,
    pub skipped: u64,
    pub unmapped_count: u64,
    #[serde(default)]
    pub unmapped_values: Vec<String>,
    #[serde(default)]
    pub over_length_values: Vec<String>,
    #[serde(default)]
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceStageMeta {
    pub index: u64,
    pub label: String,
    pub step_id: Option<String>,
    pub op: String,
    pub column: String,
    pub changed: u64,
    #[serde(default)]
    pub removed: u64,
    pub rows: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationExportFiles {
    pub ready_path: String,
    pub errors_path: String,
    pub ready_rows: u64,
    pub error_rows: u64,
    pub audit_rows: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanApplyResult {
    pub table_path: String,
    #[serde(default)]
    pub recipe_version: Option<String>,
    #[serde(default)]
    pub trace_path: Option<String>,
    pub rows_before: u64,
    pub rows_after: u64,
    pub changed: u64,
    pub removed: u64,
    pub skipped: u64,
    pub unmapped: u64,
    #[serde(default)]
    pub blocking: bool,
    pub steps: Vec<StepRunSummary>,
    #[serde(default)]
    pub trace_stages: Vec<TraceStageMeta>,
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
