<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";

  import type {
    ApprovalResult,
    ApprovalStatus,
    CleanupResult,
    EvidenceExportResult,
    ProjectSnapshot,
    RemoteCheckResult,
    TargetRun,
    UploadReceipt,
    UploadResult,
    UploadStatus,
    ValidationSummary,
  } from "$lib/workbench-types";

  type Props = {
    run: TargetRun;
    onclose: () => void;
    onproject: (project: ProjectSnapshot) => void;
    onnotice: (message: string) => void;
    mode?: "modal" | "page";
  };

  let { run, onclose, onproject, onnotice, mode = "modal" }: Props = $props();

  let status = $state<ApprovalStatus | null>(null);
  let upload = $state<UploadStatus | null>(null);
  let approver = $state("");
  let note = $state("");
  let operator = $state("");
  let busy = $state("");
  let error = $state("");
  let localNotice = $state("");
  let remoteCheck = $state<RemoteCheckResult | null>(null);
  let replaceConfirmed = $state(false);
  let cleanupConfirmed = $state(false);
  let cleanupName = $state("");

  let validation = $derived<ValidationSummary | null>(status?.validation ?? null);
  let lastUpload = $derived<UploadReceipt | null>(upload?.upload ?? null);
  let lastCleanup = $derived(upload?.cleanup ?? null);

  onMount(() => {
    void loadStatus();
  });

  async function loadStatus() {
    busy = "load";
    error = "";
    try {
      status = await invoke<ApprovalStatus>("approval_status", { targetRunId: run.id });
      try {
        upload = await invoke<UploadStatus>("upload_status", { targetRunId: run.id });
        if (!operator) operator = upload.authenticated_as ?? "";
      } catch (reason) {
        upload = null;
        error = `Approval evidence loaded, but upload evidence could not be read: ${String(reason)}`;
      }
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = "";
    }
  }

  async function generate() {
    busy = "generate";
    error = "";
    localNotice = "";
    try {
      const result = await invoke<ApprovalResult>("generation_generate", {
        targetRunId: run.id,
      });
      status = result.status;
      onproject(result.project);
      localNotice = result.status.generation
        ? `Generated ${result.status.generation.file_name} (${result.status.generation.rows} rows).`
        : "EVS100 file generated.";
      onnotice(localNotice);
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = "";
    }
  }

  async function approve() {
    busy = "approve";
    error = "";
    localNotice = "";
    try {
      const result = await invoke<ApprovalResult>("approval_approve", {
        targetRunId: run.id,
        approver: approver.trim() || null,
        note: note.trim() || null,
      });
      status = result.status;
      onproject(result.project);
      localNotice = `Approved by ${result.status.approval?.approver ?? "the approver"}.`;
      onnotice(localNotice);
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = "";
    }
  }

  async function uploadFile() {
    busy = "upload";
    error = "";
    localNotice = "";
    remoteCheck = null;
    try {
      const result = await invoke<UploadResult>("upload_file", {
        targetRunId: run.id,
        operator: operator.trim() || null,
      });
      status = result.approval;
      upload = result.upload;
      onproject(result.project);
      if (result.receipt.outcome === "verified") {
        localNotice = `Uploaded and verified ${result.receipt.remote_file_name} in FileImport.`;
      } else if (result.receipt.outcome === "conflict") {
        localNotice =
          "The remote file already exists. Nothing was overwritten; confirm a replacement or clean up the remote file.";
      } else {
        error = result.receipt.error ?? "The upload was not verified.";
      }
      onnotice(localNotice || error);
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = "";
    }
  }

  async function replaceRemote() {
    if (!replaceConfirmed) {
      error = "Confirm that you understand the remote file will be replaced.";
      return;
    }
    busy = "replace";
    error = "";
    localNotice = "";
    try {
      const result = await invoke<UploadResult>("upload_replace", {
        targetRunId: run.id,
        confirmFileName: upload?.remote_file_name ?? "",
        confirmReplace: true,
        operator: operator.trim() || null,
      });
      status = result.approval;
      upload = result.upload;
      replaceConfirmed = false;
      remoteCheck = null;
      onproject(result.project);
      localNotice =
        result.receipt.outcome === "verified"
          ? `Replaced and verified ${result.receipt.remote_file_name}.`
          : result.receipt.error ?? "The replacement was not verified.";
      onnotice(localNotice);
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = "";
    }
  }

  async function checkRemote() {
    busy = "check";
    error = "";
    localNotice = "";
    try {
      remoteCheck = await invoke<RemoteCheckResult>("upload_check", {
        targetRunId: run.id,
      });
      if (remoteCheck.error) {
        error = remoteCheck.error;
        onnotice(remoteCheck.error);
      } else {
        localNotice = remoteCheck.exists
          ? `FileImport lists ${remoteCheck.remote_file_name} (${formatBytes(remoteCheck.file?.length)}).`
          : `${remoteCheck.remote_file_name} is not listed in FileImport.`;
        onnotice(localNotice);
      }
    } catch (reason) {
      remoteCheck = null;
      error = String(reason);
    } finally {
      busy = "";
    }
  }

  async function cleanupRemote() {
    if (!cleanupConfirmed) {
      error = "Confirm that you understand the remote file will be deleted.";
      return;
    }
    if (cleanupName.trim() !== (upload?.cleanup_file_name ?? "")) {
      error = "Type the exact remote file name before deleting it.";
      return;
    }
    busy = "cleanup";
    error = "";
    localNotice = "";
    try {
      const result = await invoke<CleanupResult>("upload_cleanup", {
        targetRunId: run.id,
        confirmFileName: cleanupName.trim(),
        operator: operator.trim() || null,
      });
      status = result.approval;
      upload = result.upload;
      remoteCheck = null;
      cleanupConfirmed = false;
      cleanupName = "";
      onproject(result.project);
      localNotice =
        result.receipt.outcome === "deleted"
          ? `Deleted and verified ${result.receipt.remote_file_name} is no longer in FileImport.`
          : result.receipt.outcome === "already-absent"
            ? `${result.receipt.remote_file_name} was already absent; no delete was needed.`
            : result.receipt.error ?? "The cleanup was not verified.";
      onnotice(localNotice);
      if (result.receipt.outcome !== "deleted" && result.receipt.outcome !== "already-absent") {
        error = localNotice;
      }
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = "";
    }
  }

  async function exportEvidence() {
    const folder = await open({
      directory: true,
      multiple: false,
      title: "Choose the approval evidence folder",
    });
    if (typeof folder !== "string") return;
    busy = "export";
    error = "";
    localNotice = "";
    try {
      const result = await invoke<EvidenceExportResult>("approval_export_evidence", {
        targetRunId: run.id,
        folder,
      });
      localNotice = `Exported ${result.files.length} evidence file(s).`;
      onnotice(localNotice);
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = "";
    }
  }

  function statusLabel(value: string | undefined): string {
    const labels: Record<string, string> = {
      "not-validated": "Not validated",
      ready: "Ready to generate",
      generated: "Generated",
      "review-only": "Review only",
      approved: "Approved",
      stale: "Stale",
      blocked: "Blocked",
    };
    return value ? labels[value] ?? value : "Loading";
  }

  function statusTone(value: string | undefined): string {
    if (value === "approved") return "ok";
    if (value === "generated" || value === "ready") return "ready";
    if (value === "review-only") return "warn";
    if (value === "stale" || value === "blocked") return "error";
    return "muted";
  }

  function uploadStateLabel(value: string | undefined): string {
    const labels: Record<string, string> = {
      none: "Not uploaded",
      verified: "Verified remote",
      conflict: "Remote conflict",
      unverified: "Unverified",
      failed: "Upload failed",
      cleaned: "Cleaned up",
      "cleanup-unverified": "Cleanup unverified",
    };
    return value ? labels[value] ?? value : "Not uploaded";
  }

  function uploadStateTone(value: string | undefined): string {
    if (value === "verified") return "ok";
    if (value === "cleaned") return "ready";
    if (value === "conflict" || value === "unverified" || value === "cleanup-unverified" || value === "failed") {
      return "error";
    }
    return "muted";
  }

  function uploadOutcomeLabel(receipt: UploadReceipt | null): string {
    if (!receipt) return "";
    const labels: Record<string, string> = {
      verified: "Upload verified",
      conflict: "Upload blocked: file already exists",
      "uploaded-unverified": "Upload not verified",
      failed: "Upload failed",
    };
    return labels[receipt.outcome] ?? receipt.outcome;
  }

  function cleanupOutcomeLabel(value: string | undefined): string {
    const labels: Record<string, string> = {
      deleted: "Deleted and verified absent",
      "already-absent": "Already absent at cleanup check",
      unverified: "Delete not verified",
      failed: "Cleanup failed",
    };
    return value ? labels[value] ?? value : "";
  }

  function formatEpochMs(value: number | null | undefined): string {
    if (!value) return "—";
    return new Date(value).toLocaleString(undefined, {
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function formatTimestamp(seconds: number | null | undefined): string {
    if (!seconds) return "—";
    return new Date(seconds * 1000).toLocaleString(undefined, {
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function formatBytes(bytes: number | null | undefined): string {
    if (bytes === null || bytes === undefined) return "—";
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`;
  }

  function shortHash(hash: string | null | undefined): string {
    return hash ? `${hash.slice(0, 12)}…` : "—";
  }
</script>

<div class={mode === "page" ? "page-shell" : "overlay"}>
  {#if mode === "modal"}
    <button class="scrim" aria-label="Close approval panel" onclick={onclose}></button>
  {/if}
  <div
    class={mode === "page" ? "panel page" : "panel"}
    role={mode === "page" ? "region" : "dialog"}
    aria-modal={mode === "modal" ? "true" : undefined}
    aria-label={`Approval and evidence for ${run.label}`}
  >
    <header class="head">
      <div>
        <p class="eyebrow">APPROVAL &amp; EVIDENCE</p>
        <h2>{run.label}</h2>
        <p class="sub">
          {status?.target_id ?? run.target_id}
          <span class="dot">·</span>
          Division {run.division ?? "unassigned"}
        </p>
      </div>
      <div class="head-actions">
        <span class="badge {statusTone(status?.status)}">{statusLabel(status?.status)}</span>
        <button
          class="close"
          class:back={mode === "page"}
          aria-label={mode === "page" ? "Back to project" : "Close"}
          onclick={onclose}
        >{mode === "page" ? "← Project" : "×"}</button>
      </div>
    </header>

    <div class="body">
      {#if error}
        <div class="error">{error}</div>
      {/if}
      {#if localNotice}
        <div class="notice">{localNotice}</div>
      {/if}
      {#if busy === "load"}
        <p class="muted">Loading approval state…</p>
      {:else if status}
        <div class="grid">
          <section class="card">
            <h3>Validation</h3>
            {#if validation}
              <dl class="facts">
                <div><dt>Metadata</dt><dd>{validation.metadata_source === "mi" ? "Live MI snapshot" : "Curated template"}</dd></div>
                <div><dt>Snapshot</dt><dd title={validation.metadata_snapshot_id ?? ""}>{shortHash(validation.metadata_snapshot_id)}</dd></div>
                <div><dt>Rows</dt><dd>{validation.rows}</dd></div>
                <div><dt>Errors</dt><dd class:bad={validation.errors > 0}>{validation.errors}</dd></div>
                <div><dt>Warnings</dt><dd>{validation.warnings}</dd></div>
                <div><dt>Validated</dt><dd>{formatTimestamp(validation.validated_at)}</dd></div>
                <div><dt>Company</dt><dd>{validation.company ?? "—"}</dd></div>
                <div><dt>Division</dt><dd>{validation.division ?? "unassigned"}</dd></div>
              </dl>
            {:else}
              <p class="muted">Validate the target before generating an EVS100 file.</p>
            {/if}
          </section>

          <section class="card">
            <h3>Generation</h3>
            {#if status.generation}
              <dl class="facts">
                <div><dt>File</dt><dd class="mono" title={status.file_path ?? ""}>{status.generation.file_name}</dd></div>
                <div><dt>Rows</dt><dd>{status.generation.rows}</dd></div>
                <div><dt>Size</dt><dd>{formatBytes(status.generation.size_bytes)}</dd></div>
                <div><dt>SHA-256</dt><dd class="mono" title={status.generation.sha256}>{shortHash(status.generation.sha256)}</dd></div>
                <div><dt>Generated</dt><dd>{formatTimestamp(status.generation.generated_at)}</dd></div>
                <div><dt>Approval eligible</dt><dd>{status.generation.approval_eligible ? "Yes" : "No"}</dd></div>
              </dl>
              {#if !status.generation.approval_eligible && status.generation.blockers.length > 0}
                <ul class="blockers">
                  {#each status.generation.blockers as blocker}
                    <li>{blocker}</li>
                  {/each}
                </ul>
              {/if}
            {:else}
              <p class="muted">No EVS100 file has been generated for this run.</p>
            {/if}
          </section>

          <section class="card">
            <h3>Approval</h3>
            {#if status.approval}
              <dl class="facts">
                <div><dt>Approver</dt><dd>{status.approval.approver}</dd></div>
                <div><dt>Authenticated as</dt><dd>{status.approval.authenticated_as ?? "—"}</dd></div>
                <div><dt>Approved</dt><dd>{formatTimestamp(status.approval.approved_at)}</dd></div>
                <div><dt>File SHA-256</dt><dd class="mono" title={status.approval.file_sha256}>{shortHash(status.approval.file_sha256)}</dd></div>
                <div><dt>Execution identity</dt><dd>{status.approval.execution_identity ?? "—"}</dd></div>
                <div><dt>Trigger</dt><dd>{status.approval.trigger_mode}</dd></div>
                {#if status.approval.note}<div class="wide"><dt>Note</dt><dd>{status.approval.note}</dd></div>{/if}
              </dl>
            {:else}
              <p class="muted">Not approved. Approval binds this exact file and input set.</p>
            {/if}
          </section>

          <section class="card">
            <h3>Approval gate</h3>
            {#if status.approval_blockers.length === 0}
              <p class="ok-copy">All approval checks pass for the current inputs.</p>
            {:else}
              <ul class="blockers">
                {#each status.approval_blockers as blocker}
                  <li>{blocker}</li>
                {/each}
              </ul>
            {/if}
            {#if status.evidence_dir}
              <p class="path" title={status.evidence_dir}>{status.evidence_dir}</p>
            {/if}
          </section>
        </div>

        <div class="approval-form">
          <label>
            <span>Approver</span>
            <input bind:value={approver} placeholder={status.authenticated_as ?? "Your name"} maxlength="120" />
          </label>
          <label class="note">
            <span>Note (optional)</span>
            <textarea bind:value={note} rows="2" maxlength="500" placeholder="Pilot approval, review reference, or exception"></textarea>
          </label>
        </div>

        <div class="actions">
          <button class="primary" onclick={generate} disabled={busy !== "" || !status.can_generate}>
            {busy === "generate" ? "Generating…" : "Generate EVS100 CSV"}
          </button>
          <button class="primary approve" onclick={approve} disabled={busy !== "" || !status.can_approve}>
            {busy === "approve" ? "Approving…" : "Approve this run"}
          </button>
          <button class="secondary" onclick={exportEvidence} disabled={busy !== "" || !status.approval}>
            {busy === "export" ? "Exporting…" : "Export evidence"}
          </button>
        </div>
        <p class="hint">
          Approval is a human decision. The app never writes M3 business data; EVS100 performs the import.
          {#if status.authenticated_as}
            The signed-in ION user is <strong>{status.authenticated_as}</strong>.
          {/if}
        </p>

        {#if upload}
          <section class="transfer">
            <div class="transfer-head">
              <div>
                <p class="eyebrow">UPLOAD &amp; HANDOFF</p>
                <h3>FileImport transfer</h3>
                <p class="muted">
                  Only the approved CSV is uploaded. Verification uses the FileImport listing; EVS100 still owns the business import.
                </p>
              </div>
              <span class="badge {uploadStateTone(upload.remote_state)}">{uploadStateLabel(upload.remote_state)}</span>
            </div>

            <div class="grid transfer-grid">
              <div class="card">
                <h4>Target file</h4>
                <dl class="facts">
                  <div class="wide"><dt>Remote name</dt><dd class="mono">{upload.remote_file_name ?? "—"}</dd></div>
                  <div class="wide"><dt>Local evidence file</dt><dd class="mono">{upload.local_file_name ?? "—"}</dd></div>
                  <div><dt>Rows</dt><dd>{upload.rows ?? "—"}</dd></div>
                  <div><dt>Size</dt><dd>{formatBytes(upload.size_bytes)}</dd></div>
                  <div><dt>SHA-256</dt><dd class="mono" title={upload.sha256 ?? ""}>{shortHash(upload.sha256)}</dd></div>
                  <div><dt>Approved by</dt><dd>{upload.approved_by ?? "—"}</dd></div>
                  <div><dt>Approved</dt><dd>{formatTimestamp(upload.approved_at)}</dd></div>
                </dl>
              </div>
              <div class="card">
                <h4>Execution identity</h4>
                <dl class="facts">
                  <div><dt>Tenant</dt><dd>{upload.tenant ?? "—"}</dd></div>
                  <div><dt>Company</dt><dd>{upload.company ?? "—"}</dd></div>
                  <div><dt>Division</dt><dd>{upload.division ?? "unassigned"}</dd></div>
                  <div><dt>M3 will record</dt><dd>{upload.authenticated_as ?? "Not signed in"}</dd></div>
                  <div><dt>Trigger</dt><dd>{upload.trigger_mode}</dd></div>
                </dl>
                <p class="identity">
                  The upload is attributed to the authenticated ION API identity. Interactive SSO uses the signed-in consultant; a backend-service credential uses its dedicated integration user.
                </p>
              </div>
            </div>

            {#if upload.blockers.length > 0}
              <ul class="blockers">
                {#each upload.blockers as blocker}
                  <li>{blocker}</li>
                {/each}
              </ul>
            {/if}

            <div class="transfer-actions">
              <label class="operator">
                <span>Operator</span>
                <input bind:value={operator} placeholder={upload.authenticated_as ?? "Your name"} maxlength="120" />
              </label>
              <button class="primary" onclick={uploadFile} disabled={busy !== "" || !upload.can_upload}>
                {busy === "upload" ? "Uploading…" : "Upload to FileImport"}
              </button>
              <button class="secondary" onclick={checkRemote} disabled={busy !== "" || !upload.remote_file_name}>
                {busy === "check" ? "Checking…" : "Check remote file"}
              </button>
            </div>

            {#if remoteCheck}
              {#if remoteCheck.error}
                <p class="remote-check absent">
                  {remoteCheck.http_status !== null ? `HTTP ${remoteCheck.http_status} · ` : ""}{remoteCheck.error}
                </p>
              {:else}
                <p class="remote-check {remoteCheck.exists ? "present" : "absent"}">
                  {remoteCheck.exists
                    ? `FileImport lists ${remoteCheck.remote_file_name} · ${formatBytes(remoteCheck.file?.length)} · modified ${formatEpochMs(remoteCheck.file?.lastModified)}`
                    : `${remoteCheck.remote_file_name} is not listed in FileImport.`}
                </p>
              {/if}
            {/if}

            {#if lastUpload}
              <div class="receipt {lastUpload.outcome}">
                <div class="receipt-head">
                  <strong>{uploadOutcomeLabel(lastUpload)}</strong>
                  <span>{formatTimestamp(lastUpload.completed_at)}</span>
                </div>
                <p>
                  {lastUpload.action === "replace" ? "Replace" : "Upload"}
                  {#if lastUpload.http_status !== null}· HTTP {lastUpload.http_status}{/if}
                  {#if lastUpload.list_metadata}
                    · listed {lastUpload.list_metadata.filename} ({formatBytes(lastUpload.list_metadata.length)})
                  {/if}
                </p>
                {#if lastUpload.error}<p class="receipt-error">{lastUpload.error}</p>{/if}
              </div>
            {/if}

            {#if lastUpload?.outcome === "conflict" || upload.remote_state === "conflict" || (remoteCheck?.exists === true && upload.remote_state !== "verified")}
              <div class="confirm-row">
                <label class="check">
                  <input type="checkbox" bind:checked={replaceConfirmed} />
                  <span>I understand this replaces the existing remote file.</span>
                </label>
                <button class="danger" onclick={replaceRemote} disabled={busy !== "" || !replaceConfirmed || !upload.can_replace}>
                  {busy === "replace" ? "Replacing…" : "Replace remote file"}
                </button>
              </div>
            {/if}

            <section class="handoff">
              <h4>EVS100 option 20</h4>
              <ol>
                <li>In M3, open <strong>M3 Data Import. Open (EVS100)</strong> and choose option <strong>20</strong>.</li>
                <li>Select the <strong>FileImport</strong> folder and the exact file <span class="mono">{upload.remote_file_name ?? "—"}</span>.</li>
                <li>Run the import and confirm M3 accepted the file.</li>
                <li>Review <strong>EVS110</strong> (import log), <strong>MNS320</strong> (items), and <strong>CRS420</strong> (customers).</li>
                <li>The workbench does not claim row-level success; EVS100 and M3 own the import result.</li>
              </ol>
            </section>

            <section class="cleanup">
              <h4>Explicit cleanup</h4>
              <p class="muted">
                Cleanup is never automatic. Closing the project, forgetting the credential, or archiving the project leaves the remote file. Check EVS110 and the target program before deleting.
              </p>
              <div class="cleanup-row">
                <label class="operator">
                  <span>Type the exact remote file name</span>
                  <input bind:value={cleanupName} placeholder={upload.cleanup_file_name ?? ""} maxlength="50" />
                </label>
                <label class="check">
                  <input type="checkbox" bind:checked={cleanupConfirmed} />
                  <span>I understand this deletes the remote file.</span>
                </label>
                <button
                  class="danger"
                  onclick={cleanupRemote}
                  disabled={busy !== "" || !cleanupConfirmed || cleanupName.trim() !== (upload.cleanup_file_name ?? "") || (!upload.can_cleanup && remoteCheck?.exists !== true)}
                >
                  {busy === "cleanup" ? "Deleting…" : "Delete remote file"}
                </button>
              </div>
              {#if lastCleanup}
                <div class="receipt {lastCleanup.outcome}">
                  <div class="receipt-head">
                    <strong>{cleanupOutcomeLabel(lastCleanup.outcome)}</strong>
                    <span>{formatTimestamp(lastCleanup.completed_at)}</span>
                  </div>
                  <p>
                    {lastCleanup.remote_file_name}
                    {#if lastCleanup.http_status !== null}· HTTP {lastCleanup.http_status}{/if}
                    {#if lastCleanup.still_listed}· still listed{/if}
                  </p>
                  {#if lastCleanup.error}<p class="receipt-error">{lastCleanup.error}</p>{/if}
                </div>
              {/if}
            </section>
          </section>
        {/if}
      {/if}
    </div>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 48;
    display: grid;
    place-items: center;
    padding: 12px;
  }
  .scrim {
    position: absolute;
    inset: 0;
    border: 0;
    background: rgba(15, 23, 42, 0.45);
  }
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(980px, calc(100vw - 24px));
    max-height: calc(100vh - 24px);
    overflow: hidden;
    border: 1px solid #dce4ef;
    border-radius: 14px;
    background: #fff;
    box-shadow: 0 24px 70px rgba(15, 23, 42, 0.22);
  }
  .page-shell {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    padding: 0;
  }
  .panel.page {
    flex: 1;
    min-height: 0;
    width: 100%;
    max-width: none;
    height: auto;
    max-height: none;
    border: 0;
    border-radius: 0;
    box-shadow: none;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
    padding: 15px 18px 11px;
    border-bottom: 1px solid #e2e8f0;
  }
  .head > div:first-child {
    min-width: 0;
  }
  .eyebrow {
    margin: 0 0 4px;
    color: #2563eb;
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.11em;
  }
  h2 {
    margin: 0;
    color: #0f172a;
    font-size: 18px;
  }
  .sub {
    margin: 4px 0 0;
    color: #64748b;
    font-size: 12px;
  }
  .dot {
    margin: 0 5px;
  }
  .head-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
  }
  .badge {
    padding: 4px 8px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 800;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .badge.ok {
    color: #065f46;
    background: #ecfdf5;
  }
  .badge.ready {
    color: #1d4ed8;
    background: #eff6ff;
  }
  .badge.warn {
    color: #92400e;
    background: #fffbeb;
  }
  .badge.error {
    color: #991b1b;
    background: #fef2f2;
  }
  .badge.muted {
    color: #475569;
    background: #f1f5f9;
  }
  .close {
    display: grid;
    place-items: center;
    width: 29px;
    height: 29px;
    border: 0;
    border-radius: 7px;
    color: #64748b;
    background: transparent;
    font-size: 19px;
  }
  .close.back {
    width: auto;
    min-width: 92px;
    padding: 0 10px;
    color: #1d4ed8;
    background: #eff6ff;
    font-size: 12px;
    font-weight: 750;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 18px 18px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: 10px;
  }
  .card {
    padding: 11px 12px;
    border: 1px solid #e2e8f0;
    border-radius: 10px;
    background: #fbfdff;
  }
  h3 {
    margin: 0 0 8px;
    color: #0f172a;
    font-size: 12px;
  }
  .facts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 7px;
    margin: 0;
  }
  .facts div {
    min-width: 0;
  }
  .facts .wide {
    grid-column: 1 / -1;
  }
  dt {
    color: #64748b;
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }
  dd {
    margin: 2px 0 0;
    color: #0f172a;
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  dd.bad {
    color: #b91c1c;
    font-weight: 800;
  }
  .mono {
    font-family: "Cascadia Code", Consolas, monospace;
    font-size: 12px;
  }
  .muted {
    margin: 0;
    color: #64748b;
    font-size: 12px;
  }
  .ok-copy {
    margin: 0;
    color: #047857;
    font-size: 12px;
  }
  .blockers {
    margin: 8px 0 0;
    padding-left: 17px;
    color: #991b1b;
    font-size: 12px;
  }
  .blockers li + li {
    margin-top: 3px;
  }
  .path {
    margin: 9px 0 0;
    color: #94a3b8;
    font-family: "Cascadia Code", Consolas, monospace;
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .error,
  .notice {
    margin-bottom: 10px;
    padding: 8px 10px;
    border-radius: 8px;
    font-size: 12px;
  }
  .error {
    border: 1px solid #fecaca;
    color: #991b1b;
    background: #fef2f2;
  }
  .notice {
    border: 1px solid #bbf7d0;
    color: #166534;
    background: #f0fdf4;
  }
  .approval-form {
    display: grid;
    grid-template-columns: minmax(160px, 220px) minmax(0, 1fr);
    gap: 10px;
    margin-top: 12px;
  }
  label {
    display: grid;
    gap: 4px;
  }
  label span {
    color: #64748b;
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }
  input,
  textarea {
    width: 100%;
    box-sizing: border-box;
    border: 1px solid #cbd5e1;
    border-radius: 7px;
    padding: 7px 8px;
    color: #0f172a;
    background: #fff;
    font: inherit;
    font-size: 12px;
  }
  textarea {
    resize: vertical;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 12px;
  }
  button.primary,
  button.secondary {
    border: 0;
    border-radius: 8px;
    padding: 8px 12px;
    font-size: 12px;
    font-weight: 800;
    cursor: pointer;
  }
  button.primary {
    color: #fff;
    background: #2563eb;
  }
  button.primary.approve {
    background: #047857;
  }
  button.secondary {
    color: #1e293b;
    background: #eef2f7;
  }
  button:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .hint {
    margin: 9px 0 0;
    color: #64748b;
    font-size: 12px;
    line-height: 1.5;
  }
  .transfer {
    margin-top: 18px;
    padding-top: 15px;
    border-top: 1px solid #e2e8f0;
  }
  .transfer-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }
  .transfer-head h3 {
    margin: 0;
    font-size: 13px;
  }
  .transfer-head .eyebrow {
    margin-bottom: 4px;
  }
  .transfer-grid {
    margin-top: 10px;
  }
  .card h4 {
    margin: 0 0 7px;
    color: #0f172a;
    font-size: 12px;
  }
  .identity {
    margin: 8px 0 0;
    color: #64748b;
    font-size: 12px;
    line-height: 1.45;
  }
  .transfer-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 8px;
    margin-top: 12px;
  }
  .operator {
    min-width: 220px;
    max-width: 320px;
  }
  .remote-check {
    margin: 10px 0 0;
    padding: 7px 10px;
    border-radius: 8px;
    font-size: 12px;
  }
  .remote-check.present {
    border: 1px solid #bbf7d0;
    color: #166534;
    background: #f0fdf4;
  }
  .remote-check.absent {
    border: 1px solid #e2e8f0;
    color: #475569;
    background: #f8fafc;
  }
  .receipt {
    margin-top: 10px;
    padding: 8px 10px;
    border-left: 3px solid #94a3b8;
    border-radius: 6px;
    background: #f8fafc;
    font-size: 12px;
  }
  .receipt.verified,
  .receipt.deleted {
    border-left-color: #059669;
    background: #f0fdf4;
  }
  .receipt.conflict,
  .receipt.failed,
  .receipt.unverified,
  .receipt.cleanup-unverified {
    border-left-color: #dc2626;
    background: #fef2f2;
  }
  .receipt-head {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    color: #0f172a;
  }
  .receipt-head span {
    color: #64748b;
    font-size: 12px;
  }
  .receipt p {
    margin: 3px 0 0;
    color: #475569;
  }
  .receipt-error {
    color: #991b1b !important;
  }
  .confirm-row,
  .cleanup-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    margin-top: 10px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 6px;
    color: #334155;
    font-size: 12px;
  }
  .check input {
    width: auto;
  }
  .handoff {
    margin-top: 14px;
    padding: 10px 12px;
    border: 1px dashed #cbd5e1;
    border-radius: 9px;
    background: #f8fafc;
  }
  .handoff ol {
    margin: 6px 0 0;
    padding-left: 18px;
    color: #334155;
    font-size: 12px;
    line-height: 1.55;
  }
  .cleanup {
    margin-top: 14px;
    padding-top: 12px;
    border-top: 1px dashed #e2e8f0;
  }
  .cleanup h4 {
    margin: 0 0 4px;
  }
  button.danger {
    border: 0;
    border-radius: 8px;
    padding: 8px 12px;
    color: #fff;
    background: #b91c1c;
    font-size: 12px;
    font-weight: 800;
  }
  @media (max-width: 640px) {
    .approval-form {
      grid-template-columns: 1fr;
    }
    .operator {
      max-width: none;
      width: 100%;
    }
  }
</style>
