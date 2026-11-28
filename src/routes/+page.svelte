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
    remembered: boolean;
  };
  type M3FieldMetadata = {
    name: string;
    data_type: string | null;
    length: string | null;
    description: string | null;
  };
  type M3ProgramSummary = {
    program_name: string;
    description: string | null;
  };
  type M3TransactionSummary = {
    transaction_name: string;
    description: string | null;
  };
  type M3TableSummary = {
    table_name: string;
    description: string | null;
  };
  type M3TableColumn = {
    name: string;
    data_type: string | null;
    length: string | null;
    decimals: string | null;
    key_count: string | null;
    description: string | null;
  };

  const MI_CATALOG: { program: string; transactions: string[] }[] = [
    { program: "CRS610MI", transactions: ["LstByNumber", "Add", "GetBasicData"] },
    { program: "CRS620MI", transactions: ["AddSupplier"] },
    { program: "MMS200MI", transactions: ["AddItmBasic", "AddItmFac", "AddItmWhs"] },
    { program: "PDS001MI", transactions: ["Add"] },
    { program: "MNS150MI", transactions: ["GetUserData"] },
    { program: "MRS001MI", transactions: ["LstAdtFieldInf"] },
  ];

  let inspection = $state<Inspection | null>(null);
  let busy = $state(false);
  let error = $state("");
  let activeView = $state<"preview" | "issues">("preview");

  let ionapi = $state<IonApiSummary | null>(null);
  let ionAuthReady = $state(false);
  let ionBusy = $state(false);
  let ionError = $state("");
  let ionConnection = $state<M3Connection | null>(null);

  let programChoice = $state("CRS610MI");
  let customProgram = $state("");
  let transactionChoice = $state("LstByNumber");
  let customTransaction = $state("");
  let metadataTransactionType = $state("O");
  let metadataFields = $state<M3FieldMetadata[]>([]);
  let metadataBusy = $state(false);
  let metadataError = $state("");
  let programs = $state<M3ProgramSummary[]>([]);
  let programBusy = $state(false);
  let programError = $state("");
  let liveTransactions = $state<{ program: string; items: M3TransactionSummary[] } | null>(null);
  let transactionBusy = $state(false);
  let transactionError = $state("");
  let programOptions = $derived(
    programs.length > 0
      ? programs.map((program) => program.program_name)
      : MI_CATALOG.map((entry) => entry.program),
  );
  let effectiveProgram = $derived(
    programChoice === "__custom__" ? customProgram.trim() : programChoice,
  );
  let effectiveTransaction = $derived(
    transactionChoice === "__custom__" ? customTransaction.trim() : transactionChoice,
  );
  let transactionSuggestions = $derived.by(() => {
    if (liveTransactions?.program === programChoice && liveTransactions.items.length > 0) {
      return liveTransactions.items.map((transaction) => transaction.transaction_name);
    }
    return MI_CATALOG.find((entry) => entry.program === programChoice)?.transactions ?? [];
  });

  let tables = $state<M3TableSummary[]>([]);
  let tableName = $state("");
  let tableColumns = $state<M3TableColumn[]>([]);
  let tableBusy = $state(false);
  let tableError = $state("");

  onMount(() => {
    let unlisteners: UnlistenFn[] = [];
    const listeners = [
      listen("ionapi-auth-complete", () => {
        ionAuthReady = true;
        ionError = "";
        void loadProgramCatalog(false);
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
    void restoreIonapi();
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

  async function restoreIonapi() {
    try {
      const restored = await invoke<IonApiSummary | null>("prototype_restore_ionapi");
      if (restored) {
        ionapi = restored;
        void loadProgramCatalog(false);
      }
    } catch (reason) {
      ionError = String(reason);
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

  function selectProgram(event: Event) {
    programChoice = (event.currentTarget as HTMLSelectElement).value;
    metadataFields = [];
    metadataError = "";
    transactionError = "";
    liveTransactions = null;
    if (programChoice === "__custom__") {
      transactionChoice = "__custom__";
      customTransaction = "";
      return;
    }
    const transactions = MI_CATALOG.find((entry) => entry.program === programChoice)?.transactions
      ?? [];
    transactionChoice = transactions[0] ?? "__custom__";
    customTransaction = "";
    void loadProgramTransactions(false);
  }

  function selectTransaction(event: Event) {
    transactionChoice = (event.currentTarget as HTMLSelectElement).value;
    metadataFields = [];
    metadataError = "";
  }

  async function loadProgramCatalog(refresh = false) {
    programBusy = true;
    programError = "";
    try {
      programs = await invoke<M3ProgramSummary[]>("prototype_program_catalog", { refresh });
      if (
        programChoice !== "__custom__"
        && !programs.some((program) => program.program_name === programChoice)
      ) {
        const preferred = programs.find(
          (program) => program.program_name.toUpperCase() === "CRS610MI",
        ) ?? programs[0];
        if (preferred) {
          programChoice = preferred.program_name;
          const known = MI_CATALOG.find((entry) => entry.program === programChoice);
          transactionChoice = known?.transactions[0] ?? "__custom__";
        }
      }
      if (programChoice !== "__custom__") {
        void loadProgramTransactions(false);
      }
    } catch (reason) {
      programError = String(reason);
    } finally {
      programBusy = false;
    }
  }

  async function loadProgramTransactions(refresh = false) {
    if (programChoice === "__custom__") return;
    transactionBusy = true;
    transactionError = "";
    const program = programChoice;
    try {
      const items = await invoke<M3TransactionSummary[]>("prototype_m3_program_transactions", {
        program,
        refresh,
      });
      if (programChoice !== program) return;
      liveTransactions = { program, items };
      if (
        items.length > 0
        && !items.some((transaction) => transaction.transaction_name === transactionChoice)
      ) {
        transactionChoice = items[0].transaction_name;
      }
    } catch (reason) {
      if (programChoice === program) {
        transactionError = String(reason);
      }
    } finally {
      transactionBusy = false;
    }
  }

  async function loadTransactionMetadata() {
    metadataBusy = true;
    metadataError = "";
    metadataFields = [];
    try {
      metadataFields = await invoke<M3FieldMetadata[]>("prototype_m3_transaction_metadata", {
        program: effectiveProgram,
        transaction: effectiveTransaction,
        transactionType: metadataTransactionType,
      });
    } catch (reason) {
      metadataError = String(reason);
    } finally {
      metadataBusy = false;
    }
  }

  async function loadTableCatalog(refresh = false) {
    tableBusy = true;
    tableError = "";
    try {
      tables = await invoke<M3TableSummary[]>("prototype_table_catalog", { refresh });
      if (!tableName.trim() || !tables.some((table) => table.table_name === tableName)) {
        tableName = tables.find((table) => table.table_name.toUpperCase() === "OCUSMA")?.table_name
          ?? tables[0]?.table_name
          ?? "";
      }
    } catch (reason) {
      tableError = String(reason);
    } finally {
      tableBusy = false;
    }
  }

  async function loadTableColumns() {
    tableBusy = true;
    tableError = "";
    tableColumns = [];
    try {
      tableColumns = await invoke<M3TableColumn[]>("prototype_table_columns", {
        tableName,
      });
    } catch (reason) {
      tableError = String(reason);
    } finally {
      tableBusy = false;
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
      metadataFields = [];
      metadataError = "";
      programChoice = "CRS610MI";
      customProgram = "";
      transactionChoice = "LstByNumber";
      customTransaction = "";
      programs = [];
      programError = "";
      liveTransactions = null;
      transactionError = "";
      tables = [];
      tableName = "";
      tableColumns = [];
      tableError = "";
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
            <div><span>SSO</span><strong>{ionAuthReady ? "Complete" : "Ready"}</strong></div>
            <div><span>Saved</span><strong>{ionapi.remembered ? "Yes" : "No"}</strong></div>
            <div><span>ION API</span><code>{ionapi.ion_api_base}</code></div>
            <div><span>Redirect</span><code>{ionapi.redirect_uri}</code></div>
          </div>
          <div class="connection-actions">
            <button class="secondary" onclick={testIonapiConnection} disabled={!ionAuthReady || ionBusy}>
              {ionBusy ? "Testing…" : "Test ION API connection"}
            </button>
          </div>
        {/if}
        <p class="connection-note">The app remembers the selected file path and a dedicated SSO browser profile. The client secret stays in the original file; the bearer token remains memory-only. <strong>Forget</strong> clears the saved path and SSO profile.</p>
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

    <section class="metadata-browser" aria-label="M3 MI transaction metadata">
      <div class="metadata-heading">
        <div>
          <p class="eyebrow">M3 METADATA</p>
          <h2>MI transaction metadata</h2>
          <p>Search for an MI program and transaction, then load its field contract from <code>MRS001MI/LstAdtFieldInf</code>. Program and transaction suggestions cover the current targets; you can type any valid MI pair.</p>
        </div>
      </div>

      {#if !ionAuthReady}
        <p class="metadata-empty">Connect with ION API first to load MI transaction metadata.</p>
      {:else}
        <div class="field-panel metadata-primary">
          <div class="metadata-form">
            <label>MI program
              <select value={programChoice} onchange={selectProgram} disabled={metadataBusy || programBusy}>
                {#each programOptions as program}<option value={program}>{program}</option>{/each}
                <option value="__custom__">Other MI program…</option>
              </select>
            </label>
            {#if programChoice === "__custom__"}
              <label>Custom program
                <input bind:value={customProgram} placeholder="e.g. OIS100MI" disabled={metadataBusy} />
              </label>
            {/if}
            <label>Transaction
              {#if programChoice === "__custom__"}
                <input bind:value={customTransaction} placeholder="e.g. LstOrderHead" disabled={metadataBusy || transactionBusy} />
              {:else}
                <select value={transactionChoice} onchange={selectTransaction} disabled={metadataBusy || transactionBusy}>
                  {#each transactionSuggestions as transaction}<option value={transaction}>{transaction}</option>{/each}
                  <option value="__custom__">Other transaction…</option>
                </select>
              {/if}
            </label>
            {#if programChoice !== "__custom__" && transactionChoice === "__custom__"}
              <label>Custom transaction
                <input bind:value={customTransaction} placeholder="e.g. LstByNumber" disabled={metadataBusy} />
              </label>
            {/if}
            <label>Field set
              <select bind:value={metadataTransactionType} disabled={metadataBusy}>
                <option value="O">Output</option>
                <option value="I">Input</option>
              </select>
            </label>
            <button class="primary" onclick={loadTransactionMetadata} disabled={metadataBusy || transactionBusy || !effectiveProgram || !effectiveTransaction}>
              {metadataBusy ? "Loading…" : "Load field metadata"}
            </button>
          </div>

          <p class="metadata-suggestions">
            {programs.length > 0
              ? `${programs.length} API/MVX programs loaded.`
              : "Using the built-in program list until the API/MVX catalog is loaded."}
            {#if ionAuthReady}
              <button class="inline-action" onclick={() => loadProgramCatalog(true)} disabled={programBusy}>
                {programBusy ? "Refreshing…" : "Refresh programs"}
              </button>
            {/if}
          </p>
          <p class="metadata-suggestions">
            {liveTransactions?.program === programChoice
              ? `${liveTransactions.items.length} transactions cached for ${programChoice}.`
              : transactionBusy
                ? "Loading transactions from MRS001MI/LstTransactions…"
                : "Using the built-in transaction list until MRS001MI/LstTransactions is loaded."}
            {#if ionAuthReady && programChoice !== "__custom__"}
              <button class="inline-action" onclick={() => loadProgramTransactions(true)} disabled={transactionBusy}>
                Refresh transactions
              </button>
            {/if}
          </p>
          {#if programError}
            <p class="program-error">{programError}</p>
          {/if}
          {#if transactionError}
            <p class="program-error">{transactionError}</p>
          {/if}

          {#if metadataError}
            <div class="connection-error"><strong>Metadata lookup failed</strong><p>{metadataError}</p></div>
          {/if}

          {#if metadataFields.length > 0}
            <div class="metadata-field-table">
              <div class="field-table-title"><strong>{metadataFields.length}</strong> fields from <code>{effectiveProgram}/{effectiveTransaction}</code> ({metadataTransactionType === "I" ? "input" : "output"})</div>
              <div class="table-wrap">
                <table>
                  <thead><tr><th>Field</th><th>Type</th><th>Length</th><th>Description</th></tr></thead>
                  <tbody>
                    {#each metadataFields as field}
                      <tr>
                        <td><code>{field.name}</code></td>
                        <td>{field.data_type ?? "—"}</td>
                        <td>{field.length ?? "—"}</td>
                        <td>{field.description ?? "—"}</td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
            </div>
          {:else}
            <p class="metadata-empty">Choose or enter a program and transaction, then load its field metadata.</p>
          {/if}
        </div>

      {/if}
    </section>

    <section class="metadata-browser table-browser" aria-label="M3 table metadata">
      <div class="metadata-heading">
        <div>
          <p class="eyebrow">M3 TABLE METADATA</p>
          <h2>Browse table structure</h2>
          <p>Only <strong>Category = MF</strong> and <strong>Component = MVX</strong> tables are cached. The table catalog is stored locally by tenant and metadata version. Columns are loaded per table from MDP and cached in their natural order for offline use.</p>
        </div>
      </div>

      {#if !ionapi}
        <p class="metadata-empty">Choose an .ionapi file first. Once a catalog has been cached, it can be browsed offline.</p>
      {:else}
        <div class="table-toolbar">
          <button class="secondary" onclick={() => loadTableCatalog(false)} disabled={tableBusy || tables.length > 0}>
            {tables.length > 0 ? "Table catalog loaded" : tableBusy ? "Loading tables…" : "Load table catalog"}
          </button>
          {#if tables.length > 0}
            <button class="text-button" onclick={() => loadTableCatalog(true)} disabled={tableBusy}>Refresh cache</button>
          {/if}
          <span class="metadata-count">{tables.length} tables</span>
        </div>

        {#if tableError}
          <div class="connection-error"><strong>Table metadata failed</strong><p>{tableError}</p></div>
        {/if}

        <div class="metadata-form table-form">
          <label>M3 table
            <input list="m3-table-options" bind:value={tableName} placeholder="OCUSMA" disabled={tableBusy || tables.length === 0} />
            <datalist id="m3-table-options">
              {#each tables as table}<option value={table.table_name}>{table.description ?? ""}</option>{/each}
            </datalist>
          </label>
          <button class="primary" onclick={loadTableColumns} disabled={tableBusy || !tableName.trim()}>
            {tableBusy ? "Loading…" : "Load table columns"}
          </button>
        </div>

        {#if tables.length === 0}
          <p class="metadata-suggestions">The table catalog loads once. Columns are downloaded only when a table is opened, then cached for offline use.</p>
        {/if}

        {#if tableColumns.length > 0}
          <div class="metadata-field-table">
            <div class="field-table-title"><strong>{tableColumns.length}</strong> columns in <code>{tableName}</code></div>
            <div class="table-wrap">
              <table>
                <thead><tr><th>Key</th><th>Column</th><th>Type</th><th>Length</th><th>Dec</th><th>Description</th></tr></thead>
                <tbody>
                  {#each tableColumns as column}
                    <tr>
                      <td>{column.key_count ?? "—"}</td>
                      <td><code>{column.name}</code></td>
                      <td>{column.data_type ?? "—"}</td>
                      <td>{column.length ?? "—"}</td>
                      <td>{column.decimals ?? "—"}</td>
                      <td>{column.description ?? "—"}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </div>
        {:else if tables.length > 0}
          <p class="metadata-empty">Choose a table and load its columns.</p>
        {/if}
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
  .ionapi-summary { margin-top: 12px; }
  .connection-copy h2 { margin: 0 0 8px; color: #1e1b4b; font-size: 20px; letter-spacing: -.02em; }
  .connection-copy > p:last-child { max-width: 520px; margin: 0; color: #475569; font-size: 12px; line-height: 1.65; }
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
  .metadata-browser { margin-bottom: 18px; padding: 20px; border: 1px solid #dbe4f0; border-radius: 14px; background: #fff; box-shadow: 0 8px 24px #0f172a08; }
  .metadata-heading { display: flex; align-items: flex-start; justify-content: space-between; gap: 20px; }
  .metadata-heading h2 { margin: 0 0 7px; color: #172033; font-size: 20px; letter-spacing: -.02em; }
  .metadata-heading p:last-child { max-width: 760px; margin: 0; color: #64748b; font-size: 12px; line-height: 1.6; }
  .metadata-count { margin-left: auto; color: #94a3b8; font-size: 11px; white-space: nowrap; }
  .metadata-primary { margin-top: 16px; }
  .metadata-suggestions { margin: 8px 0 0; color: #94a3b8; font-size: 10px; }
  .inline-action { margin-left: 8px; padding: 0; color: #2563eb; background: transparent; font-size: 10px; text-decoration: underline; }
  .program-error { margin: 4px 0 0; color: #b45309; font-size: 10px; }
  .table-toolbar { display: flex; align-items: center; gap: 12px; margin-top: 16px; }
  .field-panel { min-width: 0; padding: 14px; border: 1px solid #e2e8f0; border-radius: 10px; background: #fbfdff; }
  .metadata-form { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 9px; }
  .metadata-form label { display: flex; flex: 1 1 150px; flex-direction: column; max-width: 240px; gap: 5px; color: #475569; font-size: 10px; font-weight: 750; letter-spacing: .06em; text-transform: uppercase; }
  .metadata-form input, .metadata-form select { min-width: 0; width: 100%; border: 1px solid #cbd5e1; border-radius: 8px; padding: 9px 10px; color: #172033; background: #fff; font: inherit; font-size: 12px; letter-spacing: 0; text-transform: none; }
  .metadata-form .primary { flex: 0 0 auto; white-space: nowrap; }
  .table-form { margin-top: 10px; }
  .table-form label { flex-basis: 360px; max-width: 420px; }
  .metadata-field-table { margin-top: 12px; }
  .field-table-title { margin-bottom: 7px; color: #475569; font-size: 11px; }
  .field-table-title strong { color: #1e293b; }
  .metadata-field-table .table-wrap { max-height: 300px; border: 1px solid #e2e8f0; border-radius: 8px; }
  .metadata-field-table td { white-space: normal; }
  .metadata-empty { margin: 0; padding: 24px 12px; color: #94a3b8; font-size: 12px; text-align: center; }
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
    .metadata-heading { flex-direction: column; }
    .metadata-count { margin-left: 0; }
    .metadata-form label { flex-basis: 100%; max-width: none; }
    .metadata-form .primary { width: 100%; }
    .table-toolbar { align-items: flex-start; flex-direction: column; }
    .pipeline { align-items: flex-start; flex-direction: column; }
    .pipeline i { display: none; }
    .summary { grid-template-columns: repeat(2, 1fr); }
    .file-strip { flex-direction: column; gap: 5px; }
  }
</style>
