<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";

  type ColumnInfo = { name: string; dtype: string };
  type Issue = {
    severity: string;
    kind: string;
    row: number | null;
    field: string;
    message: string;
  };
  type Inspection = {
    source_path: string;
    table_path: string;
    row_count: number;
    columns: ColumnInfo[];
    issues: Issue[];
    preview: Record<string, unknown>[];
    elapsed_ms: number;
  };

  let inspection = $state<Inspection | null>(null);
  let busy = $state(false);
  let error = $state("");
  let activeView = $state<"preview" | "issues">("preview");

  async function run(command: "inspect_csv" | "inspect_sample", path?: string) {
    busy = true;
    error = "";
    try {
      inspection = await invoke<Inspection>(command, path ? { path } : {});
      activeView = "preview";
    } catch (reason) {
      inspection = null;
      error = String(reason);
    } finally {
      busy = false;
    }
  }

  async function chooseCsv() {
    const selected = await open({
      multiple: false,
      filters: [{ name: "CSV files", extensions: ["csv"] }],
    });
    if (typeof selected === "string") {
      await run("inspect_csv", selected);
    }
  }

  function fileName(path: string) {
    return path.split(/[\\/]/).pop() || path;
  }

  function cell(value: unknown) {
    if (value === null || value === undefined || value === "") return "—";
    return String(value);
  }
</script>

