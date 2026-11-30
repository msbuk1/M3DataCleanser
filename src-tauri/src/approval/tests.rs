use super::*;

use std::collections::BTreeMap;

use crate::contract::TargetField;
use crate::project::SourceRef;

fn field(name: &str, type_name: &str) -> TargetField {
    TargetField {
        name: name.into(),
        desc: String::new(),
        len: Some(20),
        type_name: type_name.into(),
        required: false,
        rule: None,
        decimals: None,
        table: None,
        length_in_table: None,
    }
}

fn contract(live: bool) -> TargetContract {
    TargetContract {
        id: "MMS200_Basic".into(),
        label: "MMS200 · Item Basic".into(),
        entity: "ItemBasic".into(),
        mi_program: "MMS200MI".into(),
        transaction: "AddItmBasic".into(),
        order: 1,
        keys: vec!["CONO".into(), "ITNO".into()],
        fields: vec![field("ITNO", "string"), field("CONO", "number")],
        defaults: BTreeMap::new(),
        code_columns: Vec::new(),
        cross_checks: Vec::new(),
        autonumber: false,
        legacy_map: BTreeMap::new(),
        source_doc: String::new(),
        metadata_source: if live { "mi".into() } else { "template".into() },
        metadata_snapshot_id: if live { Some("snap".into()) } else { None },
        metadata_fetched_at: if live { Some(1) } else { None },
        metadata_host: Some("https://ion.example".into()),
        metadata_tenant: Some("TENANT".into()),
        metadata_language: Some("GB".into()),
        metadata_error: None,
        metadata_drift: Vec::new(),
    }
}

fn run() -> TargetRun {
    TargetRun {
        id: "run-1".into(),
        target_id: "MMS200_Basic".into(),
        label: "MMS200 · Item Basic".into(),
        order: 1,
        division: Some("AAA".into()),
        status: "validated".into(),
        source: Some(SourceRef {
            path: "C:\\data.csv".into(),
            sha256: "source-hash".into(),
            row_count: Some(1),
            raw_row_count: Some(1),
            column_count: Some(2),
            size_bytes: Some(10),
            modified_at: Some(1),
            source_type: Some("csv".into()),
            encoding: Some("utf-8".into()),
            delimiter: Some(",".into()),
            sheet: None,
        }),
        created_at: 0,
        updated_at: 0,
    }
}

fn summary(contract: &TargetContract, errors: u64, division: Option<String>) -> ValidationSummary {
    ValidationSummary {
        target_id: contract.id.clone(),
        target_label: contract.label.clone(),
        entity: contract.entity.clone(),
        metadata_source: contract.metadata_source.clone(),
        metadata_snapshot_id: contract.metadata_snapshot_id.clone(),
        metadata_fetched_at: contract.metadata_fetched_at,
        metadata_scope: None,
        metadata_error: None,
        rows: 1,
        mapped_fields: 2,
        required_fields: 1,
        required_mapped: 1,
        errors,
        warnings: 0,
        notes: 0,
        total_issues: errors,
        blocking: errors > 0,
        recipe_changes: 0,
        recipe_removed: 0,
        recipe_skipped: 0,
        source_sha256: "source-hash".into(),
        plan_version: 0,
        mapping_version: 0,
        contract_hash: contract::contract_hash(contract),
        company: Some("750".into()),
        division,
        customer_policy: None,
        validated_at: 100,
    }
}

fn gate_input(live: bool, errors: u64, stale: bool) -> GateInput {
    let contract = contract(live);
    let summary = summary(&contract, errors, Some("AAA".into()));
    GateInput {
        run: run(),
        contract,
        plan: CleansingPlan::default(),
        mapping: Mapping::default(),
        summary: Some(summary),
        validation_stale: stale,
        validation_report_sha256: Some("report-hash".into()),
        source_state: Some("ok".into()),
        generation: None,
        approval: None,
        company: Some("750".into()),
        binding: Some(TenantBinding {
            host: "https://ion.example".into(),
            tenant: "TENANT".into(),
            company: "750".into(),
            language: Some("GB".into()),
        }),
        file_sha256: None,
        file_size: None,
    }
}

