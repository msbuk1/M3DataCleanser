export type SourceRef = {
  path: string;
  sha256: string;
  row_count: number | null;
  raw_row_count: number | null;
  column_count: number | null;
  size_bytes: number | null;
  modified_at: number | null;
  source_type: string | null;
  encoding: string | null;
  delimiter: string | null;
  sheet: string | null;
};

export type TenantBinding = { host: string; tenant: string; company: string };

export type TargetRun = {
  id: string;
  target_id: string;
  label: string;
  order: number;
  division: string | null;
  status: string;
  source: SourceRef | null;
  created_at: number;
  updated_at: number;
};

export type ProjectManifest = {
  schema_version: number;
  project_id: string;
  name: string;
  created_at: number;
  updated_at: number;
  tenant: TenantBinding | null;
  target_runs: TargetRun[];
};

export type ProjectSnapshot = {
  folder: string;
  manifest_path: string;
  evidence_dir: string;
  manifest: ProjectManifest;
};

export type TargetSummary = {
  id: string;
  label: string;
  order: number;
  entity: string;
  mi_program: string;
  transaction: string;
  field_count: number;
  required_count: number;
};

export type RecentProject = { folder: string; name: string; opened_at: number };

export type SourceStatus = {
  target_run_id: string;
  state: "ok" | "stale" | "missing" | "error";
  message: string;
  path: string;
  expected_sha256: string;
  actual_sha256: string | null;
  size_bytes: number | null;
  modified_at: number | null;
};

export type SourceStatusCheck = {
  project: ProjectSnapshot;
  statuses: SourceStatus[];
};

export type PatternSummary = { pattern: string; count: number };

export type ColumnProfile = {
  name: string;
  dtype: string;
  missing: number;
  missing_pct: number;
  distinct: number;
  duplicate_rows: number;
  repeated_values: number;
  whitespace: number;
  case_collisions: number;
  min_length: number;
  max_length: number;
  patterns: PatternSummary[];
  samples: string[];
};

export type SourceFinding = {
  kind: string;
  severity: "error" | "warn" | "note" | string;
  column: string | null;
  count: number;
  message: string;
};

export type TableProfile = {
  profile_version: number;
  rows: number;
  raw_rows: number;
  empty_rows: number;
  column_count: number;
  empty_columns: number;
  total_missing: number;
  columns_with_whitespace: number;
  columns_with_case_collisions: number;
  columns_with_duplicates: number;
  max_length: number;
  findings: SourceFinding[];
  columns: ColumnProfile[];
};

export type SourceProfile = {
  target_run_id: string;
  target_id: string;
  label: string;
  status: string;
  source: SourceRef;
  table: TableProfile;
};

export type SourceLinkResult = { project: ProjectSnapshot; profile: SourceProfile };

export type ColumnInfo = { name: string; dtype: string };

export type SourcePage = {
  target_run_id: string;
  offset: number;
  limit: number;
  total_rows: number;
  columns: ColumnInfo[];
  rows: (string | number | boolean | null)[][];
};
