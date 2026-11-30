<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";

  import type {
    IonConnectionStatus,
    IonConnectionSummary,
    MetadataRefreshResult,
    MetadataStatus,
    ProjectSnapshot,
  } from "$lib/workbench-types";

  type Props = {
    project: ProjectSnapshot | null;
    onproject: (project: ProjectSnapshot) => void;
    onnotice: (message: string) => void;
    onerror: (message: string) => void;
  };

  let { project, onproject, onnotice, onerror }: Props = $props();

  let connection = $state<IonConnectionStatus | null>(null);
  let metadata = $state<MetadataStatus | null>(null);
  let company = $state("");
  let division = $state("");
  let language = $state("GB");
  let rebind = $state(false);
  let busy = $state("");
  let localError = $state("");
  let lastRefresh = $state<MetadataRefreshResult | null>(null);
  let loadedProjectId = $state("");
  let ssoPending = $state(false);
  let ssoError = $state("");

  let binding = $derived(project?.manifest.tenant ?? null);
  let targets = $derived(metadata?.targets ?? []);
  let canRefresh = $derived(Boolean(binding && connection?.loaded && metadata?.scope_matches));

  onMount(() => {
    let unlisten: UnlistenFn[] = [];
    Promise.all([
      listen("ion-sso-complete", () => {
        void finishSso();
      }),
      listen<string>("ion-sso-failed", (event) => {
        failSso(event.payload);
      }),
      listen("ion-sso-cancelled", () => {
        cancelSso();
      }),
    ])
      .then((stops) => {
        unlisten = stops;
      })
      .catch((reason) => {
        localError = String(reason);
      });
    void restore();
    return () => unlisten.forEach((stop) => stop());
  });

  $effect(() => {
    const projectId = project?.manifest.project_id ?? "";
    if (projectId !== loadedProjectId) {
      loadedProjectId = projectId;
      if (projectId) {
        company = project?.manifest.tenant?.company ?? company;
        language = project?.manifest.tenant?.language ?? language;
        division = project?.manifest.target_runs[0]?.division ?? division;
        void refreshMetadataStatus();
      }
    }
  });

  async function restore() {
    busy = "restore";
    localError = "";
    try {
      connection = await invoke<IonConnectionStatus>("ion_restore");
      if (connection.company) company = connection.company;
      if (connection.division) division = connection.division;
      if (connection.language) language = connection.language;
      await refreshMetadataStatus();
    } catch (reason) {
      localError = String(reason);
    } finally {
      busy = "";
    }
  }

  async function refreshMetadataStatus() {
    try {
      metadata = await invoke<MetadataStatus>("metadata_status");
    } catch (reason) {
      onerror(String(reason));
    }
  }

  async function chooseFile() {
    busy = "choose";
    localError = "";
    try {
      const selected = await open({
        multiple: false,
        directory: false,
        filters: [{ name: "ION API credential", extensions: ["ionapi"] }],
      });
      if (!selected || Array.isArray(selected)) return;
      const summary = await invoke<IonConnectionSummary>("ion_load", { path: selected });
      connection = await invoke<IonConnectionStatus>("ion_status");
      await refreshMetadataStatus();
      onnotice(
        summary.auth_mode === "interactive_sso"
          ? "Interactive SSO credential loaded. Sign in to continue."
          : "Backend-service credential loaded. Connect to request a token.",
      );
    } catch (reason) {
      localError = String(reason);
    } finally {
      busy = "";
    }
  }

  async function connect() {
    if (connection?.summary?.auth_mode === "interactive_sso") {
      await signIn();
      return;
    }
    busy = "connect";
    localError = "";
    try {
      connection = await invoke<IonConnectionStatus>("ion_connect", {
        company: company.trim() || null,
        division: division.trim() || null,
        language: language.trim() || null,
      });
      await afterConnected();
    } catch (reason) {
      localError = String(reason);
    } finally {
      busy = "";
    }
  }

  async function signIn() {
    busy = "sso";
    localError = "";
    ssoError = "";
    ssoPending = true;
    try {
      await invoke("ion_start_sso", {
        company: company.trim() || null,
        division: division.trim() || null,
        language: language.trim() || null,
      });
      onnotice("Complete sign-in in the ION API window.");
    } catch (reason) {
      ssoPending = false;
      busy = "";
      localError = String(reason);
    }
  }

  async function finishSso() {
    ssoPending = false;
    busy = "";
    localError = "";
    try {
      connection = await invoke<IonConnectionStatus>("ion_status");
      if (connection.company) company = connection.company;
      if (connection.division) division = connection.division;
      if (connection.language) language = connection.language;
      await afterConnected();
    } catch (reason) {
      localError = String(reason);
    }
  }

  function failSso(message: string) {
    ssoPending = false;
    busy = "";
    ssoError = message;
    localError = message;
    onerror(message);
  }

  function cancelSso() {
    ssoPending = false;
    busy = "";
    ssoError = "";
    localError = "Sign-in was cancelled.";
    onnotice("Sign-in was cancelled.");
  }

  async function afterConnected() {
    await refreshMetadataStatus();
    if (connection?.connected && project && binding && metadata?.scope_matches) {
      lastRefresh = await invoke<MetadataRefreshResult>("metadata_refresh", {
        targetRunId: null,
      });
      await refreshMetadataStatus();
      onnotice(
        `Connected to ${connection.summary?.tenant ?? "the tenant"} as ${connection.user_id ?? "the signed-in user"}. ` +
          `MI metadata: ${lastRefresh.refreshed} refreshed, ${lastRefresh.unchanged} unchanged, ${lastRefresh.errors} failed.`,
      );
    } else {
      onnotice(
        connection?.connected
          ? `Connected to ${connection.summary?.tenant ?? "the tenant"} as ${connection.user_id ?? "the signed-in user"}.`
          : connection?.message ?? "Connection did not complete.",
      );
    }
  }

  function authModeLabel(mode: string | undefined): string {
    if (mode === "interactive_sso") return "Interactive SSO";
    if (mode === "service_account") return "Service-account password";
    if (mode === "client_credentials") return "Client credentials";
    return "—";
  }

  async function bindProject() {
    if (!project) return;
    busy = "bind";
    localError = "";
    try {
      const snapshot = await invoke<ProjectSnapshot>("project_bind_tenant", {
        company: company.trim(),
        language: language.trim() || "GB",
        rebind,
        note: rebind ? "Rebind from Settings" : "Bind from Settings",
      });
      onproject(snapshot);
      rebind = false;
      await refreshMetadataStatus();
      onnotice("Project tenant and company binding saved. Validation was cleared.");
    } catch (reason) {
      const message = String(reason);
      localError = message;
      if (message.includes("Confirm a rebind")) rebind = true;
    } finally {
      busy = "";
    }
  }

  async function refresh(targetRunId: string | null) {
    busy = targetRunId ?? "all";
    localError = "";
    try {
      lastRefresh = await invoke<MetadataRefreshResult>("metadata_refresh", {
        targetRunId,
      });
      await refreshMetadataStatus();
      const summary =
        lastRefresh.errors > 0
          ? `${lastRefresh.refreshed} refreshed, ${lastRefresh.unchanged} unchanged, ${lastRefresh.errors} failed.`
          : `${lastRefresh.refreshed} refreshed, ${lastRefresh.unchanged} unchanged.`;
      onnotice(`MI metadata: ${summary}`);
    } catch (reason) {
      localError = String(reason);
    } finally {
      busy = "";
    }
  }

  async function clearCache() {
    if (
      !window.confirm(
        "Clear cached MI metadata for this project's tenant and company? Offline validation will fall back to the curated template until the cache is refreshed.",
      )
    ) {
      return;
    }
    busy = "clear";
    localError = "";
    try {
      const result = await invoke<{ removed: boolean; removed_files: number }>("metadata_clear");
      await refreshMetadataStatus();
      onnotice(
        result.removed
          ? `Metadata cache cleared (${result.removed_files} file(s)).`
          : "No metadata cache existed for this scope.",
      );
    } catch (reason) {
      localError = String(reason);
    } finally {
      busy = "";
    }
  }

  async function forget() {
    if (
      !window.confirm(
        "Forget the .ionapi path, the in-memory token, and any sign-in data? Cached metadata stays until you clear it.",
      )
    ) {
      return;
    }
    busy = "forget";
    localError = "";
    try {
      await invoke("ion_forget");
      connection = await invoke<IonConnectionStatus>("ion_status");
      await refreshMetadataStatus();
      onnotice("ION API connection forgotten. Metadata cache was not cleared.");
    } catch (reason) {
      localError = String(reason);
    } finally {
      busy = "";
    }
  }

  function formatAge(seconds: number | undefined): string {
    if (seconds === undefined || seconds === null) return "—";
    if (seconds < 60) return "just now";
    if (seconds < 3600) return `${Math.floor(seconds / 60)}m ago`;
    if (seconds < 86400) return `${Math.floor(seconds / 3600)}h ago`;
    return `${Math.floor(seconds / 86400)}d ago`;
  }

  function shortId(id: string | null | undefined): string {
    return id ? `${id.slice(0, 10)}…` : "—";
  }