fn generation(input: &GateInput) -> GenerationRecord {
    let summary = input.summary.as_ref().expect("summary");
    GenerationRecord {
        schema_version: SCHEMA_VERSION,
        target_run_id: input.run.id.clone(),
        target_id: input.contract.id.clone(),
        label: input.run.label.clone(),
        file_name: "M3MW-MMS200-Basic-MMS200MI.AddItmBasic.csv".into(),
        sha256: "file-hash".into(),
        size_bytes: 10,
        rows: 1,
        columns: vec!["ITNO".into(), "CONO".into()],
        generated_at: 1,
        source_sha256: summary.source_sha256.clone(),
        plan_version: input.plan.version,
        mapping_version: input.mapping.version,
        contract_hash: contract::contract_hash(&input.contract),
        metadata_source: summary.metadata_source.clone(),
        metadata_snapshot_id: summary.metadata_snapshot_id.clone(),
        metadata_fetched_at: summary.metadata_fetched_at,
        company: input.company.clone(),
        division: input.run.division.clone(),
        validation_report_sha256: input
            .validation_report_sha256
            .clone()
            .expect("report"),
        approval_eligible: true,
        blockers: Vec::new(),
    }
}

fn approval(input: &GateInput, generation: &GenerationRecord) -> ApprovalRecord {
    let summary = input.summary.as_ref().expect("summary");
    ApprovalRecord {
        schema_version: SCHEMA_VERSION,
        target_run_id: input.run.id.clone(),
        target_id: input.contract.id.clone(),
        label: input.run.label.clone(),
        approver: "approver".into(),
        authenticated_as: Some("MATBRO25".into()),
        approved_at: 2,
        note: String::new(),
        host: "https://ion.example".into(),
        tenant: "TENANT".into(),
        company: "750".into(),
        division: input.run.division.clone(),
        source_sha256: summary.source_sha256.clone(),
        plan_version: input.plan.version,
        mapping_version: input.mapping.version,
        contract_hash: contract::contract_hash(&input.contract),
        metadata_source: summary.metadata_source.clone(),
        metadata_snapshot_id: summary.metadata_snapshot_id.clone().expect("snapshot"),
        metadata_fetched_at: summary.metadata_fetched_at,
        validation_report_sha256: input
            .validation_report_sha256
            .clone()
            .expect("report"),
        validation_validated_at: summary.validated_at,
        validation_errors: summary.errors,
        validation_warnings: summary.warnings,
        file_name: generation.file_name.clone(),
        file_sha256: generation.sha256.clone(),
        file_size_bytes: generation.size_bytes,
        file_rows: generation.rows,
        execution_identity: Some("MATBRO25".into()),
        trigger_mode: "manual-evs100".into(),
    }
}

#[test]
fn generated_name_uses_the_evs100_pattern_and_stays_short() {
    let name = generated_file_name(&contract(true)).expect("name");
    assert_eq!(name, "M3MW-MMS200-Basic-MMS200MI.AddItmBasic.csv");
    assert!(name.len() <= MAX_FILE_NAME_CHARS);
}

#[test]
fn evidence_file_names_must_be_single_components() {
    assert!(is_safe_file_name("M3MW-MMS200-Basic-MMS200MI.AddItmBasic.csv"));
    assert!(!is_safe_file_name(""));
    assert!(!is_safe_file_name("..\\secret.csv"));
    assert!(!is_safe_file_name("folder/file.csv"));
}

#[test]
fn csv_field_quotes_commas_quotes_and_newlines() {
    assert_eq!(csv_field("plain"), "plain");
    assert_eq!(csv_field("a,b"), "\"a,b\"");
    assert_eq!(csv_field("a\"b"), "\"a\"\"b\"");
    assert_eq!(csv_field("a\nb"), "\"a\nb\"");
}

#[test]
fn build_csv_drops_src_row_and_escapes_values() {
    let folder = std::env::temp_dir().join(format!("m3-approval-{}", Uuid::new_v4()));
    fs::create_dir_all(&folder).expect("temp folder");
    let path = folder.join("clean.parquet");
    let mut frame = DataFrame::new(
        2,
        vec![
            Series::new("src_row".into(), vec![0i64, 1]).into(),
            Series::new("ITNO".into(), vec!["A,1", "B\"2"]).into(),
            Series::new("CONO".into(), vec!["750", "750"]).into(),
        ],
    )
    .expect("frame");
    ParquetWriter::new(File::create(&path).expect("file"))
        .finish(&mut frame)
        .expect("parquet");
    let csv = build_csv(&path, &contract(true)).expect("csv");
    let text = String::from_utf8(csv.bytes).expect("utf8");
    assert_eq!(csv.rows, 2);
    assert_eq!(csv.columns, vec!["ITNO", "CONO"]);
    assert_eq!(text.lines().next(), Some("ITNO,CONO"));
    assert!(text.contains("\"A,1\",750"));
    assert!(text.contains("\"B\"\"2\",750"));
    assert!(!text.contains("src_row"));
    fs::remove_dir_all(folder).expect("clean temp");
}