<main>
  <header class="topbar">
    <div>
      <p class="eyebrow">OPTION B · VERTICAL SLICE</p>
      <h1>M3 Data Cleanser</h1>
      <p class="subtitle">Svelte → Tauri/Rust → Python adapter → Parquet → Polars</p>
    </div>
    <div class="actions">
      <button class="secondary" onclick={() => run("inspect_sample")} disabled={busy}>
        Load sample
      </button>
      <button class="primary" onclick={chooseCsv} disabled={busy}>
        {busy ? "Inspecting…" : "Open CSV"}
      </button>
    </div>
  </header>

  <section class="pipeline" aria-label="Processing pipeline">
    <div><span>1</span> Python reads CSV</div>
    <i>→</i>
    <div><span>2</span> Canonical Parquet</div>
    <i>→</i>
    <div><span>3</span> Polars validates</div>
    <i>→</i>
    <div><span>4</span> Svelte previews</div>
  </section>

  {#if error}
    <section class="error">
      <strong>Inspection failed</strong>
      <p>{error}</p>
    </section>
  {/if}

  {#if inspection}
    <section class="summary">
      <div><span>Rows</span><strong>{inspection.row_count.toLocaleString()}</strong></div>
      <div><span>Columns</span><strong>{inspection.columns.length}</strong></div>
      <div class="bad"><span>Issues</span><strong>{inspection.issues.length}</strong></div>
      <div><span>Rust inspection</span><strong>{inspection.elapsed_ms} ms</strong></div>
    </section>

    <section class="file-strip">
      <div><span>Source</span><code>{fileName(inspection.source_path)}</code></div>
      <div><span>Parquet</span><code>{fileName(inspection.table_path)}</code></div>
    </section>

    <section class="workspace">
      <div class="tabs">
        <button class:active={activeView === "preview"} onclick={() => (activeView = "preview")}>
          Preview <span>{Math.min(inspection.row_count, 100)}</span>
        </button>
        <button class:active={activeView === "issues"} onclick={() => (activeView = "issues")}>
          Issues <span>{inspection.issues.length}</span>
        </button>
      </div>

      {#if activeView === "preview"}
        <div class="table-wrap">
          <table>
            <thead>
              <tr>
                {#each inspection.columns as column}
                  <th title={column.dtype}>{column.name}<small>{column.dtype}</small></th>
                {/each}
              </tr>
            </thead>
            <tbody>
              {#each inspection.preview as row}
                <tr>
                  {#each inspection.columns as column}
                    <td>{cell(row[column.name])}</td>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {:else}
        <div class="table-wrap">
          <table>
            <thead><tr><th>Severity</th><th>Kind</th><th>Row</th><th>Field</th><th>Message</th></tr></thead>
            <tbody>
              {#each inspection.issues as issue}
                <tr>
                  <td><span class="severity {issue.severity}">{issue.severity}</span></td>
                  <td><code>{issue.kind}</code></td>
                  <td>{issue.row ?? "—"}</td>
                  <td><code>{issue.field}</code></td>
                  <td>{issue.message}</td>
                </tr>
              {:else}
                <tr><td colspan="5" class="empty">No issues found.</td></tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </section>
  {:else}
    <section class="empty-state">
      <div class="glyph">CSV</div>
      <h2>Prove the seam</h2>
      <p>Open a CSV or load the sample. The file is converted by Python, validated by Rust, and only the first 100 rows cross into the webview.</p>
    </section>
  {/if}
</main>

<style>
  :root {
    font-family: Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    color: #172033;
    background: #f4f6fa;
    font-synthesis: none;
    text-rendering: optimizeLegibility;
  }
  * { box-sizing: border-box; }
  :global(body) { margin: 0; }
  main { max-width: 1440px; margin: 0 auto; padding: 28px 32px 48px; }
  .topbar { display: flex; align-items: center; justify-content: space-between; gap: 24px; margin-bottom: 22px; }
  .eyebrow { margin: 0 0 6px; color: #2563eb; font-size: 11px; font-weight: 750; letter-spacing: .14em; }
  h1 { margin: 0; font-size: 30px; letter-spacing: -.03em; }
  .subtitle { margin: 7px 0 0; color: #64748b; font-size: 13px; }
  .actions { display: flex; gap: 10px; }
  button { border: 0; border-radius: 9px; padding: 10px 16px; font: inherit; font-size: 13px; font-weight: 650; cursor: pointer; transition: .15s ease; }
  button:disabled { opacity: .55; cursor: wait; }
  .primary { color: white; background: #2563eb; box-shadow: 0 5px 14px #2563eb25; }
  .primary:hover:not(:disabled) { background: #1d4ed8; transform: translateY(-1px); }
  .secondary { color: #334155; background: white; border: 1px solid #dbe2ec; }
  .secondary:hover:not(:disabled) { border-color: #94a3b8; }
  .pipeline { display: flex; align-items: center; gap: 12px; padding: 13px 16px; margin-bottom: 18px; border: 1px solid #e0e6ef; border-radius: 12px; background: #fff; color: #475569; font-size: 12px; }
  .pipeline div { display: flex; align-items: center; gap: 8px; white-space: nowrap; }
  .pipeline span { display: grid; place-items: center; width: 22px; height: 22px; border-radius: 50%; color: #1d4ed8; background: #eff6ff; font-size: 10px; font-weight: 800; }
  .pipeline i { color: #cbd5e1; font-style: normal; }
  .error { margin-bottom: 18px; padding: 14px 16px; border: 1px solid #fecaca; border-radius: 10px; color: #991b1b; background: #fef2f2; font-size: 13px; }
  .error p { margin: 5px 0 0; white-space: pre-wrap; }
  .summary { display: grid; grid-template-columns: repeat(4, 1fr); gap: 12px; margin-bottom: 12px; }
  .summary > div { padding: 14px 16px; border: 1px solid #e0e6ef; border-radius: 11px; background: #fff; }
  .summary span { display: block; margin-bottom: 5px; color: #64748b; font-size: 11px; text-transform: uppercase; letter-spacing: .07em; }
  .summary strong { font-size: 23px; letter-spacing: -.02em; }
  .summary .bad strong { color: #dc2626; }
  .file-strip { display: flex; gap: 22px; margin-bottom: 16px; padding: 0 4px; color: #64748b; font-size: 11px; }
  .file-strip div { display: flex; gap: 7px; min-width: 0; }
  .file-strip code { overflow: hidden; color: #334155; text-overflow: ellipsis; white-space: nowrap; }
  .workspace { overflow: hidden; border: 1px solid #dde4ee; border-radius: 12px; background: #fff; box-shadow: 0 8px 24px #0f172a08; }
  .tabs { display: flex; gap: 4px; padding: 8px 10px 0; border-bottom: 1px solid #e5eaf1; background: #fafbfc; }
  .tabs button { display: flex; align-items: center; gap: 8px; padding: 10px 13px; border-radius: 8px 8px 0 0; color: #64748b; background: transparent; }
  .tabs button.active { color: #1d4ed8; background: #fff; box-shadow: inset 0 2px #2563eb; }
  .tabs span { min-width: 20px; padding: 1px 6px; border-radius: 999px; color: #475569; background: #eef2f7; font-size: 10px; text-align: center; }
  .table-wrap { overflow: auto; max-height: 470px; }
  table { width: 100%; border-collapse: collapse; font-size: 12px; }
  th { position: sticky; top: 0; z-index: 1; padding: 10px 12px; color: #475569; background: #f8fafc; border-bottom: 1px solid #e2e8f0; text-align: left; white-space: nowrap; }
  th small { display: block; margin-top: 2px; color: #94a3b8; font-size: 9px; font-weight: 500; }
  td { padding: 9px 12px; border-bottom: 1px solid #f1f5f9; color: #334155; white-space: nowrap; }
  tbody tr:hover td { background: #f8fbff; }
  code { font-family: "Cascadia Code", ui-monospace, SFMono-Regular, Consolas, monospace; font-size: 11px; }
  .severity { display: inline-block; padding: 2px 7px; border-radius: 999px; font-size: 10px; font-weight: 700; text-transform: uppercase; }
  .severity.error { color: #b91c1c; background: #fee2e2; }
  .severity.warn { color: #a16207; background: #fef3c7; }
  .empty { padding: 42px; color: #94a3b8; text-align: center; }
  .empty-state { display: grid; place-items: center; min-height: 350px; padding: 40px; border: 1px dashed #cbd5e1; border-radius: 14px; color: #64748b; background: #ffffff80; text-align: center; }
  .empty-state .glyph { display: grid; place-items: center; width: 62px; height: 62px; margin-bottom: 14px; border-radius: 16px; color: #2563eb; background: #eff6ff; font-size: 13px; font-weight: 800; letter-spacing: .08em; }
  .empty-state h2 { margin: 0 0 8px; color: #1e293b; font-size: 21px; }
  .empty-state p { max-width: 520px; margin: 0; font-size: 13px; line-height: 1.65; }
  @media (max-width: 820px) {
    main { padding: 20px 16px 36px; }
    .topbar { align-items: flex-start; flex-direction: column; }
    .pipeline { align-items: flex-start; flex-direction: column; }
    .pipeline i { display: none; }
    .summary { grid-template-columns: repeat(2, 1fr); }
    .file-strip { flex-direction: column; gap: 5px; }
  }
</style>