</script>

<div class="settings-panel">
  {#if localError}
    <div class="local-error">{localError}</div>
  {/if}

  <article class="card">
    <header>
      <div>
        <p class="eyebrow">TENANT CONNECTION</p>
        <h2>ION API credential</h2>
        <p>Use an administrator-provided backend-service <code>.ionapi</code>, or an interactive SSO registration. Secrets stay in the file; tokens stay in memory.</p>
      </div>
      <span class="badge" class:ok={Boolean(connection?.connected)} class:loaded={Boolean(connection?.loaded && !connection?.connected)}>
        {connection?.connected ? "Connected" : connection?.loaded ? "Loaded" : "Not loaded"}
      </span>
    </header>

    {#if connection?.summary}
      <dl class="facts">
        <div><dt>Application</dt><dd>{connection.summary.app_name}</dd></div>
        <div><dt>Host</dt><dd>{connection.summary.host}</dd></div>
        <div><dt>Tenant</dt><dd>{connection.summary.tenant}</dd></div>
        <div><dt>Method</dt><dd>{authModeLabel(connection.summary.auth_mode)}</dd></div>
        <div><dt>Client</dt><dd>{connection.summary.client_id_hint}</dd></div>
        <div><dt>File</dt><dd class="ellipsis" title={connection.summary.source_path}>{connection.summary.source_file}</dd></div>
        {#if connection.connected}
          <div><dt>User</dt><dd>{connection.user_id ?? "—"}</dd></div>
          <div><dt>Context</dt><dd>{connection.company ?? "—"} / {connection.division ?? "—"} / {connection.language ?? "—"}</dd></div>
          <div><dt>Token expires</dt><dd>{connection.expires_in ? `in ${Math.max(1, Math.floor(connection.expires_in / 60))} min` : "unknown"}</dd></div>
        {/if}
      </dl>
    {:else}
      <p class="muted">No credential file is loaded. Choose the <code>.ionapi</code> supplied by the M3 administrator. Interactive registrations open a sign-in window; backend-service registrations connect directly.</p>
    {/if}

    <div class="connect-grid">
      <label>
        <span>Company (CONO)</span>
        <input maxlength="3" bind:value={company} placeholder="001" oninput={() => (company = company.toUpperCase())} />
      </label>
      <label>
        <span>Division (DIVI)</span>
        <input maxlength="3" bind:value={division} placeholder="001" oninput={() => (division = division.toUpperCase())} />
      </label>
      <label>
        <span>Language</span>
        <input maxlength="3" bind:value={language} placeholder="GB" oninput={() => (language = language.toUpperCase())} />
      </label>
    </div>

    <div class="actions">
      <button class="primary" onclick={chooseFile} disabled={busy !== ""}>Choose .ionapi</button>
      {#if connection?.summary?.auth_mode === "interactive_sso"}
        <button class="secondary" onclick={signIn} disabled={busy !== "" || !connection?.loaded}>
          {busy === "sso" ? "Waiting for sign-in…" : connection?.connected ? "Sign in again" : "Sign in and test"}
        </button>
      {:else}
        <button class="secondary" onclick={connect} disabled={busy !== "" || !connection?.loaded}>
          {busy === "connect" ? "Connecting…" : "Connect and test"}
        </button>
      {/if}
      <button class="ghost" onclick={forget} disabled={busy !== "" || !connection?.loaded}>Forget</button>
    </div>
    {#if ssoPending}
      <p class="hint">Complete the sign-in in the ION API window. Close it to cancel.</p>
    {:else}
      <p class="hint">{ssoError || connection?.message || "Tokens are memory-only. Interactive sessions are re-established by signing in again."}</p>
    {/if}
    <p class="hint">
      Interactive registrations must use a loopback redirect such as <code>http://localhost:8080</code>.
      Files with a remote redirect or a custom scheme cannot sign in from this desktop app.
    </p>
  </article>

  <article class="card">
    <header>
      <div>
        <p class="eyebrow">PROJECT BINDING</p>
        <h2>Tenant, company, and language</h2>
        <p>A project binds to one ION host, tenant, and company. Divisions stay per target run. Rebind clears validation and migration checks.</p>
      </div>
      <span class="badge" class:ok={Boolean(binding)}>{binding ? "Bound" : "Unbound"}</span>
    </header>

    {#if !project}
      <p class="muted">Open a project to bind it to the loaded tenant and company.</p>
    {:else if binding}
      <dl class="facts">
        <div><dt>Host</dt><dd>{binding.host}</dd></div>
        <div><dt>Tenant</dt><dd>{binding.tenant}</dd></div>
        <div><dt>Company</dt><dd>{binding.company}</dd></div>
        <div><dt>Language</dt><dd>{binding.language ?? "GB"}</dd></div>
      </dl>
      {#if project.manifest.binding_history.length > 0}
        <details class="history">
          <summary>Binding history ({project.manifest.binding_history.length})</summary>
          <ul>
            {#each [...project.manifest.binding_history].reverse() as event}
              <li>
                <strong>{event.action}</strong>
                <span>{event.next.host} / {event.next.tenant} / {event.next.company} / {event.next.language ?? "GB"}</span>
                {#if event.note}<small>{event.note}</small>{/if}
              </li>
            {/each}
          </ul>
        </details>
      {/if}
    {:else}
      <p class="muted">Choose the matching <code>.ionapi</code>, then bind this project. The company code must exist for the service account.</p>
    {/if}

    {#if project}
      <div class="connect-grid">
        <label>
          <span>Bind company</span>
          <input maxlength="3" bind:value={company} placeholder="001" oninput={() => (company = company.toUpperCase())} />
        </label>
        <label>
          <span>Metadata language</span>
          <input maxlength="3" bind:value={language} placeholder="GB" oninput={() => (language = language.toUpperCase())} />
        </label>
      </div>
      <label class="check">
        <input type="checkbox" bind:checked={rebind} />
        <span>Rebind an already-bound project to this host/tenant/company</span>
      </label>
      <div class="actions">
        <button class="primary" onclick={bindProject} disabled={busy !== "" || !connection?.loaded || !company.trim()}>
          {binding ? "Update binding" : "Bind project"}
        </button>
      </div>
      <p class="hint">Changing the binding clears validation output and cached migration checks. Source files, plans, and mappings stay.</p>
    {/if}
  </article>

  <article class="card">
    <header>
      <div>
        <p class="eyebrow">METADATA CACHE</p>
        <h2>MI input snapshots</h2>
        <p>Snapshots are immutable and scoped to host, tenant, company, division, language, program, and transaction. Offline preparation reads the cached snapshot.</p>
      </div>
      <span class="badge" class:ok={Boolean(metadata?.scope_matches)} class:warn={Boolean(metadata && !metadata.scope_matches)}>
        {metadata?.scope_matches ? "Scope matches" : binding ? "Check connection" : "No binding"}
      </span>
    </header>

    <p class="muted">{metadata?.message ?? "Metadata status is loading."}</p>

    <div class="actions">
      <button class="primary" onclick={() => refresh(null)} disabled={busy !== "" || !canRefresh}>
        {busy === "all" ? "Refreshing…" : "Refresh MI metadata"}
      </button>
      <button class="ghost" onclick={clearCache} disabled={busy !== "" || !binding}>Clear cache</button>
    </div>

    {#if targets.length > 0}
      <div class="target-list">
        {#each targets as target}
          <div class="target-row">
            <div class="target-copy">
              <strong>{target.label}</strong>
              <small>{target.program} / {target.transaction} · division {target.division ?? "unassigned"} · {target.language}</small>
              {#if target.error}<span class="row-error">{target.error}</span>{/if}
            </div>
            <div class="target-meta">
              <span class="source" class:live={target.source === "mi"} class:error={target.source === "unavailable"}>
                {target.source === "mi" ? "MI snapshot" : target.source === "unavailable" ? "Unavailable" : "Template"}
              </span>
              <span>{target.snapshot ? `${target.snapshot.field_count} fields · ${formatAge(target.snapshot.age_seconds)}` : `${target.template_field_count} template fields`}</span>
              <code title={target.snapshot?.id ?? ""}>{shortId(target.snapshot?.id)}</code>
            </div>
            <button
              class="secondary small"
              onclick={() => refresh(target.target_run_id)}
              disabled={busy !== "" || !canRefresh}
            >
              {busy === target.target_run_id ? "…" : "Refresh"}
            </button>
          </div>
        {/each}
      </div>
    {:else if binding}
      <p class="muted">Add targets to this project to refresh their MI input metadata.</p>
    {/if}

    {#if lastRefresh}
      <details class="history" open>
        <summary>Last refresh · {lastRefresh.results.length} target(s)</summary>
        <ul>
          {#each lastRefresh.results as result}
            <li>
              <strong class:failed={result.status === "error"}>{result.status}</strong>
              <span>{result.label}</span>
              <small>{result.message}</small>
            </li>
          {/each}
        </ul>
      </details>
    {/if}
    <p class="hint">MI input metadata is authoritative for mapping and validation. MDP table metadata is advisory physical context only.</p>
  </article>

  <article class="card">
    <header>
      <div>
        <p class="eyebrow">DIAGNOSTICS</p>
        <h2>Support and privacy</h2>
        <p>Logs stay metadata-only. Secrets, tokens, request bodies, source rows, and generated file contents are never logged.</p>
      </div>
      <span class="badge">Slice 10</span>
    </header>
    <p class="muted">A redacted, opt-in support bundle and rotating diagnostics land in Slice 10.</p>
  </article>
</div>

<style>
  .settings-panel {
    display: grid;
    gap: 14px;
  }
  .card {
    padding: 18px;
    border: 1px solid #dce4ef;
    border-radius: 12px;
    background: #ffffff;
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 18px;
    margin-bottom: 12px;
  }
  .eyebrow {
    margin: 0 0 4px;
    color: #64748b;
    font-size: 8px;
    font-weight: 800;
    letter-spacing: 0.12em;
  }
  h2 {
    margin: 0 0 4px;
    color: #172033;
    font-size: 14px;
  }
  header p {
    max-width: 760px;
    margin: 0;
    color: #64748b;
    font-size: 10px;
    line-height: 1.5;
  }
  .badge {
    flex: none;
    padding: 4px 8px;
    border: 1px solid #dce4ef;
    border-radius: 999px;
    color: #64748b;
    background: #f8fafc;
    font-size: 8px;
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .badge.ok {
    border-color: #a7f3d0;
    color: #065f46;
    background: #ecfdf5;
  }
  .badge.loaded {
    border-color: #c7d2fe;
    color: #3730a3;
    background: #eef2ff;
  }
  .badge.warn {
    border-color: #fde68a;
    color: #92400e;
    background: #fffbeb;
  }
  .facts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: 8px;
    margin: 0 0 12px;
  }
  .facts div {
    min-width: 0;
    padding: 8px 10px;
    border: 1px solid #eef2f7;
    border-radius: 8px;
    background: #f8fafc;
  }
  dt {
    color: #64748b;
    font-size: 8px;
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  dd {
    margin: 3px 0 0;
    color: #172033;
    font-size: 10px;
    font-weight: 700;
  }
  dd.ellipsis {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  code {
    color: #3730a3;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 9px;
  }
  .connect-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 180px));
    gap: 10px;
    margin-bottom: 10px;
  }
  label {
    display: grid;
    gap: 4px;
  }
  label span {
    color: #64748b;
    font-size: 8px;
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  input:not([type]) {
    width: 100%;
    padding: 7px 9px;
    border: 1px solid #dce4ef;
    border-radius: 7px;
    color: #172033;
    background: #ffffff;
    font-size: 11px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 7px;
    margin-bottom: 10px;
    color: #475569;
    font-size: 10px;
  }
  .check span {
    color: inherit;
    font-size: inherit;
    font-weight: 500;
    letter-spacing: 0;
    text-transform: none;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 7px;
    margin-top: 8px;
  }
  button {
    padding: 7px 10px;
    border-radius: 7px;
    font-size: 9px;
    font-weight: 800;
    cursor: pointer;
  }
  button:disabled {
    cursor: not-allowed;
    opacity: 0.45;
  }
  .primary {
    border: 1px solid #3730a3;
    color: #ffffff;
    background: #3730a3;
  }
  .secondary {
    border: 1px solid #c7d2fe;
    color: #3730a3;
    background: #eef2ff;
  }
  .ghost {
    border: 1px solid #dce4ef;
    color: #475569;
    background: #ffffff;
  }
  .small {
    padding: 5px 8px;
  }
  .hint,
  .muted {
    margin: 8px 0 0;
    color: #64748b;
    font-size: 9px;
    line-height: 1.5;
  }
  .target-list {
    display: grid;
    gap: 6px;
    margin-top: 12px;
  }
  .target-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 10px;
    padding: 9px 10px;
    border: 1px solid #eef2f7;
    border-radius: 8px;
    background: #f8fafc;
  }
  .target-copy {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .target-copy strong {
    color: #172033;
    font-size: 10px;
  }
  .target-copy small {
    color: #64748b;
    font-size: 8px;
  }
  .row-error {
    color: #b91c1c;
    font-size: 8px;
    white-space: pre-wrap;
  }
  .target-meta {
    display: grid;
    justify-items: end;
    gap: 2px;
    color: #64748b;
    font-size: 8px;
  }
  .source {
    padding: 2px 6px;
    border-radius: 999px;
    color: #92400e;
    background: #fffbeb;
    font-weight: 800;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .source.live {
    color: #065f46;
    background: #ecfdf5;
  }
  .source.error {
    color: #991b1b;
    background: #fef2f2;
  }
  .history {
    margin-top: 10px;
    color: #475569;
    font-size: 9px;
  }
  .history summary {
    cursor: pointer;
    font-weight: 800;
  }
  .history ul {
    display: grid;
    gap: 4px;
    margin: 7px 0 0;
    padding: 0;
    list-style: none;
  }
  .history li {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 5px 7px;
    border-radius: 6px;
    background: #f8fafc;
  }
  .history li span {
    color: #64748b;
  }
  .history li small {
    color: #64748b;
  }
  .history strong.failed {
    color: #b91c1c;
  }
  .local-error {
    padding: 9px 11px;
    border: 1px solid #fecaca;
    border-radius: 8px;
    color: #991b1b;
    background: #fef2f2;
    font-size: 10px;
    white-space: pre-wrap;
  }
  @media (max-width: 760px) {
    .target-row {
      grid-template-columns: 1fr;
    }
    .target-meta {
      justify-items: start;
    }
  }
</style>
