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

export type TenantBinding = {
  host: string;
  tenant: string;
  company: string;
  language: string | null;
};

export type BindingEvent = {
  at: number;
  action: string;
  previous: TenantBinding | null;
  next: TenantBinding;
  note: string;
};

export type CustomerIdentityPolicy = {
  mode: "explicit" | "direct" | "sequence" | string;
  legacy_column: string | null;
  sequence_start: number | null;
  sequence_prefix: string | null;
};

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
  company: string | null;
  customer_identity: CustomerIdentityPolicy | null;
  binding_history: BindingEvent[];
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
  mode?: "both" | "leading" | "trailing" | "none";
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
  stco?: string | null;
  synced_at?: number | null;
  mappings: ConversionMapping[];
};

export type ConversionRebuildSummary = {
  rebuilt: number;
  skipped: number;
  errors: string[];
};

export type M3CodeValue = { key: string; name: string };

export type M3CodePage = {
  code_type: string;
  values: M3CodeValue[];
  fields: string[];
  has_more: boolean;
  next_start: string | null;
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

export type TargetField = {
  name: string;
  desc: string;
  len: number | null;
  type: string;
  required: boolean;
  rule: string | null;
  decimals?: number | null;
  table?: string | null;
  length_in_table?: number | null;
};

export type MetadataDrift = {
  field: string;
  kind: string;
  template_value: string | null;
  live_value: string | null;
  severity: string;
};

export type MetadataSnapshotRef = {
  id: string;
  content_hash: string;
  fetched_at: number;
  field_count: number;
  source_version: string | null;
  quality: string;
  age_seconds: number;
};

export type TargetCodeColumn = { field: string; allowed: string[] };

export type TargetContract = {
  id: string;
  label: string;
  entity: string;
  mi_program: string;
  transaction: string;
  order: number;
  keys: string[];
  fields: TargetField[];
  defaults: Record<string, string>;
  code_columns: TargetCodeColumn[];
  autonumber: boolean;
  legacy_map: Record<string, string>;
  source_doc: string;
  metadata_source: string;
  metadata_snapshot_id?: string | null;
  metadata_fetched_at?: number | null;
  metadata_host?: string | null;
  metadata_tenant?: string | null;
  metadata_language?: string | null;
  metadata_error?: string | null;
  metadata_drift: MetadataDrift[];
};

export type TargetContractView = {
  contract: TargetContract;
  snapshot: MetadataSnapshotRef | null;
  drift: MetadataDrift[];
  metadata_error: string | null;
};

export type ReadFieldView = {
  name: string;
  label: string;
  length: number | null;
  required: boolean;
};

export type ReadDeclarationView = {
  id: string;
  label: string;
  kind: "Get" | "Lst" | string;
  program: string;
  transaction: string;
  keys: ReadFieldView[];
  filters: ReadFieldView[];
  paging: string[];
  outputs: ReadFieldView[];
  page_size: number;
  status: "standard" | "provisional" | string;
  note: string;
};

export type ReadContractSet = {
  target_id: string;
  target_label: string;
  entity: string;
  mi_program: string;
  note: string;
  reads: ReadDeclarationView[];
};

export type ReadPage = {
  target_id: string;
  target_label: string;
  read_id: string;
  label: string;
  kind: string;
  program: string;
  transaction: string;
  host: string;
  tenant: string;
  company: string;
  division: string | null;
  language: string | null;
  scope: string;
  authenticated_as: string | null;
  criteria: Record<string, string>;
  queried_at: number;
  page: number;
  page_size: number;
  columns: ReadFieldView[];
  rows: Record<string, string>[];
  row_count: number;
  has_more: boolean;
  next_start: Record<string, string> | null;
  status: string;
  note: string;
};

export type Mapping = {
  schema_version: number;
  version: number;
  updated_at: number;
  notes: string;
  mappings: Record<string, string>;
  static_values: Record<string, string>;
};

export type MappingSaveResult = { project: ProjectSnapshot; mapping: Mapping };

export type ValidationIssue = {
  kind: string;
  severity: "error" | "warn" | "note" | string;
  stage: string;
  row: number | null;
  field: string;
  before: string | null;
  after: string | null;
  message: string;
  target: string;
};

export type ValidationSummary = {
  target_id: string;
  target_label: string;
  entity: string;
  metadata_source: string;
  metadata_snapshot_id: string | null;
  metadata_fetched_at: number | null;
  metadata_scope: string | null;
  metadata_error: string | null;
  rows: number;
  mapped_fields: number;
  required_fields: number;
  required_mapped: number;
  errors: number;
  warnings: number;
  notes: number;
  total_issues: number;
  blocking: boolean;
  recipe_changes: number;
  recipe_removed: number;
  recipe_skipped: number;
  source_sha256: string;
  plan_version: number;
  mapping_version: number;
  contract_hash: string;
  company: string | null;
  division: string | null;
  customer_policy: string | null;
  validated_at: number;
};

export type ValidationSnapshot = {
  summary: ValidationSummary | null;
  stale: boolean;
};

export type ValidationResult = {
  project: ProjectSnapshot;
  summary: ValidationSummary;
  issues: ValidationIssue[];
};

export type ValidationPage = {
  total_rows: number;
  offset: number;
  limit: number;
  issues: ValidationIssue[];
};

export type ValidationExportResult = {
  files: string[];
  blocking: boolean;
};

export type MigrationMember = {
  target_run_id: string;
  target_id: string;
  label: string;
  order: number;
  entity: string;
  mi_program: string;
  transaction: string;
  metadata_source: string;
  metadata_snapshot_id: string | null;
  division: string | null;
  source_linked: boolean;
  source_state: "none" | "ok" | "stale" | "missing" | "error" | string;
  status: "empty" | "unvalidated" | "stale" | "blocked" | "ready" | string;
  rows: number;
  errors: number;
  warnings: number;
  blocking: boolean;
  validated_at: number | null;
  validation_stale: boolean;
  dependencies: string[];
};

export type CrossCheckReport = {
  child_run_id: string;
  child_target_id: string;
  child_label: string;
  parent_run_id: string | null;
  parent_target_id: string;
  parent_label: string;
  parent_keys: string[];
  child_keys: string[];
  status: "passed" | "warned" | "failed" | "pending" | "missing-parent" | string;
  checked_rows: number;
  matched_rows: number;
  orphan_rows: number;
  missing_key_rows: number;
  message: string;
  issues_truncated: boolean;
  issues: ValidationIssue[];
};

export type MigrationSetSnapshot = {
  members: MigrationMember[];
  reports: CrossCheckReport[];
  checks_stale: boolean;
  checked_at: number | null;
  errors: number;
  warnings: number;
  declarations: number;
  ready_targets: number;
};

export type IonConnectionSummary = {
  source_file: string;
  source_path: string;
  app_name: string;
  host: string;
  tenant: string;
  grant_type: string;
  auth_mode: "client_credentials" | "service_account" | "interactive_sso" | string;
  service_account: boolean;
  remembered: boolean;
  client_id_hint: string;
  redirect_uri: string | null;
};

export type IonConnectionStatus = {
  loaded: boolean;
  connected: boolean;
  summary: IonConnectionSummary | null;
  user_id: string | null;
  company: string | null;
  division: string | null;
  language: string | null;
  date_format: string | null;
  expires_in: number | null;
  message: string;
};

export type MetadataTargetStatus = {
  target_run_id: string | null;
  target_id: string;
  label: string;
  program: string;
  transaction: string;
  division: string | null;
  language: string;
  source: "mi" | "template" | "unavailable" | string;
  snapshot: MetadataSnapshotRef | null;
  error: string | null;
  template_field_count: number;
};

export type MetadataStatus = {
  binding: TenantBinding | null;
  connection_host: string | null;
  connection_tenant: string | null;
  scope_matches: boolean;
  targets: MetadataTargetStatus[];
  message: string;
};

export type MetadataRefreshTargetResult = {
  target_run_id: string;
  target_id: string;
  label: string;
  division: string | null;
  status: "refreshed" | "unchanged" | "error" | string;
  snapshot: MetadataSnapshotRef | null;
  message: string;
};

export type MetadataRefreshResult = {
  refreshed_at: number;
  results: MetadataRefreshTargetResult[];
  refreshed: number;
  unchanged: number;
  errors: number;
};

export type MetadataClearResult = { removed: boolean; removed_files: number };

export type GenerationRecord = {
  schema_version: number;
  target_run_id: string;
  target_id: string;
  label: string;
  file_name: string;
  sha256: string;
  size_bytes: number;
  rows: number;
  columns: string[];
  generated_at: number;
  source_sha256: string;
  plan_version: number;
  mapping_version: number;
  contract_hash: string;
  metadata_source: string;
  metadata_snapshot_id: string | null;
  metadata_fetched_at: number | null;
  company: string | null;
  division: string | null;
  validation_report_sha256: string;
  approval_eligible: boolean;
  blockers: string[];
};

export type ApprovalRecord = {
  schema_version: number;
  target_run_id: string;
  target_id: string;
  label: string;
  approver: string;
  authenticated_as: string | null;
  approved_at: number;
  note: string;
  host: string;
  tenant: string;
  company: string;
  division: string | null;
  source_sha256: string;
  plan_version: number;
  mapping_version: number;
  contract_hash: string;
  metadata_source: string;
  metadata_snapshot_id: string;
  metadata_fetched_at: number | null;
  validation_report_sha256: string;
  validation_validated_at: number;
  validation_errors: number;
  validation_warnings: number;
  file_name: string;
  file_sha256: string;
  file_size_bytes: number;
  file_rows: number;
  execution_identity: string | null;
  trigger_mode: string;
};

export type ApprovalStatus = {
  target_run_id: string;
  target_id: string;
  label: string;
  status: string;
  can_generate: boolean;
  can_approve: boolean;
  generation_blockers: string[];
  approval_blockers: string[];
  authenticated_as: string | null;
  validation: ValidationSummary | null;
  generation: GenerationRecord | null;
  approval: ApprovalRecord | null;
  evidence_dir: string;
  file_path: string | null;
};

export type ApprovalResult = {
  project: ProjectSnapshot;
  status: ApprovalStatus;
};

export type EvidenceExportResult = {
  files: string[];
};

export type RemoteFile = {
  filename: string;
  lastModified: number;
  length: number;
};

export type UploadReceipt = {
  schema_version: number;
  action: "upload" | "replace" | string;
  target_run_id: string;
  target_id: string;
  label: string;
  host: string;
  tenant: string;
  company: string;
  division: string | null;
  local_file_name: string;
  remote_file_name: string;
  sha256: string;
  size_bytes: number;
  rows: number;
  approved_by: string;
  approved_at: number;
  operator: string;
  authenticated_as: string;
  execution_identity: string;
  trigger_mode: string;
  requested_at: number;
  completed_at: number;
  http_status: number | null;
  list_metadata: RemoteFile | null;
  outcome: "verified" | "conflict" | "uploaded-unverified" | "failed" | string;
  error: string | null;
};

export type CleanupReceipt = {
  schema_version: number;
  action: "cleanup" | string;
  target_run_id: string;
  target_id: string;
  label: string;
  host: string;
  tenant: string;
  company: string;
  division: string | null;
  remote_file_name: string;
  file_sha256: string;
  size_bytes: number;
  rows: number;
  approved_by: string | null;
  approved_at: number | null;
  operator: string;
  authenticated_as: string;
  execution_identity: string;
  trigger_mode: string;
  requested_at: number;
  completed_at: number;
  http_status: number | null;
  list_metadata: RemoteFile | null;
  still_listed: boolean;
  outcome: "deleted" | "already-absent" | "unverified" | "failed" | string;
  error: string | null;
};

export type UploadStatus = {
  target_run_id: string;
  target_id: string;
  label: string;
  approval_status: string;
  approved: boolean;
  can_upload: boolean;
  can_replace: boolean;
  can_cleanup: boolean;
  blockers: string[];
  remote_state: string;
  remote_file_name: string | null;
  cleanup_file_name: string | null;
  local_file_name: string | null;
  local_file_path: string | null;
  sha256: string | null;
  size_bytes: number | null;
  rows: number | null;
  host: string | null;
  tenant: string | null;
  company: string | null;
  division: string | null;
  approved_by: string | null;
  approved_at: number | null;
  authenticated_as: string | null;
  execution_identity: string | null;
  trigger_mode: string;
  upload: UploadReceipt | null;
  cleanup: CleanupReceipt | null;
};

export type UploadResult = {
  project: ProjectSnapshot;
  approval: ApprovalStatus;
  upload: UploadStatus;
  receipt: UploadReceipt;
};

export type CleanupResult = {
  project: ProjectSnapshot;
  approval: ApprovalStatus;
  upload: UploadStatus;
  receipt: CleanupReceipt;
};

export type RemoteCheckResult = {
  target_run_id: string;
  remote_file_name: string;
  checked_at: number;
  exists: boolean;
  file: RemoteFile | null;
  list_count: number;
  http_status: number | null;
  error: string | null;
};
