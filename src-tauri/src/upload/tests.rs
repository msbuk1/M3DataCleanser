use super::*;

fn generation(sha: &str, size: u64, rows: u64, columns: &[&str]) -> GenerationRecord {
    GenerationRecord {
        schema_version: 1,
        target_run_id: "9844345d-d171-4a73-8688-f47bec5f1308".into(),
        target_id: "MMS200_Basic".into(),
        label: "MMS200 · Item Basic".into(),
        file_name: "M3MW-MMS200-Basic-MMS200MI.AddItmBasic.csv".into(),
        sha256: sha.into(),
        size_bytes: size,
        rows,
        columns: columns.iter().map(|column| (*column).into()).collect(),
        generated_at: 1,
        source_sha256: "source".into(),
        plan_version: 0,
        mapping_version: 1,
        contract_hash: "contract".into(),
        metadata_source: "mi".into(),
        metadata_snapshot_id: Some("snapshot".into()),
        metadata_fetched_at: Some(1),
        company: Some("750".into()),
        division: Some("AAA".into()),
        validation_report_sha256: "report".into(),
        approval_eligible: true,
        blockers: Vec::new(),
    }
}

fn upload(
    outcome: UploadOutcome,
    completed_at: u64,
    sha: &str,
    http: Option<u16>,
) -> UploadReceipt {
    UploadReceipt {
        schema_version: SCHEMA_VERSION,
        action: "upload".into(),
        target_run_id: "9844345d-d171-4a73-8688-f47bec5f1308".into(),
        target_id: "MMS200_Basic".into(),
        label: "MMS200 · Item Basic".into(),
        host: "https://ion.example".into(),
        tenant: "TENANT_DEV".into(),
        company: "750".into(),
        division: Some("AAA".into()),
        local_file_name: "M3MW-MMS200-Basic-MMS200MI.AddItmBasic.csv".into(),
        remote_file_name: "M3MW-MMS200-Basic-984434-MMS200MI.AddItmBasic.csv".into(),
        sha256: sha.into(),
        size_bytes: 114,
        rows: 2,
        approved_by: "Pilot approval".into(),
        approved_at: 1,
        operator: "MATBRO25".into(),
        authenticated_as: "MATBRO25".into(),
        execution_identity: "MATBRO25".into(),
        trigger_mode: TRIGGER_MODE.into(),
        requested_at: completed_at.saturating_sub(1),
        completed_at,
        http_status: http,
        list_metadata: None,
        outcome,
        error: None,
    }
}

fn cleanup(outcome: CleanupOutcome, completed_at: u64) -> CleanupReceipt {
    CleanupReceipt {
        schema_version: SCHEMA_VERSION,
        action: "cleanup".into(),
        target_run_id: "9844345d-d171-4a73-8688-f47bec5f1308".into(),
        target_id: "MMS200_Basic".into(),
        label: "MMS200 · Item Basic".into(),
        host: "https://ion.example".into(),
        tenant: "TENANT_DEV".into(),
        company: "750".into(),
        division: Some("AAA".into()),
        remote_file_name: "M3MW-MMS200-Basic-984434-MMS200MI.AddItmBasic.csv".into(),
        file_sha256: "hash".into(),
        size_bytes: 114,
        rows: 2,
        approved_by: Some("Pilot approval".into()),
        approved_at: Some(1),
        operator: "MATBRO25".into(),
        authenticated_as: "MATBRO25".into(),
        execution_identity: "MATBRO25".into(),
        trigger_mode: TRIGGER_MODE.into(),
        requested_at: completed_at.saturating_sub(1),
        completed_at,
        http_status: Some(204),
        list_metadata: None,
        still_listed: false,
        outcome,
        error: None,
    }
}