#[test]
fn evidence_bundle_copies_the_approved_file_and_validation_report() {
    let folder = std::env::temp_dir().join(format!("m3-evidence-{}", Uuid::new_v4()));
    let source_dir = folder.join("source");
    let validation_dir = folder.join("validation");
    fs::create_dir_all(&source_dir).expect("source folder");
    fs::create_dir_all(&validation_dir).expect("validation folder");
    let source_csv = source_dir.join("M3MW-MMS200-Basic-MMS200MI.AddItmBasic.csv");
    let bytes = b"CONO,ITNO\n750,A001\n";
    fs::write(&source_csv, bytes).expect("csv");
    fs::write(validation_dir.join("summary.json"), b"{\"ok\":true}").expect("summary");
    fs::write(validation_dir.join("issues.parquet"), b"stub").expect("issues");
    let upload_receipt = serde_json::json!({"outcome": "verified", "remote_file_name": "M3MW-test.csv"});
    let cleanup_receipt = serde_json::json!({"outcome": "deleted"});
    fs::write(
        source_dir.join("upload.json"),
        serde_json::to_vec(&upload_receipt).expect("upload JSON"),
    )
    .expect("upload receipt");
    fs::write(
        source_dir.join("cleanup.json"),
        serde_json::to_vec(&cleanup_receipt).expect("cleanup JSON"),
    )
    .expect("cleanup receipt");

    let input = gate_input(true, 0, false);
    let mut generation = generation(&input);
    generation.sha256 = sha256_hex(bytes);
    generation.size_bytes = bytes.len() as u64;
    let approval = approval(&input, &generation);
    let summary = input.summary.as_ref().expect("summary");
    let output = folder.join("out");
    let files = write_evidence_bundle(EvidenceBundle {
        output: &output,
        project_name: "Project",
        project_folder: &folder,
        binding: input.binding.as_ref(),
        run: &input.run,
        contract: &input.contract,
        plan: &input.plan,
        mapping: &input.mapping,
        summary,
        generation: &generation,
        approval: &approval,
        evidence_dir: &source_dir,
        upload: Some(&upload_receipt),
        cleanup: Some(&cleanup_receipt),
        source_csv: &source_csv,
        validation_dir: Some(&validation_dir),
    })
    .expect("evidence bundle");

    assert_eq!(files.len(), 6);
    assert_eq!(
        fs::read(output.join(&generation.file_name)).expect("copied csv"),
        bytes
    );
    let evidence = fs::read_to_string(output.join("evidence.json")).expect("evidence json");
    assert!(evidence.contains("\"generation\""));
    assert!(evidence.contains("\"approval\""));
    assert!(evidence.contains("\"upload\""));
    assert!(evidence.contains("\"cleanup\""));
    assert!(output.join("summary.json").is_file());
    assert!(output.join("issues.parquet").is_file());
    assert!(output.join("upload.json").is_file());
    assert!(output.join("cleanup.json").is_file());
    fs::remove_dir_all(folder).expect("clean temp");
}

#[test]
fn gate_is_ready_to_generate_with_live_metadata() {
    let gate = evaluate_gate(&gate_input(true, 0, false));
    assert!(gate.can_generate);
    assert!(!gate.can_approve);
    assert_eq!(gate.status, "ready");
    assert!(gate.base_approval_blockers.is_empty());
}

#[test]
fn gate_refuses_approval_without_live_metadata() {
    let gate = evaluate_gate(&gate_input(false, 0, false));
    assert!(gate.can_generate);
    assert!(!gate.can_approve);
    assert!(gate
        .approval_blockers
        .iter()
        .any(|blocker| blocker.contains("Live MI metadata")));
}

#[test]
fn gate_blocks_errors_and_stale_validation() {
    let errors = evaluate_gate(&gate_input(true, 1, false));
    assert!(!errors.can_generate);
    assert_eq!(errors.status, "blocked");

    let stale = evaluate_gate(&gate_input(true, 0, true));
    assert!(!stale.can_generate);
    assert_eq!(stale.status, "stale");
}

#[test]
fn gate_requires_a_current_generation_and_approval() {
    let mut input = gate_input(true, 0, false);
    input.generation = Some(generation(&input));
    input.file_sha256 = Some("file-hash".into());
    input.file_size = Some(10);
    let gate = evaluate_gate(&input);
    assert!(gate.can_approve);
    assert_eq!(gate.status, "generated");

    let record = input.generation.clone().expect("generation");
    input.approval = Some(approval(&input, &record));
    let gate = evaluate_gate(&input);
    assert!(gate.approval_current);
    assert_eq!(gate.status, "approved");

    input.plan.version = 1;
    let gate = evaluate_gate(&input);
    assert!(!gate.can_approve);
    assert!(!gate.approval_current);
    assert_eq!(gate.status, "stale");
}
