<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";

  import type {
    ApprovalResult,
    ApprovalStatus,
    EvidenceExportResult,
    ProjectSnapshot,
    TargetRun,
    ValidationSummary,
  } from "$lib/workbench-types";

  type Props = {
    run: TargetRun;
    onclose: () => void;
    onproject: (project: ProjectSnapshot) => void;
    onnotice: (message: string) => void;
  };

  let { run, onclose, onproject, onnotice }: Props = $props();

  let status = $state<ApprovalStatus | null>(null);
  let approver = $state("");
  let note = $state("");
  let busy = $state("");
  let error = $state("");
  let localNotice = $state("");

  let validation = $derived<ValidationSummary | null>(status?.validation ?? null);

  onMount(() => {
    void loadStatus();
  });

  async function loadStatus() {
    busy = "load";
    error = "";
    try {
      status = await invoke<ApprovalStatus>("approval_status", { targetRunId: run.id });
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

<div class="overlay">
  <button class="scrim" aria-label="Close approval panel" onclick={onclose}></button>
  <div class="panel" role="dialog" aria-modal="true" aria-label={`Approval and evidence for ${run.label}`}>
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
        <button class="close" aria-label="Close" onclick={onclose}>×</button>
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
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
    padding: 15px 18px 11px;
    border-bottom: 1px solid #e2e8f0;
  }
  .eyebrow {
    margin: 0 0 4px;
    color: #2563eb;
    font-size: 8px;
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
    font-size: 9px;
  }
  .dot {
    margin: 0 5px;
  }
  .head-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .badge {
    padding: 4px 8px;
    border-radius: 999px;
    font-size: 8px;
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
  .body {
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
    font-size: 11px;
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
    font-size: 7px;
    font-weight: 800;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }
  dd {
    margin: 2px 0 0;
    color: #0f172a;
    font-size: 9px;
    overflow-wrap: anywhere;
  }
  dd.bad {
    color: #b91c1c;
    font-weight: 800;
  }
  .mono {
    font-family: "Cascadia Code", Consolas, monospace;
    font-size: 8px;
  }
  .muted {
    margin: 0;
    color: #64748b;
    font-size: 9px;
  }
  .ok-copy {
    margin: 0;
    color: #047857;
    font-size: 9px;
  }
  .blockers {
    margin: 8px 0 0;
    padding-left: 17px;
    color: #991b1b;
    font-size: 9px;
  }
  .blockers li + li {
    margin-top: 3px;
  }
  .path {
    margin: 9px 0 0;
    color: #94a3b8;
    font-family: "Cascadia Code", Consolas, monospace;
    font-size: 7px;
    overflow-wrap: anywhere;
  }
  .error,
  .notice {
    margin-bottom: 10px;
    padding: 8px 10px;
    border-radius: 8px;
    font-size: 9px;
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
    font-size: 7px;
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
    font-size: 9px;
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
    font-size: 9px;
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
    font-size: 8px;
    line-height: 1.5;
  }
  @media (max-width: 640px) {
    .approval-form {
      grid-template-columns: 1fr;
    }
  }
</style>
