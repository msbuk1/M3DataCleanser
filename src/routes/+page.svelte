<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { onMount } from "svelte";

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
  type M3Connection = {
    connected: boolean;
    environment: string;
    user_id: string | null;
    company: string | null;
    division: string | null;
    language: string | null;
    date_format: string | null;
    message: string;
  };
  type IonApiSummary = {
    source_file: string;
    tenant: string;
    ion_api_base: string;
    redirect_uri: string;
  };

  let inspection = $state<Inspection | null>(null);
  let busy = $state(false);
  let error = $state("");
  let activeView = $state<"preview" | "issues">("preview");

  let tenantUrl = $state("");
  let signInOpen = $state(false);
  let connectionBusy = $state(false);
  let connectionError = $state("");
  let connection = $state<M3Connection | null>(null);

  let ionapi = $state<IonApiSummary | null>(null);
  let ionAuthReady = $state(false);
  let ionBusy = $state(false);
  let ionError = $state("");
  let ionConnection = $state<M3Connection | null>(null);

  onMount(() => {
    let unlisteners: UnlistenFn[] = [];
    const listeners = [
      listen("m3-sign-in-closed", () => {
        signInOpen = false;
        connection = null;
        connectionError = "";
      }),
      listen("ionapi-auth-complete", () => {
        ionAuthReady = true;
        ionError = "";
      }),
      listen<string>("ionapi-auth-failed", (event) => {
        ionAuthReady = false;
        ionError = event.payload;
      }),
    ];
    Promise.all(listeners).then((stops) => {
      unlisteners = stops;
    }).catch((reason) => {
      ionError = String(reason);
    });
    return () => unlisteners.forEach((stop) => stop());
  });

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

  async function openM3SignIn(event: SubmitEvent) {
    event.preventDefault();
    connectionBusy = true;
    connectionError = "";
    connection = null;
    try {
      await invoke("prototype_open_m3_sign_in", { tenantUrl });
      signInOpen = true;
    } catch (reason) {
      signInOpen = false;
      connectionError = String(reason);
    } finally {
      connectionBusy = false;
    }
  }

  async function testM3Connection() {
    connectionBusy = true;
    connectionError = "";
    connection = null;
    try {
      connection = await invoke<M3Connection>("prototype_test_m3_connection");
    } catch (reason) {
      connectionError = String(reason);
    } finally {
      connectionBusy = false;
    }
  }

  async function closeM3SignIn() {
    connectionBusy = true;
    connectionError = "";
    try {
      await invoke("prototype_close_m3_sign_in");
      signInOpen = false;
      connection = null;
    } catch (reason) {
      connectionError = String(reason);
    } finally {
      connectionBusy = false;
    }
  }

  async function chooseIonapi() {
    const selected = await open({
      multiple: false,
      filters: [{ name: "ION API configuration", extensions: ["ionapi"] }],
    });
    if (typeof selected !== "string") return;
    ionBusy = true;
    ionError = "";
    ionConnection = null;
    ionAuthReady = false;
    try {
      ionapi = await invoke<IonApiSummary>("prototype_load_ionapi", { path: selected });
    } catch (reason) {
      ionapi = null;
      ionError = String(reason);
    } finally {
      ionBusy = false;
    }
  }

  async function startIonapiAuth() {
    ionBusy = true;
    ionError = "";
    ionAuthReady = false;
    ionConnection = null;
    try {
      await invoke("prototype_start_ionapi_auth");
    } catch (reason) {
      ionError = String(reason);
    } finally {
      ionBusy = false;
    }
  }

  async function testIonapiConnection() {
    ionBusy = true;
    ionError = "";
    ionConnection = null;
    try {
      ionConnection = await invoke<M3Connection>("prototype_test_ionapi_connection");
    } catch (reason) {
      ionError = String(reason);
    } finally {
      ionBusy = false;
    }
  }

  async function forgetIonapi() {
    ionBusy = true;
    ionError = "";
    try {
      await invoke("prototype_forget_ionapi");
      ionapi = null;
      ionAuthReady = false;
      ionConnection = null;
    } catch (reason) {
      ionError = String(reason);
    } finally {
      ionBusy = false;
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

  {#if import.meta.env.DEV}
    <section class="connection-prototype ionapi-prototype" aria-label="Experimental ION API connection">
      <div class="connection-copy">
        <p class="eyebrow">EXPERIMENTAL · ION API</p>
        <h2>Authorized App connection</h2>
        <p>Choose an administrator-provided <code>.ionapi</code> file, finish SSO in the opened window, then test a read-only M3 MI call with a bearer token.</p>
      </div>
      <div class="connection-controls">
        <div class="connection-actions">
          <button class="primary" onclick={chooseIonapi} disabled={ionBusy}>
            {ionapi ? "Change .ionapi file" : "Choose .ionapi file"}
          </button>
          {#if ionapi}
            <button class="secondary" onclick={startIonapiAuth} disabled={ionBusy}>
              {ionAuthReady ? "Reconnect with ION API" : "Connect with ION API"}
            </button>
            <button class="text-button" onclick={forgetIonapi} disabled={ionBusy}>Forget</button>
          {/if}
        </div>
        {#if ionapi}
          <div class="connection-result ionapi-summary">
            <div><span>File</span><code>{ionapi.source_file}</code></div>
            <div><span>Tenant</span><strong>{ionapi.tenant}</strong></div>
            <div><span>SSO</span><strong>{ionAuthReady ? "Complete" : "Required"}</strong></div>
            <div><span>ION API</span><code>{ionapi.ion_api_base}</code></div>
            <div><span>Redirect</span><code>{ionapi.redirect_uri}</code></div>
          </div>
          <div class="connection-actions">
            <button class="secondary" onclick={testIonapiConnection} disabled={!ionAuthReady || ionBusy}>
              {ionBusy ? "Testing…" : "Test ION API connection"}
            </button>
          </div>
        {/if}
        <p class="connection-note">The client secret stays in the selected file and is not stored in app state, logged, or sent to the frontend. The access token is kept in memory only. This route still needs confirmation against your tenant’s production ION API policy.</p>
      </div>
      {#if ionError}
        <div class="connection-error"><strong>ION API connection failed</strong><p>{ionError}</p></div>
      {/if}
      {#if ionConnection}
        <div class="connection-result">
          <div><span>Status</span><strong class="connected">Connected</strong></div>
          <div><span>User</span><strong>{ionConnection.user_id ?? "—"}</strong></div>
          <div><span>Company</span><strong>{ionConnection.company ?? "—"}</strong></div>
          <div><span>Division</span><strong>{ionConnection.division ?? "—"}</strong></div>
          <div><span>Environment</span><code>{ionConnection.environment}</code></div>
          <div><span>Probe</span><code>MNS150MI/GetUserData</code></div>
        </div>
      {/if}
    </section>

    <section class="connection-prototype legacy-connection" aria-label="Legacy experimental M3 connection">
      <div class="connection-copy">
        <p class="eyebrow">LEGACY EXPERIMENT · BROWSER SESSION</p>
        <h2>Browser-session fallback</h2>
        <p>Older cookie-reuse experiment. Use the ION API Authorized App connection above when an <code>.ionapi</code> registration is available.</p>
      </div>
      <div class="connection-controls">
        <form onsubmit={openM3SignIn}>
          <label for="tenant-url">Tenant URL</label>
          <div class="connection-form-row">
            <input id="tenant-url" type="url" bind:value={tenantUrl} placeholder="https://your-tenant.example" required disabled={connectionBusy} />
            <button class="primary" type="submit" disabled={connectionBusy || !tenantUrl.trim()}>
              {signInOpen ? "Reopen sign-in" : "Open M3 sign-in"}
            </button>
          </div>
        </form>
        <div class="connection-actions">
          <button class="secondary" onclick={testM3Connection} disabled={!signInOpen || connectionBusy}>
            {connectionBusy ? "Testing…" : "Test M3 connection"}
          </button>
          {#if signInOpen}
            <button class="text-button" onclick={closeM3SignIn} disabled={connectionBusy}>Disconnect</button>
          {/if}
        </div>
        <p class="connection-note">The sign-in window is incognito. Closing it discards the browser session. This is an unverified integration spike, not production ION API authentication.</p>
      </div>
      {#if connectionError}
        <div class="connection-error"><strong>Connection failed</strong><p>{connectionError}</p></div>
      {/if}
      {#if connection}
        <div class="connection-result">
          <div><span>Status</span><strong class="connected">Connected</strong></div>
          <div><span>User</span><strong>{connection.user_id ?? "—"}</strong></div>
          <div><span>Company</span><strong>{connection.company ?? "—"}</strong></div>
          <div><span>Division</span><strong>{connection.division ?? "—"}</strong></div>
          <div><span>Environment</span><code>{connection.environment}</code></div>
          <div><span>Probe</span><code>MNS150MI/GetUserData</code></div>
        </div>
      {/if}
    </section>
  {/if}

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
  .connection-prototype { display: grid; grid-template-columns: minmax(240px, .8fr) minmax(420px, 1.2fr); gap: 20px 28px; margin-bottom: 18px; padding: 20px; border: 1px solid #c7d2fe; border-radius: 14px; background: linear-gradient(135deg, #eef2ff, #fff 65%); box-shadow: 0 8px 24px #4338ca0a; }
  .ionapi-prototype { border-color: #6ee7b7; background: linear-gradient(135deg, #ecfdf5, #fff 65%); box-shadow: 0 8px 24px #0478570a; }
  .legacy-connection { opacity: .82; }
  .ionapi-summary { margin-top: 12px; }
  .connection-copy h2 { margin: 0 0 8px; color: #1e1b4b; font-size: 20px; letter-spacing: -.02em; }
  .connection-copy > p:last-child { max-width: 520px; margin: 0; color: #475569; font-size: 12px; line-height: 1.65; }
  .connection-controls label { display: block; margin-bottom: 6px; color: #334155; font-size: 11px; font-weight: 750; text-transform: uppercase; letter-spacing: .07em; }
  .connection-form-row { display: flex; gap: 8px; }
  .connection-form-row input { min-width: 0; flex: 1; border: 1px solid #cbd5e1; border-radius: 9px; padding: 10px 12px; color: #172033; background: #fff; font: inherit; font-size: 13px; }
  .connection-form-row input:focus { border-color: #6366f1; outline: 3px solid #6366f120; }
  .connection-actions { display: flex; align-items: center; gap: 12px; margin-top: 10px; }
  .text-button { padding: 6px 0; color: #64748b; background: transparent; }
  .text-button:hover:not(:disabled) { color: #dc2626; }
  .connection-note { margin: 10px 0 0; color: #64748b; font-size: 11px; line-height: 1.55; }
  .connection-error { grid-column: 1 / -1; padding: 12px 14px; border: 1px solid #fecaca; border-radius: 10px; color: #991b1b; background: #fef2f2; font-size: 12px; }
  .connection-error p { margin: 4px 0 0; white-space: pre-wrap; }
  .connection-result { grid-column: 1 / -1; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; }
  .connection-result > div { min-width: 0; padding: 10px 12px; border: 1px solid #e0e7ff; border-radius: 9px; background: #ffffffc9; }
  .connection-result span { display: block; margin-bottom: 4px; color: #64748b; font-size: 9px; font-weight: 750; text-transform: uppercase; letter-spacing: .08em; }
  .connection-result strong { color: #312e81; font-size: 13px; }
  .connection-result strong.connected { color: #047857; }
  .connection-result code { display: block; overflow: hidden; color: #3730a3; text-overflow: ellipsis; white-space: nowrap; }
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
    .connection-prototype { grid-template-columns: 1fr; }
    .connection-result { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    .pipeline { align-items: flex-start; flex-direction: column; }
    .pipeline i { display: none; }
    .summary { grid-template-columns: repeat(2, 1fr); }
    .file-strip { flex-direction: column; gap: 5px; }
  }
</style>