#[test]
fn run_based_remote_names_are_unique_and_fit_the_limit() {
    let generated = "M3MW-MMS200-Basic-MMS200MI.AddItmBasic.csv";
    let first = remote_file_name("9844345d-d171-4a73-8688-f47bec5f1308", generated)
        .expect("first remote name");
    assert_eq!(first, "M3MW-MMS200-Basic-984434-MMS200MI.AddItmBasic.csv");
    assert!(first.chars().count() <= MAX_REMOTE_NAME_CHARS);

    let second = remote_file_name("ab12cd34-d171-4a73-8688-f47bec5f1308", generated)
        .expect("second remote name");
    assert_ne!(first, second);
    assert!(second.contains("-ab12cd-"));

    let long = format!("M3MW-{}-MMS200MI.AddItmBasic.csv", "A".repeat(20));
    assert_eq!(long.chars().count(), 50);
    let trimmed = remote_file_name("9844345d-d171-4a73-8688-f47bec5f1308", &long)
        .expect("trimmed remote name");
    assert_eq!(trimmed.chars().count(), 50);
    assert!(trimmed.ends_with("-984434-MMS200MI.AddItmBasic.csv"));
    assert!(trimmed.starts_with("M3MW-"));
}

#[test]
fn remote_names_reject_paths_and_unusable_generations() {
    for generated in ["../escape.csv", "folder/file.csv", "name.txt", ".csv"] {
        assert!(remote_file_name("9844345d-d171-4a73-8688-f47bec5f1308", generated).is_err());
    }
    assert!(remote_file_name("run-1", "M3MW-X-MMS200MI.AddItmBasic.csv").is_err());
}

#[test]
fn validates_the_approved_csv_before_upload() {
    let bytes = b"CONO,ITNO\n750,A001\n";
    let record = generation("hash", bytes.len() as u64, 1, &["CONO", "ITNO"]);
    assert!(validate_content(bytes, &record).is_ok());

    let wrong_header = b"CONO,ITDS\n750,A001\n";
    let wrong_header_record = generation("hash", wrong_header.len() as u64, 1, &["CONO", "ITNO"]);
    assert!(
        validate_content(wrong_header, &wrong_header_record)
            .expect_err("header mismatch")
            .contains("header")
    );

    let wrong_rows = b"CONO,ITNO\n750,A001\n750,A002\n";
    let wrong_rows_record = generation("hash", wrong_rows.len() as u64, 1, &["CONO", "ITNO"]);
    assert!(
        validate_content(wrong_rows, &wrong_rows_record)
            .expect_err("row mismatch")
            .contains("rows")
    );

    let bom = b"\xEF\xBB\xBFCONO,ITNO\n750,A001\n";
    let bom_record = generation("hash", bom.len() as u64, 1, &["CONO", "ITNO"]);
    assert!(
        validate_content(bom, &bom_record)
            .expect_err("BOM")
            .contains("byte-order mark")
    );

    let src_row = b"src_row,CONO,ITNO\n1,750,A001\n";
    let src_row_record = generation(
        "hash",
        src_row.len() as u64,
        1,
        &["src_row", "CONO", "ITNO"],
    );
    assert!(
        validate_content(src_row, &src_row_record)
            .expect_err("src_row")
            .contains("src_row")
    );

    let invalid_utf8 = b"CONO,ITNO\n750,\xFF\n";
    let invalid_record = generation("hash", invalid_utf8.len() as u64, 1, &["CONO", "ITNO"]);
    assert!(
        validate_content(invalid_utf8, &invalid_record)
            .expect_err("UTF-8")
            .contains("UTF-8")
    );
}

#[test]
fn counts_quoted_records_with_embedded_newlines() {
    let bytes = b"CONO,ITNO,DESC\n750,A001,\"Hello\nWorld\"\n";
    let record = generation("hash", bytes.len() as u64, 1, &["CONO", "ITNO", "DESC"]);
    assert!(validate_content(bytes, &record).is_ok());
}

