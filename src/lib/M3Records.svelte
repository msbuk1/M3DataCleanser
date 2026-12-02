<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";

  import type {
    IonConnectionStatus,
    ProjectSnapshot,
    ReadContractSet,
    ReadDeclarationView,
    ReadPage,
    TargetSummary,
  } from "$lib/workbench-types";

  type Props = {
    targets: TargetSummary[];
    project: ProjectSnapshot | null;
    onsettings: () => void;
  };

  let { targets, project, onsettings }: Props = $props();

  let targetId = $state("");
  let readId = $state("");
  let values = $state<Record<string, string>>({});
  let division = $state("");
  let divisionTouched = $state(false);
  let pageSize = $state(50);
  let page = $state(1);
  let startAfter = $state<Record<string, string> | null>(null);
  let catalogue = $state<ReadContractSet | null>(null);
  let catalogueLoading = $state(false);
  let catalogueError = $state("");
  let connection = $state<IonConnectionStatus | null>(null);
  let connectionLoading = $state(true);
  let result = $state<ReadPage | null>(null);
  let loading = $state(false);
  let error = $state("");
  let catalogueRequest = 0;

  let definition = $derived<ReadDeclarationView | null>(
    catalogue?.reads.find((read) => read.id === readId) ?? null,
  );
  let scopeMismatch = $derived.by(() => {
    const binding = project?.manifest.tenant;
    const summary = connection?.summary;
    if (!binding || !summary) return false;
    return (
      binding.host.toLowerCase() !== summary.host.toLowerCase() ||
      binding.tenant.toLowerCase() !== summary.tenant.toLowerCase()
    );
  });
  let canRun = $derived(
    !!definition &&
      !!connection?.connected &&
      !loading &&
      !catalogueLoading &&
      !scopeMismatch,
  );

  $effect(() => {
    if (!targets.some((target) => target.id === targetId)) {
      targetId = targets[0]?.id ?? "";
    }
  });

  $effect(() => {
    if (!targetId) return;
    void loadCatalogue(targetId);
  });

  $effect(() => {
    void targetId;
    resetLookup();
    divisionTouched = false;
  });

  $effect(() => {
    void readId;
    resetLookup();
  });

  function resetLookup() {
    values = {};
    result = null;
    startAfter = null;
    page = 1;
    error = "";
  }

  $effect(() => {
    if (divisionTouched) return;
    const run = project?.manifest.target_runs.find((entry) => entry.target_id === targetId);
    division = run?.division ?? connection?.division ?? "";
  });

  onMount(() => {
    void loadConnection();
  });

  async function loadConnection() {
    connectionLoading = true;
    try {
      let status = await invoke<IonConnectionStatus>("ion_status");
      if (!status.loaded) {
        status = await invoke<IonConnectionStatus>("ion_restore");
      }
      connection = status;
    } catch (reason) {
      error = String(reason);
    } finally {
      connectionLoading = false;
    }
  }

  async function loadCatalogue(id: string) {
    const request = ++catalogueRequest;
    catalogueLoading = true;
    catalogueError = "";
    try {
      const next = await invoke<ReadContractSet>("read_contracts", { targetId: id });
      if (request !== catalogueRequest) return;
      catalogue = next;
      if (!next.reads.some((read) => read.id === readId)) {
        readId = next.reads[0]?.id ?? "";
      }
    } catch (reason) {
      if (request !== catalogueRequest) return;
      catalogue = null;
      catalogueError = String(reason);
    } finally {
      if (request === catalogueRequest) catalogueLoading = false;
    }
  }

  function setValue(name: string, value: string) {
    values = { ...values, [name]: value };
  }

  function setPageSize(value: number) {
    pageSize = value;
  }

  async function runLookup(reset: boolean) {
    if (!definition) return;
    if (reset) {
      startAfter = null;
      page = 1;
    }
    loading = true;
    error = "";
    try {
      const payload: Record<string, string> = {};
      for (const [name, value] of Object.entries(values)) {
        if (value.trim() !== "") payload[name] = value;
      }
      result = await invoke<ReadPage>("read_lookup", {
        targetId,
        readId: definition.id,
        values: payload,
        division: division.trim() || null,
        startAfter,
        page,
        pageSize,
      });
    } catch (reason) {
      error = String(reason);
      result = null;
      startAfter = null;
      page = 1;
    } finally {
      loading = false;
    }
  }

  async function nextPage() {
    if (!result?.has_more || !result.next_start) return;
    startAfter = result.next_start;
    page = result.page + 1;
    await runLookup(false);
  }

  function firstPage() {
    void runLookup(true);
  }

  function formatTimestamp(seconds: number | null | undefined): string {
    if (!seconds) return "—";
    return new Date(seconds * 1000).toLocaleString(undefined, {
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  }

  function criteriaLabel(criteria: Record<string, string> | null | undefined): string {
    const entries = Object.entries(criteria ?? {});
    if (entries.length === 0) return "—";
    return entries.map(([name, value]) => `${name} ${value}`).join(" · ");
  }
</script>

<section class="records">
  <div class="records-head">
    <div>
      <p class="eyebrow">M3 RECORDS</p>
      <h2>Read-only record lookup</h2>
      <p>
        Check whether a record exists before load or after EVS100. Only the declared
        <code>Get</code> and <code>Lst</code> transactions for this target can run, and
        every query is a <code>GET</code>.
      </p>
    </div>
    <div class="records-scope">
      <span>Tenant</span>
      <strong>{connection?.summary?.tenant ?? "—"}</strong>
      <span>Company</span>
      <strong>{project?.manifest.tenant?.company ?? connection?.company ?? "—"}</strong>
      <span>Read as</span>
      <strong>{connection?.user_id ?? "—"}</strong>
    </div>
  </div>

  {#if scopeMismatch}
    <div class="banner warn">
      <strong>Project and connection differ</strong>
      <span>
        The project is bound to {project?.manifest.tenant?.host} / {project?.manifest.tenant?.tenant},
        but the loaded credential is {connection?.summary?.host} / {connection?.summary?.tenant}.
        Reads will be rejected until you load the matching credential or rebind the project.
      </span>
    </div>
  {/if}

  {#if !connectionLoading && !connection?.connected}
    <div class="banner warn">
      <strong>Connect to M3 first</strong>
      <span>The tenant connection is app-level configuration. Sign in, then return here.</span>
      <button class="text-button" onclick={onsettings}>Open Settings</button>
    </div>
  {/if}

  {#if catalogueError}
    <div class="banner error"><span>{catalogueError}</span></div>
  {/if}

  <div class="records-form">
    <label>
      <span>Target</span>
      <select bind:value={targetId} aria-label="M3 records target">
        {#each targets as target}
          <option value={target.id}>{target.label}</option>
        {/each}
      </select>
    </label>
    <label>
      <span>Read</span>
      <select bind:value={readId} aria-label="Declared read transaction" disabled={!catalogue?.reads.length}>
        {#each catalogue?.reads ?? [] as read}
          <option value={read.id}>{read.label}</option>
        {/each}
      </select>
    </label>
    {#if definition}
      {#each definition.keys as key}
        <label>
          <span>{key.label}{#if key.length}<small> · {key.length}</small>{/if}</span>
          <input
            value={values[key.name] ?? ""}
            maxlength={key.length ?? undefined}
            placeholder={key.name}
            oninput={(event) => setValue(key.name, event.currentTarget.value)}
          />
        </label>
      {/each}
      {#each definition.filters as filter}
        <label>
          <span>{filter.label}{#if filter.length}<small> · {filter.length}</small>{/if}</span>
          <input
            value={values[filter.name] ?? ""}
            maxlength={filter.length ?? undefined}
            placeholder={`${filter.name} (optional filter)`}
            oninput={(event) => setValue(filter.name, event.currentTarget.value)}
          />
        </label>
      {/each}
    {/if}
    <label>
      <span>Division</span>
      <input
        maxlength="3"
        bind:value={division}
        placeholder="001"
        oninput={() => (divisionTouched = true)}
      />
    </label>
    <label>
      <span>Rows</span>
      <select value={pageSize} onchange={(event) => setPageSize(Number(event.currentTarget.value))}>
        <option value={25}>25</option>
        <option value={50}>50</option>
        <option value={100}>100</option>
      </select>
    </label>
    <button class="primary" onclick={() => runLookup(true)} disabled={!canRun}>
      {loading ? "Reading…" : "Look up"}
    </button>
  </div>

  {#if definition}
    <div class="read-line">
      <span class="read-transaction">{definition.program} / {definition.transaction}</span>
      <span class="chip" class:provisional={definition.status === "provisional"}>
        {definition.status === "provisional" ? "Provisional" : "Standard read"}
      </span>
      {#if definition.status === "provisional"}
        <span class="read-note">{definition.note}</span>
      {:else if definition.note}
        <span class="read-note">{definition.note}</span>
      {/if}
    </div>
    {#if catalogue?.note}
      <p class="catalogue-note">{catalogue.note}</p>
    {/if}
  {/if}

  {#if error}
    <div class="banner error"><span>{error}</span></div>
  {/if}

  {#if catalogueLoading}
    <div class="empty"><strong>Loading declared reads…</strong></div>
  {:else if catalogue && catalogue.reads.length === 0}
    <div class="empty">
      <strong>No read transactions are declared for this target.</strong>
      <p>Reference stays read-only; use M3 for this entity.</p>
    </div>
  {:else if result}
    <div class="result-head">
      <div>
        <strong>{result.label}</strong>
        <span>{result.program} / {result.transaction}</span>
      </div>
      <div class="result-meta">
        <span>{result.host} / {result.tenant}</span>
        <span>Company {result.company}</span>
        <span>Division {result.division ?? "—"}</span>
        <span>Scope {result.scope}</span>
        <span>Read as {result.authenticated_as ?? "—"}</span>
        <span>Criteria {criteriaLabel(result.criteria)}</span>
        <span>{formatTimestamp(result.queried_at)}</span>
        <span>Page {result.page}</span>
        <span>{result.row_count} row{result.row_count === 1 ? "" : "s"}</span>
      </div>
      <div class="result-pager">
        {#if result.has_more}
          <button class="text-button" onclick={nextPage} disabled={loading}>Next page →</button>
        {:else}
          <span class="end-note">End of results</span>
        {/if}
        {#if result.page > 1}
          <button class="text-button" onclick={firstPage} disabled={loading}>Start over</button>
        {/if}
      </div>
    </div>

    {#if result.row_count === 0}
      <div class="empty">
        <strong>No record matched.</strong>
        <p>This was a read-only existence check. Nothing was written to M3 or the project.</p>
      </div>
    {:else}
      <div class="records-table-wrap">
        <table class="records-table">
          <thead>
            <tr>
              {#each result.columns as column}
                <th>
                  <span>{column.label}</span>
                  <small>{column.name}</small>
                </th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each result.rows as row}
              <tr>
                {#each result.columns as column}
                  <td>{row[column.name] || "—"}</td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}

    <div class="result-foot">
      <span>Session-only result. No row data is written to the project or logs.</span>
    </div>
  {:else if definition}
    <div class="empty">
      <strong>Enter the declared key or filter and run a read.</strong>
      <p>
        Results stay in this session. Nothing is saved, exported, or used for automated
        reconciliation.
      </p>
    </div>
  {/if}
</section>

<style>
  .records {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
    min-width: 0;
    margin-top: 14px;
  }
  .records > * {
    min-width: 0;
  }
  .records-head {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 10px;
  }
  .records-head > div:first-child {
    min-width: 0;
  }
  .records-head h2 {
    margin: 2px 0 4px;
    font-size: 16px;
    letter-spacing: -0.01em;
  }
  .records-head p {
    max-width: 720px;
    margin: 0;
    color: #64748b;
    font-size: 12px;
    line-height: 1.6;
  }
  .records-head code {
    padding: 1px 4px;
    border-radius: 4px;
    color: #1e40af;
    background: #eff6ff;
    font-size: 12px;
  }
  .eyebrow {
    margin: 0;
    color: #2563eb;
    font-size: 12px;
    font-weight: 850;
    letter-spacing: 0.12em;
  }
  .records-scope {
    display: grid;
    justify-self: start;
    max-width: 100%;
    grid-template-columns: auto auto;
    gap: 3px 10px;
    padding: 8px 11px;
    border: 1px solid #dce4ef;
    border-radius: 9px;
    background: #fff;
    font-size: 12px;
  }
  .records-scope span {
    color: #64748b;
  }
  .records-scope strong {
    color: #172033;
    font-weight: 700;
    text-align: right;
  }
  .banner {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
    padding: 9px 11px;
    border: 1px solid #fde68a;
    border-radius: 8px;
    color: #92400e;
    background: #fffbeb;
    font-size: 12px;
    line-height: 1.5;
  }
  .banner strong {
    font-size: 12px;
  }
  .banner.error {
    border-color: #fecaca;
    color: #991b1b;
    background: #fef2f2;
  }
  .banner.error span {
    white-space: pre-wrap;
  }
  .banner.warn span {
    flex: 1 1 320px;
  }
  .records-form {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 9px 12px;
    padding: 12px;
    border: 1px solid #dce4ef;
    border-radius: 10px;
    background: #fff;
  }
  .records-form label {
    display: grid;
    gap: 4px;
    min-width: 130px;
  }
  .records-form label span {
    color: #475569;
    font-size: 12px;
    font-weight: 750;
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }
  .records-form label small {
    color: #94a3b8;
    font-weight: 600;
    text-transform: none;
  }
  .records-form select,
  .records-form input {
    padding: 7px 8px;
    border: 1px solid #dce4ef;
    border-radius: 7px;
    color: #172033;
    background: #fff;
    font: inherit;
    font-size: 12px;
  }
  .records-form select {
    min-width: 150px;
  }
  .records-form input {
    min-width: 120px;
  }
  .primary {
    padding: 8px 14px;
    border: 1px solid #1d4ed8;
    border-radius: 7px;
    color: #fff;
    background: #2563eb;
    font-size: 12px;
    font-weight: 750;
  }
  .primary:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }
  .text-button {
    padding: 0;
    border: 0;
    color: #1d4ed8;
    background: transparent;
    font-size: 12px;
    font-weight: 750;
  }
  .text-button:disabled {
    opacity: 0.5;
  }
  .read-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 10px;
    font-size: 12px;
  }
  .read-transaction {
    color: #475569;
    font-weight: 750;
  }
  .chip {
    padding: 2px 7px;
    border: 1px solid #a7f3d0;
    border-radius: 999px;
    color: #065f46;
    background: #ecfdf5;
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }
  .chip.provisional {
    border-color: #fde68a;
    color: #92400e;
    background: #fffbeb;
  }
  .read-note {
    color: #64748b;
    font-size: 12px;
  }
  .catalogue-note {
    margin: 0;
    color: #94a3b8;
    font-size: 12px;
  }
  .result-head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px 18px;
    padding: 10px 12px;
    border: 1px solid #dce4ef;
    border-radius: 9px 9px 0 0;
    background: #f8fafc;
  }
  .result-head strong {
    display: block;
    font-size: 13px;
  }
  .result-head > div > span {
    color: #64748b;
    font-size: 12px;
  }
  .result-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
    color: #64748b;
    font-size: 12px;
  }
  .result-pager {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px 12px;
  }
  .records-table-wrap {
    max-height: 360px;
    overflow: auto;
    border: 1px solid #dce4ef;
    border-top: 0;
    border-radius: 0 0 9px 9px;
    background: #fff;
  }
  .records-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }
  .records-table th {
    position: sticky;
    top: 0;
    z-index: 1;
    padding: 6px 8px;
    border-bottom: 1px solid #e2e8f0;
    color: #64748b;
    background: #f8fafc;
    font-size: 12px;
    font-weight: 800;
    text-align: left;
    white-space: nowrap;
  }
  .records-table th small {
    display: block;
    color: #94a3b8;
    font-size: 12px;
    font-weight: 600;
  }
  .records-table td {
    padding: 6px 8px;
    border-top: 1px solid #eef2f7;
    color: #334155;
    vertical-align: top;
  }
  .records-table tbody tr:hover {
    background: #f8fafc;
  }
  .result-foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    color: #64748b;
    font-size: 12px;
  }
  .end-note {
    color: #94a3b8;
    font-size: 12px;
  }
  .empty {
    padding: 24px;
    border: 1px dashed #cbd5e1;
    border-radius: 10px;
    color: #64748b;
    background: #fff;
    font-size: 12px;
    line-height: 1.5;
  }
  .empty strong {
    display: block;
    margin-bottom: 4px;
    color: #172033;
  }
  .empty p {
    margin: 0;
  }
  @media (max-width: 900px) {
    .records-head {
      grid-template-columns: minmax(0, 1fr);
    }
    .records-scope {
      justify-self: stretch;
      grid-template-columns: max-content 1fr;
    }
    .records-scope strong {
      text-align: left;
    }
  }
</style>
