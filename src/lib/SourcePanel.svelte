<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";

  import type {
    ProjectSnapshot,
    SourceFinding,
    SourceLinkResult,
    SourcePage,
    SourceProfile,
    SourceStatus,
    TargetRun,
    TargetSummary,
  } from "$lib/workbench-types";

  type Props = {
    run: TargetRun;
    target?: TargetSummary;
    status: SourceStatus | null;
    onclose: () => void;
    onproject: (project: ProjectSnapshot) => void;
    onnotice: (message: string) => void;
    mode?: "modal" | "page";
  };

  let { run, target, status, onclose, onproject, onnotice, mode = "modal" }: Props = $props();

  const PAGE_SIZE = 50;

  let profile = $state<SourceProfile | null>(null);
  let page = $state<SourcePage | null>(null);
  let tab = $state<"findings" | "columns" | "preview">("findings");
  let busy = $state(false);
  let pageBusy = $state(false);
  let error = $state("");
  let offset = $state(0);

  let hasSource = $derived(Boolean(run.source));
  let findings = $derived<SourceFinding[]>(profile?.table.findings ?? []);
  let columns = $derived(profile?.table.columns ?? []);
  let currentPage = $derived(Math.floor(offset / PAGE_SIZE) + 1);
  let totalPages = $derived(
    page ? Math.max(1, Math.ceil(page.total_rows / PAGE_SIZE)) : 1,
  );
  let canPrevious = $derived(offset > 0);
  let canNext = $derived(Boolean(page && offset + page.rows.length < page.total_rows));

  onMount(() => {
    if (hasSource) {
      void loadProfile();
    }
  });

  async function loadProfile() {
    busy = true;
    error = "";
    try {
      profile = await invoke<SourceProfile>("source_profile", { targetRunId: run.id });
      tab = profile.table.findings.length > 0 ? "findings" : "columns";
      await loadPage(0);
    } catch (reason) {
      if (!status || status.state === "ok") {
        error = String(reason);
      }
    } finally {
      busy = false;
    }
  }

  async function loadPage(nextOffset: number) {
    pageBusy = true;
    error = "";
    try {
      page = await invoke<SourcePage>("source_page", {
        targetRunId: run.id,
        offset: nextOffset,
        limit: PAGE_SIZE,
      });
      offset = nextOffset;
    } catch (reason) {
      error = String(reason);
    } finally {
      pageBusy = false;
    }
  }

  async function chooseSource(): Promise<string | null> {
    const selected = await open({
      multiple: false,
      title: "Choose a CSV or XLSX source",
      filters: [
        { name: "Source files", extensions: ["csv", "xlsx", "xlsm"] },
        { name: "CSV", extensions: ["csv"] },
        { name: "Excel", extensions: ["xlsx", "xlsm"] },
      ],
    });
    return typeof selected === "string" ? selected : null;
  }

  async function linkSource() {
    const selected = await chooseSource();
    if (!selected) return;
    busy = true;
    error = "";
    try {
      const result = await invoke<SourceLinkResult>("source_link", {
        targetRunId: run.id,
        path: selected,
      });
      profile = result.profile;
      tab = profile.table.findings.length > 0 ? "findings" : "columns";
      offset = 0;
      page = null;
      onproject(result.project);
      onnotice("Source linked and profiled.");
      await loadPage(0);
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = false;
    }
  }

  async function removeSource() {
    if (!window.confirm("Remove the source from this target run? The original file is not deleted.")) {
      return;
    }
    busy = true;
    error = "";
    try {
      const project = await invoke<ProjectSnapshot>("source_unlink", {
        targetRunId: run.id,
      });
      onproject(project);
      onnotice("Source removed.");
      onclose();
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = false;
    }
  }

  function formatValue(value: string | number | boolean | null): string {
    if (value === null) return "";
    if (typeof value === "boolean") return value ? "true" : "false";
    return String(value);
  }

  function whitespaceMarkers(count: number): string {
    return count > 8 ? `${"␣".repeat(8)}…` : "␣".repeat(count);
  }

  function displayValue(value: string | number | boolean | null): string {
    const text = formatValue(value);
    if (!text || text === text.trim()) return text;
    if (!text.trim()) return whitespaceMarkers(text.length);
    const leading = text.length - text.trimStart().length;
    const trailing = text.length - text.trimEnd().length;
    return `${whitespaceMarkers(leading)}${text.trim()}${whitespaceMarkers(trailing)}`;
  }

  function sampleText(column: { samples: string[] }): string {
    if (column.samples.length === 0) return "—";
    return column.samples.map(displayValue).join(" · ");
  }

  function formatBytes(bytes: number | null | undefined): string {
    if (!bytes) return "—";
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  function formatTimestamp(seconds: number | null | undefined): string {
    if (!seconds) return "—";
    return new Date(seconds * 1000).toLocaleString(undefined, {
      year: "numeric",
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function shortHash(hash: string | null | undefined): string {
    if (!hash) return "—";
    return `${hash.slice(0, 12)}…`;
  }

  function formatLength(column: { min_length: number; max_length: number }): string {
    if (!column.max_length) return "—";
    if (column.min_length === column.max_length) return String(column.max_length);
    return `${column.min_length}–${column.max_length}`;
  }

  function patternText(column: { patterns: { pattern: string; count: number }[] }): string {
    if (column.patterns.length === 0) return "—";
    return column.patterns
      .slice(0, 2)
      .map((pattern) => `${pattern.pattern} ×${pattern.count}`)
      .join(" · ");
  }

  function sourceTypeLabel(): string {
    const source = profile?.source ?? run.source;
    if (!source) return "—";
    const type = source.source_type?.toUpperCase() ?? "SOURCE";
    const detail = source.delimiter
      ? ` · ${source.delimiter === "\t" ? "tab" : source.delimiter}`
      : source.sheet
        ? ` · ${source.sheet}`
        : "";
    return `${type}${detail}`;
  }

  function severityLabel(finding: SourceFinding): string {
    if (finding.severity === "warn") return "Check";
    if (finding.severity === "error") return "Error";
    return "Note";
  }
</script>

<div class={mode === "page" ? "page-shell" : "overlay"}>
  {#if mode === "modal"}
    <button class="scrim" aria-label="Close source panel" onclick={onclose}></button>
  {/if}

  <div
    class={mode === "page" ? "panel page" : "panel"}
    role={mode === "page" ? "region" : "dialog"}
    aria-modal={mode === "modal" ? "true" : undefined}
    aria-label={`Source for ${run.label}`}
  >
    <header class="panel-head">
      <div>
        <p class="eyebrow">TARGET SOURCE</p>
        <h2>{run.label}</h2>
        <p class="sub">
          {target?.entity ?? run.target_id} · {target?.mi_program ?? "—"} / {target?.transaction ?? "—"}
          {#if target}<span class="dot">·</span>{target.field_count} fields{/if}
        </p>
      </div>
      <div class="head-actions">
        {#if run.source}
          <button class="secondary" onclick={linkSource} disabled={busy}>Relink</button>
          <button class="ghost danger" onclick={removeSource} disabled={busy}>Remove</button>
        {:else}
          <button class="primary" onclick={linkSource} disabled={busy}>Add source</button>
        {/if}
        <button
          class="close"
          class:back={mode === "page"}
          aria-label={mode === "page" ? "Back to project" : "Close"}
          onclick={onclose}
        >{mode === "page" ? "← Project" : "×"}</button>
      </div>
    </header>

    <div class="source-strip">
      {#if profile?.source ?? run.source}
        {@const source = profile?.source ?? run.source!}
        <div class="strip-path">
          <span>Source</span>
          <strong title={source.path}>{source.path}</strong>
        </div>
        <div><span>SHA-256</span><code title={source.sha256}>{shortHash(source.sha256)}</code></div>
        <div><span>Type</span><strong>{sourceTypeLabel()}</strong></div>
        <div><span>Size</span><strong>{formatBytes(source.size_bytes)}</strong></div>
        <div><span>Modified</span><strong>{formatTimestamp(source.modified_at)}</strong></div>
      {:else}
        <div class="strip-path">
          <span>Source</span>
          <strong>No source linked yet</strong>
        </div>
      {/if}
    </div>

    {#if status && status.state !== "ok"}
      <div class="banner warn">
        <strong>{status.state === "missing" ? "Source missing" : status.state === "stale" ? "Source changed" : "Source unreadable"}</strong>
        <span>{status.message}</span>
        {#if hasSource}
          <button class="text-button" onclick={linkSource} disabled={busy}>Relink source</button>
        {/if}
      </div>
    {/if}
    {#if error && (!status || status.state === "ok")}
      <div class="banner error">
        <strong>Source problem</strong>
        <span>{error}</span>
        {#if hasSource}
          <button class="text-button" onclick={linkSource} disabled={busy}>Relink source</button>
        {/if}
      </div>
    {/if}

    {#if !hasSource}
      <div class="empty">
        <strong>Add the raw source for this target.</strong>
        <p>CSV and XLSX are read as text, with <code>src_row</code> assigned from the original data row. The file stays where it is; the project keeps its path and SHA-256.</p>
        <button class="primary" onclick={linkSource} disabled={busy}>Choose CSV or XLSX</button>
      </div>
    {:else if !profile}
      {#if status && status.state !== "ok"}
        <div class="empty">
          <strong>Relink to continue.</strong>
          <p>The cached table is not shown because the source hash no longer matches the project. The original file is never modified or copied over.</p>
          <button class="primary" onclick={linkSource} disabled={busy}>Relink source</button>
        </div>
      {:else}
        <div class="loading">
          {#if busy}<span class="spinner"></span>Reading and profiling the source…{:else}No profile is available.{/if}
        </div>
      {/if}
    {:else}
      <div class="summary">
        <div><strong>{profile.table.rows.toLocaleString()}</strong><span>rows loaded</span></div>
        <div><strong>{profile.table.raw_rows.toLocaleString()}</strong><span>raw data rows</span><small>{profile.table.empty_rows} empty skipped</small></div>
        <div><strong>{profile.table.column_count}</strong><span>columns</span><small>{profile.table.empty_columns} empty</small></div>
        <div><strong>{profile.table.total_missing.toLocaleString()}</strong><span>missing values</span></div>
        <div><strong>{profile.table.columns_with_whitespace}</strong><span>whitespace cols</span></div>
        <div><strong>{profile.table.columns_with_case_collisions}</strong><span>case collisions</span></div>
      </div>

      <nav class="tabs" aria-label="Source views">
        <button class:active={tab === "findings"} onclick={() => (tab = "findings")}>
          Findings <span>{findings.length}</span>
        </button>
        <button class:active={tab === "columns"} onclick={() => (tab = "columns")}>
          Columns <span>{columns.length}</span>
        </button>
        <button class:active={tab === "preview"} onclick={() => (tab = "preview")}>
          Preview <span>{profile.table.rows.toLocaleString()}</span>
        </button>
      </nav>

      <div class="panel-body" class:preview={tab === "preview"}>
        {#if tab === "findings"}
          {#if findings.length === 0}
            <div class="empty compact">
              <strong>No notable source findings.</strong>
              <p>The raw values passed the initial checks: no blanks, whitespace, case collisions, or duplicate candidates.</p>
            </div>
          {:else}
            <div class="finding-list">
              {#each findings as finding}
                <article class="finding {finding.severity}">
                  <span class="severity">{severityLabel(finding)}</span>
                  <div class="finding-copy">
                    <strong>{finding.column ?? "Source"}</strong>
                    <p>{finding.message}</p>
                  </div>
                  <span class="finding-count">{finding.count.toLocaleString()}</span>
                </article>
              {/each}
            </div>
          {/if}
        {:else if tab === "columns"}
          <div class="table-wrap">
            <table class="columns">
              <thead>
                <tr>
                  <th>Column</th>
                  <th class="num">Missing</th>
                  <th class="num">Distinct</th>
                  <th class="num">Repeated</th>
                  <th class="num">Whitespace</th>
                  <th class="num">Case</th>
                  <th class="num">Length</th>
                  <th>Patterns</th>
                  <th>Samples</th>
                </tr>
              </thead>
              <tbody>
                {#each columns as column}
                  <tr>
                    <td class="name">{column.name}</td>
                    <td class="num" class:flag={column.missing > 0}>
                      {column.missing.toLocaleString()}
                      <small>{column.missing_pct.toFixed(1)}%</small>
                    </td>
                    <td class="num">{column.distinct.toLocaleString()}</td>
                    <td class="num" class:flag={column.repeated_values > 0}>
                      {column.repeated_values.toLocaleString()}
                      <small>{column.duplicate_rows} rows</small>
                    </td>
                    <td class="num" class:flag={column.whitespace > 0}>{column.whitespace}</td>
                    <td class="num" class:flag={column.case_collisions > 0}>{column.case_collisions}</td>
                    <td class="num">{formatLength(column)}</td>
                    <td><code class="pattern">{patternText(column)}</code></td>
                    <td class="samples" title={sampleText(column)}>{sampleText(column)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {:else}
          <div class="preview-head">
            <span>
              {#if page && page.total_rows === 0}
                No data rows
              {:else if page}
                Rows {offset + 1}–{Math.min(offset + page.rows.length, page.total_rows)} of {page.total_rows.toLocaleString()}
              {:else}
                No preview loaded
              {/if}
            </span>
            <div class="pager">
              <button class="secondary" disabled={!canPrevious || pageBusy} onclick={() => loadPage(Math.max(0, offset - PAGE_SIZE))}>Previous</button>
              <span>Page {currentPage} of {totalPages}</span>
              <button class="secondary" disabled={!canNext || pageBusy} onclick={() => loadPage(offset + PAGE_SIZE)}>Next</button>
            </div>
          </div>
          {#if pageBusy}
            <div class="loading small"><span class="spinner"></span>Loading page…</div>
          {:else if page}
            <div class="table-wrap preview">
              <table>
                <thead>
                  <tr>
                    {#each page.columns as column}
                      <th class:src={column.name === "src_row"}>{column.name}</th>
                    {/each}
                  </tr>
                </thead>
                <tbody>
                  {#each page.rows as row}
                    <tr>
                      {#each row as value, index}
                        <td class:src={page.columns[index]?.name === "src_row"}>{displayValue(value)}</td>
                      {/each}
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
            <p class="footnote">Only this page crosses the webview. <code>src_row</code> is carried through cleaning, mapping, validation, and export.</p>
          {/if}
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: grid;
    place-items: center;
    padding: 16px;
  }
  .scrim {
    position: absolute;
    inset: 0;
    border: 0;
    background: rgba(15, 23, 42, 0.42);
    cursor: default;
  }
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(1180px, calc(100vw - 32px));
    height: calc(100vh - 32px);
    max-height: 860px;
    overflow: hidden;
    border: 1px solid #dce4ef;
    border-radius: 16px;
    background: #fff;
    box-shadow: 0 24px 70px rgba(15, 23, 42, 0.28);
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
  .panel-head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 18px;
    padding: 14px 20px 10px;
    border-bottom: 1px solid #e2e8f0;
  }
  .panel-head > div:first-child {
    min-width: 0;
  }
  .eyebrow {
    margin: 0 0 3px;
    color: #2563eb;
    font-size: 12px;
    font-weight: 850;
    letter-spacing: 0.13em;
    text-transform: uppercase;
  }
  h2 {
    margin: 0 0 2px;
    font-size: 21px;
    letter-spacing: -0.025em;
  }
  .sub {
    margin: 0;
    color: #64748b;
    font-size: 12px;
  }
  .dot {
    margin: 0 5px;
    color: #cbd5e1;
  }
  .head-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
  }
  .primary,
  .secondary,
  .ghost {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 8px;
    padding: 7px 11px;
    font-size: 12px;
    font-weight: 650;
    line-height: 1;
    white-space: nowrap;
  }
  .primary {
    border: 1px solid #2563eb;
    color: #fff;
    background: #2563eb;
  }
  .primary:hover:not(:disabled) {
    background: #1d4ed8;
  }
  .secondary {
    border: 1px solid #dce4ef;
    color: #334155;
    background: #fff;
  }
  .secondary:hover:not(:disabled) {
    border-color: #94a3b8;
  }
  .ghost {
    border: 1px solid transparent;
    color: #64748b;
    background: transparent;
  }
  .ghost:hover:not(:disabled) {
    color: #172033;
    background: #f1f5f9;
  }
  .danger {
    color: #b91c1c;
  }
  .danger:hover:not(:disabled) {
    color: #991b1b;
    background: #fef2f2;
  }
  button:disabled {
    cursor: default;
    opacity: 0.55;
  }
  .close {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    margin-left: 2px;
    border: 0;
    border-radius: 8px;
    color: #64748b;
    background: transparent;
    font-size: 19px;
    line-height: 1;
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
  .close:hover {
    color: #172033;
    background: #f1f5f9;
  }
  .source-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 20px;
    padding: 8px 20px;
    border-bottom: 1px solid #eef2f7;
    background: #fbfdff;
  }
  .source-strip > div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .source-strip span {
    color: #94a3b8;
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .source-strip strong,
  .source-strip code {
    color: #334155;
    font-size: 12px;
    font-weight: 600;
  }
  .source-strip code {
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 12px;
  }
  .strip-path {
    flex: 1 1 300px;
  }
  .strip-path strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .banner {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 8px;
    margin: 10px 20px 0;
    padding: 9px 11px;
    border-radius: 8px;
    font-size: 12px;
    line-height: 1.45;
  }
  .banner.warn {
    border: 1px solid #fde68a;
    color: #92400e;
    background: #fffbeb;
  }
  .banner.error {
    border: 1px solid #fecaca;
    color: #991b1b;
    background: #fef2f2;
  }
  .banner span {
    white-space: pre-wrap;
  }
  .text-button {
    padding: 0;
    border: 0;
    color: #1d4ed8;
    background: transparent;
    font-size: 12px;
    font-weight: 700;
    text-decoration: underline;
  }
  .empty {
    margin: 24px 20px;
    padding: 34px;
    border: 1px dashed #cbd5e1;
    border-radius: 12px;
    color: #64748b;
    background: #fbfdff;
    text-align: center;
  }
  .empty.compact {
    margin: 4px 0;
    padding: 26px;
  }
  .empty strong {
    display: block;
    margin-bottom: 5px;
    color: #172033;
    font-size: 13px;
  }
  .empty p {
    max-width: 540px;
    margin: 0 auto 14px;
    font-size: 12px;
    line-height: 1.6;
  }
  .empty code {
    color: #3730a3;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 12px;
  }
  .loading {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 60px 20px;
    color: #64748b;
    font-size: 12px;
  }
  .loading.small {
    padding: 20px;
  }
  .spinner {
    width: 14px;
    height: 14px;
    border: 2px solid #dbeafe;
    border-top-color: #2563eb;
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .summary {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 8px;
    padding: 12px 20px;
  }
  .summary > div {
    min-width: 0;
    padding: 8px 10px;
    border: 1px solid #e2e8f0;
    border-radius: 9px;
    background: #fff;
  }
  .summary strong,
  .summary span,
  .summary small {
    display: block;
  }
  .summary strong {
    font-size: 17px;
    letter-spacing: -0.025em;
  }
  .summary span {
    margin-top: 1px;
    color: #64748b;
    font-size: 12px;
    font-weight: 650;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .summary small {
    margin-top: 2px;
    color: #94a3b8;
    font-size: 12px;
  }
  .tabs {
    display: flex;
    gap: 2px;
    padding: 0 20px;
    border-bottom: 1px solid #e2e8f0;
  }
  .tabs button {
    padding: 9px 11px;
    border: 0;
    border-bottom: 2px solid transparent;
    color: #64748b;
    background: transparent;
    font-size: 12px;
    font-weight: 700;
  }
  .tabs button:hover {
    color: #172033;
  }
  .tabs button.active {
    border-bottom-color: #2563eb;
    color: #1d4ed8;
  }
  .tabs span {
    margin-left: 4px;
    padding: 1px 5px;
    border-radius: 999px;
    color: #64748b;
    background: #f1f5f9;
    font-size: 12px;
  }
  .panel-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 14px 20px 22px;
  }
  .panel-body.preview {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .finding-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .finding {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 9px 11px;
    border: 1px solid #e2e8f0;
    border-left: 3px solid #cbd5e1;
    border-radius: 8px;
    background: #fff;
  }
  .finding.warn {
    border-left-color: #f59e0b;
    background: #fffdf7;
  }
  .finding.error {
    border-left-color: #ef4444;
    background: #fffafa;
  }
  .severity {
    flex: 0 0 auto;
    margin-top: 1px;
    padding: 2px 6px;
    border-radius: 999px;
    color: #92400e;
    background: #fef3c7;
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .finding.error .severity {
    color: #991b1b;
    background: #fee2e2;
  }
  .finding-copy {
    min-width: 0;
    flex: 1;
  }
  .finding-copy strong {
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 12px;
  }
  .finding-copy p {
    margin: 2px 0 0;
    color: #64748b;
    font-size: 12px;
    line-height: 1.5;
  }
  .finding-count {
    color: #94a3b8;
    font-size: 12px;
  }
  .table-wrap {
    overflow: auto;
    border: 1px solid #e2e8f0;
    border-radius: 9px;
    background: #fff;
  }
  .table-wrap.preview {
    flex: 1;
    min-height: 0;
    max-height: none;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }
  th {
    position: sticky;
    top: 0;
    z-index: 1;
    padding: 7px 8px;
    border-bottom: 1px solid #e2e8f0;
    color: #475569;
    background: #f8fafc;
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.05em;
    text-align: left;
    text-transform: uppercase;
    white-space: nowrap;
  }
  td {
    padding: 6px 8px;
    border-top: 1px solid #eef2f7;
    color: #334155;
    vertical-align: top;
    white-space: nowrap;
  }
  tbody tr:hover td {
    background: #fbfdff;
  }
  th.num,
  td.num {
    text-align: right;
  }
  td.num small {
    display: block;
    color: #94a3b8;
    font-size: 12px;
  }
  td.flag {
    color: #b45309;
    font-weight: 700;
  }
  td.name {
    color: #172033;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-weight: 650;
  }
  .pattern {
    color: #3730a3;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 12px;
  }
  .samples {
    max-width: 240px;
    overflow: hidden;
    color: #64748b;
    text-overflow: ellipsis;
  }
  .preview-head {
    position: sticky;
    top: 0;
    z-index: 2;
    flex: 0 0 auto;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 12px;
    margin-bottom: 8px;
    padding: 4px 0;
    color: #64748b;
    background: #fff;
    font-size: 12px;
  }
  .panel-body.preview .preview-head {
    position: static;
  }
  .pager {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
  }
  .pager button {
    padding: 5px 9px;
    font-size: 12px;
  }
  .table-wrap.preview td {
    white-space: pre;
  }
  th.src,
  td.src {
    color: #1d4ed8;
    background: #f8fbff;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-weight: 700;
  }
  tbody tr:hover td.src {
    background: #eef5ff;
  }
  .footnote {
    flex: 0 0 auto;
    margin: 8px 0 0;
    color: #94a3b8;
    font-size: 12px;
  }
  .footnote code {
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  }
  @media (max-width: 900px) {
    .summary {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
    .panel {
      height: calc(100vh - 16px);
      width: calc(100vw - 16px);
    }
  }
</style>
