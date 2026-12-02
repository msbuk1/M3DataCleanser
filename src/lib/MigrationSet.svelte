<script lang="ts">
  import type {
    CrossCheckReport,
    MigrationMember,
    MigrationSetSnapshot,
    TargetRun,
    ValidationIssue,
  } from "$lib/workbench-types";

  type Props = {
    snapshot: MigrationSetSnapshot | null;
    runs: TargetRun[];
    busy: boolean;
    checking: boolean;
    oncheck: () => void;
    onopen: (run: TargetRun) => void;
    onremove: (run: TargetRun) => void;
  };

  let { snapshot, runs, busy, checking, oncheck, onopen, onremove }: Props = $props();

  const targetNames: Record<string, string> = {
    MMS200_Basic: "MMS200 · Item Basic",
    MMS200_Fac: "MMS200 · Item Facility",
    MMS200_Whs: "MMS200 · Item Warehouse",
    CRS610: "CRS610 · Customer",
    CRS620: "CRS620 · Supplier",
    PDS001_Header: "PDS001 · Product Structure",
  };

  let pendingRemove = $state("");

  let members = $derived(snapshot?.members ?? []);
  let reports = $derived(snapshot?.reports ?? []);
  let failedChecks = $derived(reports.filter((report) => report.status === "failed").length);

  function runFor(member: MigrationMember): TargetRun | undefined {
    return runs.find((run) => run.id === member.target_run_id);
  }

  function reportsFor(member: MigrationMember): CrossCheckReport[] {
    return reports.filter((report) => report.child_target_id === member.target_id);
  }

  function targetLabel(targetId: string): string {
    return targetNames[targetId] ?? targetId;
  }

  function memberStatus(status: string): string {
    const labels: Record<string, string> = {
      empty: "No source",
      unvalidated: "Unvalidated",
      stale: "Stale",
      blocked: "Blocked",
      ready: "Validated",
    };
    return labels[status] ?? status;
  }

  function sourceLabel(state: string): string {
    const labels: Record<string, string> = {
      none: "None",
      ok: "Linked",
      stale: "Changed",
      missing: "Missing",
      error: "Unreadable",
    };
    return labels[state] ?? state;
  }

  function reportStatus(status: string): string {
    const labels: Record<string, string> = {
      passed: "Passed",
      warned: "Warnings",
      failed: "Failed",
      pending: "Pending",
      "missing-parent": "Missing parent",
    };
    return labels[status] ?? status;
  }

  function issueLocation(issue: ValidationIssue): string {
    return issue.row === null ? "target" : `row ${issue.row}`;
  }

  function formatTimestamp(seconds: number | null): string {
    if (!seconds) return "—";
    return new Date(seconds * 1000).toLocaleString(undefined, {
      year: "numeric",
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  }
</script>

<section class="migration">
  <header class="head">
    <div>
      <p class="eyebrow">MIGRATION SET</p>
      <h2>Target pipelines</h2>
      <p>
        Targets run in the suggested load order. Cross-checks read the validated outputs, never M3
        data, and report orphan rows against their source row.
      </p>
    </div>
    <div class="actions">
      {#if snapshot?.checked_at}
        <span class="stamp">Checked {formatTimestamp(snapshot.checked_at)}</span>
      {/if}
      {#if snapshot?.checks_stale}
        <span class="stale-chip">Inputs changed</span>
      {/if}
      <button class="primary" onclick={oncheck} disabled={busy || checking || members.length === 0}>
        {checking ? "Checking…" : "Run cross-checks"}
      </button>
    </div>
  </header>

  {#if members.length === 0}
    <div class="empty">
      <strong>The migration set is empty.</strong>
      <p>Add a target above to build the pipeline and declare its dependencies.</p>
    </div>
  {:else}
    <div class="canvas">
      {#each members as member, index}
        {@const run = runFor(member)}
        {@const memberChecks = reportsFor(member)}
        <article class="node {member.status}">
          <header>
            <span class="step">{String(index + 1).padStart(2, "0")}</span>
            <span class="badge {member.status}">{memberStatus(member.status)}</span>
          </header>
          <h3>{member.label}</h3>
          <p class="entity">{member.entity}</p>
          <p class="program">{member.mi_program} / {member.transaction}</p>

          <div class="facts">
            <div><strong>{member.rows.toLocaleString()}</strong><span>rows</span></div>
            <div><strong class:bad={member.errors > 0}>{member.errors}</strong><span>errors</span></div>
            <div><strong class:warn={member.warnings > 0}>{member.warnings}</strong><span>warnings</span></div>
          </div>

          <p class="division">
            Division: {member.division ?? "Unassigned"} ·
            <span class:warn={member.source_state !== "ok" && member.source_state !== "none"}>
              Source: {sourceLabel(member.source_state)}
            </span>
            · Metadata: {member.metadata_source === "mi" ? "MI snapshot" : "Template"}
          </p>
          {#if member.validated_at}
            <p class="validated">Validated {formatTimestamp(member.validated_at)}</p>
          {/if}

          {#if member.dependencies.length > 0}
            <div class="deps">
              {#each member.dependencies as dependency}
                <span class="dep">Needs {targetLabel(dependency)}</span>
              {/each}
            </div>
          {/if}

          {#each memberChecks as check}
            <div class="check-chip {check.status}">
              <span>{reportStatus(check.status)}</span>
              <span>{check.child_keys.join("+")} → {check.parent_keys.join("+")}</span>
            </div>
          {/each}

          {#if member.status === "ready"}
            <p class="gate">Approval required before upload</p>
          {/if}

          <div class="node-actions">
            <button class="open" onclick={() => run && onopen(run)} disabled={busy || !run}>
              Open pipeline
            </button>
            {#if pendingRemove === member.target_run_id}
              <div class="confirm">
                <span>Remove target, plan, mapping, and validation?</span>
                <div>
                  <button
                    class="danger"
                    disabled={busy}
                    onclick={() => {
                      pendingRemove = "";
                      if (run) onremove(run);
                    }}>Remove</button
                  >
                  <button class="ghost" onclick={() => (pendingRemove = "")}>Keep</button>
                </div>
              </div>
            {:else}
              <button
                class="remove"
                disabled={busy}
                onclick={() => (pendingRemove = member.target_run_id)}>Remove</button
              >
            {/if}
          </div>
        </article>
        {#if index < members.length - 1}
          <span class="arrow" aria-hidden="true">→</span>
        {/if}
      {/each}
    </div>
  {/if}

  {#if snapshot && snapshot.declarations > 0}
    <div class="checks" class:stale={snapshot.checks_stale}>
      <div class="checks-head">
        <div>
          <h3>Cross-checks</h3>
          <p>
            {reports.length} of {snapshot.declarations} declaration(s) reported
            {#if failedChecks > 0}· <strong class="bad">{failedChecks} failed</strong>{/if}
          </p>
        </div>
        {#if snapshot.checks_stale}
          <span class="stale-chip">Re-run after the latest change</span>
        {/if}
      </div>

      {#if reports.length === 0}
        <p class="not-checked">
          Dependencies are declared by the target contracts. Run cross-checks after both sides are
          validated.
        </p>
      {:else}
        <div class="report-list">
          {#each reports as report}
            <article class="report {report.status}">
              <div class="report-head">
                <div class="route">
                  <strong>{report.child_label}</strong>
                  <span class="route-arrow">→</span>
                  <strong>{report.parent_label}</strong>
                </div>
                <span class="badge {report.status}">{reportStatus(report.status)}</span>
              </div>
              <p class="keys">
                {report.child_keys.join(" + ")} → {report.parent_keys.join(" + ")}
              </p>
              <p class="message">{report.message}</p>
              {#if report.checked_rows > 0}
                <div class="report-counts">
                  <span>{report.checked_rows.toLocaleString()} checked</span>
                  <span>{report.matched_rows.toLocaleString()} matched</span>
                  <span class:bad={report.orphan_rows > 0}>{report.orphan_rows} orphan</span>
                  <span class:warn={report.missing_key_rows > 0}>
                    {report.missing_key_rows} blank key
                  </span>
                </div>
              {/if}
              {#if report.issues.length > 0}
                <ul class="issues">
                  {#each report.issues.slice(0, 3) as issue}
                    <li>
                      <span class="where">{issueLocation(issue)}</span>
                      <span class="field">{issue.field || "—"}</span>
                      <span class="text">{issue.message}</span>
                    </li>
                  {/each}
                </ul>
                {#if report.issues.length > 3 || report.issues_truncated}
                  <p class="more">
                    + {report.issues_truncated ? "additional" : report.issues.length - 3} issue(s)
                    not shown
                  </p>
                {/if}
              {/if}
            </article>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</section>

<style>
  .migration {
    margin-top: 26px;
    padding: 18px;
    border: 1px solid #dce4ef;
    border-radius: 14px;
    background: #fff;
    box-shadow: 0 6px 20px rgba(15, 23, 42, 0.04);
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
    padding-bottom: 14px;
    border-bottom: 1px solid #eaf0f7;
  }
  .eyebrow {
    margin: 0 0 4px;
    color: #2563eb;
    font-size: 12px;
    font-weight: 850;
    letter-spacing: 0.12em;
    text-transform: uppercase;
  }
  .head h2 {
    margin: 0 0 4px;
    font-size: 18px;
    letter-spacing: -0.02em;
  }
  .head p:last-child {
    max-width: 640px;
    margin: 0;
    color: #64748b;
    font-size: 12px;
    line-height: 1.55;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 7px;
  }
  .stamp {
    color: #94a3b8;
    font-size: 12px;
    white-space: nowrap;
  }
  .stale-chip {
    padding: 3px 7px;
    border-radius: 999px;
    color: #92400e;
    background: #fef3c7;
    font-size: 12px;
    font-weight: 750;
    white-space: nowrap;
  }
  .primary {
    padding: 8px 12px;
    border: 1px solid #2563eb;
    border-radius: 8px;
    color: #fff;
    background: #2563eb;
    font-size: 12px;
    font-weight: 700;
    line-height: 1;
  }
  .primary:hover:not(:disabled) {
    background: #1d4ed8;
  }
  button:disabled {
    cursor: default;
    opacity: 0.55;
  }
  .canvas {
    display: flex;
    align-items: stretch;
    gap: 6px;
    margin-top: 14px;
    padding-bottom: 8px;
    overflow-x: auto;
  }
  .node {
    display: flex;
    flex-direction: column;
    flex: 0 0 225px;
    min-height: 250px;
    padding: 12px;
    border: 1px solid #dce4ef;
    border-top: 3px solid #cbd5e1;
    border-radius: 10px;
    background: #fff;
  }
  .node.ready {
    border-top-color: #059669;
  }
  .node.blocked,
  .node.stale {
    border-top-color: #dc2626;
  }
  .node.unvalidated {
    border-top-color: #d97706;
  }
  .node header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .step {
    color: #94a3b8;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 12px;
  }
  .badge {
    padding: 3px 6px;
    border-radius: 999px;
    color: #64748b;
    background: #f1f5f9;
    font-size: 12px;
    font-weight: 750;
    white-space: nowrap;
  }
  .badge.ready,
  .badge.passed {
    color: #047857;
    background: #d1fae5;
  }
  .badge.blocked,
  .badge.failed {
    color: #991b1b;
    background: #fee2e2;
  }
  .badge.stale,
  .badge.warned {
    color: #92400e;
    background: #fef3c7;
  }
  .badge.unvalidated,
  .badge.pending {
    color: #1d4ed8;
    background: #dbeafe;
  }
  .badge.missing-parent {
    color: #92400e;
    background: #ffedd5;
  }
  .node h3 {
    margin: 9px 0 1px;
    font-size: 13px;
    letter-spacing: -0.01em;
  }
  .entity {
    margin: 0;
    color: #64748b;
    font-size: 12px;
  }
  .program {
    margin: 5px 0 0;
    color: #475569;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 12px;
  }
  .facts {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 3px;
    margin-top: 9px;
    padding: 6px;
    border-radius: 7px;
    background: #f8fafc;
  }
  .facts div {
    text-align: center;
  }
  .facts strong,
  .facts span {
    display: block;
  }
  .facts strong {
    font-size: 12px;
  }
  .facts span {
    margin-top: 1px;
    color: #94a3b8;
    font-size: 12px;
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }
  .bad {
    color: #b91c1c;
  }
  .warn {
    color: #b45309;
  }
  .division,
  .validated {
    margin: 7px 0 0;
    color: #94a3b8;
    font-size: 12px;
  }
  .validated {
    margin-top: 2px;
  }
  .deps {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
    margin-top: 7px;
  }
  .dep {
    padding: 2px 5px;
    border: 1px solid #e2e8f0;
    border-radius: 4px;
    color: #475569;
    background: #fff;
    font-size: 12px;
  }
  .check-chip {
    display: flex;
    justify-content: space-between;
    gap: 5px;
    margin-top: 6px;
    padding: 3px 5px;
    border-radius: 4px;
    color: #64748b;
    background: #f1f5f9;
    font-size: 12px;
  }
  .check-chip span:first-child {
    font-weight: 750;
  }
  .check-chip.passed {
    color: #047857;
    background: #ecfdf5;
  }
  .check-chip.failed {
    color: #991b1b;
    background: #fef2f2;
  }
  .check-chip.warned,
  .check-chip.missing-parent {
    color: #92400e;
    background: #fffbeb;
  }
  .gate {
    margin: 7px 0 0;
    color: #94a3b8;
    font-size: 12px;
    font-style: italic;
  }
  .node-actions {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: auto;
    padding-top: 9px;
  }
  .open {
    width: 100%;
    padding: 6px;
    border: 1px solid #bfdbfe;
    border-radius: 6px;
    color: #1d4ed8;
    background: #eff6ff;
    font-size: 12px;
    font-weight: 650;
  }
  .open:hover:not(:disabled) {
    border-color: #60a5fa;
    background: #dbeafe;
  }
  .remove {
    padding: 4px;
    border: 0;
    color: #94a3b8;
    background: transparent;
    font-size: 12px;
    text-decoration: underline;
  }
  .remove:hover:not(:disabled) {
    color: #b91c1c;
  }
  .confirm {
    padding: 5px;
    border: 1px solid #fecaca;
    border-radius: 6px;
    background: #fef2f2;
  }
  .confirm span {
    display: block;
    color: #991b1b;
    font-size: 12px;
    line-height: 1.35;
  }
  .confirm div {
    display: flex;
    gap: 4px;
    margin-top: 4px;
  }
  .danger,
  .ghost {
    flex: 1;
    padding: 4px;
    border-radius: 5px;
    font-size: 12px;
    font-weight: 700;
  }
  .danger {
    border: 1px solid #dc2626;
    color: #fff;
    background: #dc2626;
  }
  .ghost {
    border: 1px solid #dce4ef;
    color: #475569;
    background: #fff;
  }
  .arrow {
    align-self: center;
    flex: 0 0 auto;
    color: #cbd5e1;
    font-size: 15px;
  }
  .checks {
    margin-top: 14px;
    padding-top: 14px;
    border-top: 1px solid #eaf0f7;
  }
  .checks.stale .report-list {
    opacity: 0.72;
  }
  .checks-head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 8px;
  }
  .checks-head h3 {
    margin: 0;
    font-size: 13px;
  }
  .checks-head p {
    margin: 2px 0 0;
    color: #94a3b8;
    font-size: 12px;
  }
  .report-list {
    display: grid;
    gap: 6px;
  }
  .report {
    padding: 9px 10px;
    border: 1px solid #e2e8f0;
    border-left: 3px solid #cbd5e1;
    border-radius: 7px;
    background: #fbfdff;
  }
  .report.passed {
    border-left-color: #059669;
  }
  .report.failed {
    border-left-color: #dc2626;
    background: #fffafa;
  }
  .report.warned,
  .report.missing-parent {
    border-left-color: #d97706;
    background: #fffdf7;
  }
  .report.pending {
    border-left-color: #3b82f6;
  }
  .report-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .route {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
    font-size: 12px;
  }
  .route-arrow {
    color: #94a3b8;
  }
  .keys {
    margin: 4px 0 0;
    color: #64748b;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 12px;
  }
  .message {
    margin: 4px 0 0;
    color: #475569;
    font-size: 12px;
    line-height: 1.4;
  }
  .report-counts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 5px;
    color: #94a3b8;
    font-size: 12px;
  }
  .issues {
    margin: 6px 0 0;
    padding: 0;
    list-style: none;
  }
  .issues li {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    padding: 3px 0;
    border-top: 1px solid #f1f5f9;
    color: #64748b;
    font-size: 12px;
  }
  .where {
    min-width: 44px;
    color: #991b1b;
    font-weight: 700;
  }
  .field {
    color: #3730a3;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  }
  .text {
    flex: 1;
    min-width: 200px;
  }
  .more,
  .not-checked {
    margin: 6px 0 0;
    color: #94a3b8;
    font-size: 12px;
  }
  .empty {
    margin-top: 12px;
    padding: 24px;
    border: 1px dashed #cbd5e1;
    border-radius: 9px;
    color: #64748b;
    background: #fbfdff;
    text-align: center;
  }
  .empty strong {
    display: block;
    margin-bottom: 3px;
    color: #172033;
    font-size: 12px;
  }
  .empty p {
    margin: 0;
    font-size: 12px;
  }
  @media (max-width: 900px) {
    .canvas {
      flex-direction: column;
    }
    .node {
      flex-basis: auto;
    }
    .arrow {
      align-self: center;
      transform: rotate(90deg);
    }
  }
</style>