#[test]
fn parses_list_metadata_and_rejects_malformed_lists() {
    let files = parse_remote_files(
        br#"[{"filename":"M3MW-test.csv","lastModified":1262347200000,"length":123}]"#,
    )
    .expect("list");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].filename, "M3MW-test.csv");
    assert_eq!(files[0].last_modified, 1_262_347_200_000);
    assert_eq!(files[0].length, 123);

    let wrapped = parse_remote_files(
        br#"{"files":[{"filename":"M3MW-test.csv","lastModified":1,"length":2}]}"#,
    )
    .expect("wrapped list");
    assert_eq!(wrapped.len(), 1);

    assert!(parse_remote_files(b"not json").is_err());
    assert!(parse_remote_files(br#"{"unexpected":true}"#).is_err());
    assert!(parse_remote_files(br#"[{"filename":7}]"#).is_err());
}

#[test]
fn classifies_verified_conflicting_and_cleaned_remote_state() {
    let record = generation("current", 114, 2, &["CONO", "ITNO"]);

    let verified = upload(UploadOutcome::Verified, 10, "current", Some(201));
    assert_eq!(
        remote_state(Some(&record), Some(&verified), None),
        "verified"
    );

    let old = upload(UploadOutcome::Verified, 10, "old", Some(201));
    assert_eq!(remote_state(Some(&record), Some(&old), None), "conflict");

    let deleted = cleanup(CleanupOutcome::Deleted, 20);
    assert_eq!(
        remote_state(Some(&record), Some(&verified), Some(&deleted)),
        "cleaned"
    );

    let unverified = upload(UploadOutcome::Failed, 10, "current", None);
    assert_eq!(
        remote_state(Some(&record), Some(&unverified), None),
        "unverified"
    );

    let rejected = upload(UploadOutcome::Failed, 10, "current", Some(403));
    assert_eq!(remote_state(Some(&record), Some(&rejected), None), "failed");

    let failed_cleanup = cleanup(CleanupOutcome::Unverified, 20);
    assert_eq!(
        remote_state(Some(&record), Some(&verified), Some(&failed_cleanup)),
        "cleanup-unverified"
    );
}

#[test]
fn file_api_errors_name_the_required_permission_and_conflict_behavior() {
    let forbidden = file_api_error(403, br#"{"message":"Forbidden"}"#);
    assert!(forbidden.contains("M3BE-FileAdmin"));
    assert!(forbidden.contains("M3BE-FileViewer"));
    assert!(!forbidden.contains("rejected the token"));

    let conflict = file_api_error(409, b"");
    assert!(conflict.contains("already exists"));
    assert!(conflict.contains("Nothing was overwritten"));

    let rejected = file_api_error(401, b"");
    assert!(rejected.contains("Sign in again"));

    let server = file_api_error(503, br#"{"message":"Unavailable"}"#);
    assert!(server.contains("HTTP 503"));
    assert!(server.contains("Unavailable"));
}

#[test]
fn receipts_record_the_identity_status_and_list_metadata() {
    let mut receipt = upload(UploadOutcome::Verified, 10, "hash", Some(201));
    receipt.list_metadata = Some(RemoteFile {
        filename: receipt.remote_file_name.clone(),
        last_modified: 1,
        length: 114,
    });
    let value = serde_json::to_value(&receipt).expect("receipt JSON");
    for key in [
        "host",
        "tenant",
        "company",
        "division",
        "remote_file_name",
        "sha256",
        "size_bytes",
        "http_status",
        "list_metadata",
        "approved_by",
        "approved_at",
        "operator",
        "authenticated_as",
        "execution_identity",
        "trigger_mode",
        "requested_at",
        "completed_at",
    ] {
        assert!(value.get(key).is_some(), "missing receipt field {key}");
    }
    assert_eq!(value["trigger_mode"], TRIGGER_MODE);
    assert_eq!(value["list_metadata"]["length"], 114);

    let cleanup = cleanup(CleanupOutcome::Deleted, 20);
    let cleanup_value = serde_json::to_value(&cleanup).expect("cleanup JSON");
    for key in [
        "host",
        "tenant",
        "company",
        "division",
        "remote_file_name",
        "file_sha256",
        "size_bytes",
        "rows",
        "operator",
        "authenticated_as",
        "execution_identity",
        "trigger_mode",
        "list_metadata",
        "still_listed",
        "outcome",
        "completed_at",
    ] {
        assert!(
            cleanup_value.get(key).is_some(),
            "missing cleanup field {key}"
        );
    }
}
