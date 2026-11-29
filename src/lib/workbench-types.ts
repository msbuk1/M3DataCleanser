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

export type PlanParams = {
  mode?: "both" | "leading" | "trailing";
  collapse_inner?: boolean;
  case?: "upper" | "lower" | "title";
  find?: string;
  replace?: string;
  regex?: boolean;
  whole_cell?: boolean;
  case_sensitive?: boolean;
  output_type?: "decimal" | "int";
  dayfirst?: boolean;
  table_id?: string;
  domain?: string;
  unmapped?: "keep" | "blank";
  fill_value?: string;
  value?: string;
  length?: number;
  format?: "digits" | "e164";
  subset?: string[];
  keep?: "first" | "last";
};

export type PlanStep = {
  id: string;
  op: string;
  label: string;
  column: string | null;
  params: PlanParams;
  enabled: boolean;
  note: string;
};

export type CleansingPlan = {
  schema_version: number;
  version: number;
  updated_at: number;
  notes: string;
  steps: PlanStep[];
};

export type PlanSaveResult = { project: ProjectSnapshot; plan: CleansingPlan };

export type StepRunSummary = {
  step_id: string;
  op: string;
  column: string | null;
  status: "applied" | "disabled" | "skipped" | string;
  rows_before: number;
  rows_after: number;
  changed: number;
  removed: number;
  skipped: number;
  unmapped_count: number;
  unmapped_values: string[];
  over_length_values: string[];
  message: string;
};

export type TraceStageMeta = {
  index: number;
  label: string;
  step_id: string | null;
  op: string;
  column: string;
  changed: number;
  removed: number;
  rows: number;
};

export type PlanApplyResult = {
  table_path: string;
  trace_path: string | null;
  rows_before: number;
  rows_after: number;
  changed: number;
  removed: number;
  skipped: number;
  unmapped: number;
  blocking: boolean;
  steps: StepRunSummary[];
  trace_stages: TraceStageMeta[];
};

export type PlanPage = {
  target_run_id: string;
  offset: number;
  limit: number;
  total_rows: number;
  columns: ColumnInfo[];
  rows: (string | number | boolean | null)[][];
};

export type PlanTracePage = PlanPage & {
  column: string;
  stages: TraceStageMeta[];
};

export type ConversionMapping = { from: string; to: string; note: string };

export type ConversionTable = {
  id: string;
  name: string;
  domain: string | null;
  scope: "shared" | "project" | string;
  source_kind: string;
  source_label: string;
  target_length: number | null;
  note: string;
  mappings: ConversionMapping[];
};

export type ConversionCoverage = {
  table_id: string;
  table_name: string;
  column: string;
  total_distinct: number;
  mapped: number;
  unmapped: number;
  mapped_pct: number;
  target_length: number | null;
  unmapped_values: string[];
  over_length_values: string[];
};
