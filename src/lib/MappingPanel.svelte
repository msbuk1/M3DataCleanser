<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";

  import type {
    CustomerIdentityPolicy,
    Mapping,
    MappingSaveResult,
    ProjectSnapshot,
    SourceProfile,
    SourceStatus,
    TargetContract,
    TargetContractView,
    TargetRun,
    TargetSummary,
    ValidationExportResult,
    ValidationIssue,
    ValidationPage,
    ValidationResult,
    ValidationSnapshot,
    ValidationSummary,
  } from "$lib/workbench-types";

  type Props = {
    run: TargetRun;
    target?: TargetSummary;
    company: string;
    boundCompany?: string | null;
    sourceStatus: SourceStatus | null;
    onclose: () => void;
    onproject: (project: ProjectSnapshot) => void;
    onnotice: (message: string) => void;
    onreference?: (targetId: string, field: string) => void;
    mode?: "modal" | "page";
  };

  let {
    run,
    target,
    company: projectCompany,
    boundCompany = null,
    sourceStatus,
    onclose,
    onproject,
    onnotice,
    onreference,
    mode = "modal",
  }: Props = $props();

  const PAGE_SIZE = 50;

  let contract = $state<TargetContract | null>(null);
  let contractView = $state<TargetContractView | null>(null);
  let profile = $state<SourceProfile | null>(null);
  let mapping = $state<Mapping | null>(null);
  let customerPolicy = $state<CustomerIdentityPolicy | null>(null);
  let validation = $state<ValidationSummary | null>(null);
  let validationStale = $state(false);
  let issues = $state<ValidationIssue[]>([]);
  let issueTotal = $state(0);
  let issueOffset = $state(0);
  let selectedField = $state("");
  let search = $state("");
  let requiredOnly = $state(false);
  let activeTab = $state<"issues" | "recipe" | "field">("issues");
  let company = $state("");
  let division = $state("");
  let policyMode = $state("explicit");
  let legacyColumn = $state("");
  let sequenceStart = $state(1);
  let sequencePrefix = $state("");
  let contextDirty = $state(false);
  let policyDirty = $state(false);
  let mappingDirty = $state(false);
  let busy = $state(false);
  let validating = $state(false);
  let error = $state("");
  let localNotice = $state("");

  let sourceColumns = $derived(profile?.table.columns.map((column) => column.name) ?? []);
  let sourceStale = $derived(sourceStatus !== null && sourceStatus.state !== "ok");
  let mapped = $derived(mapping?.mappings ?? {});
  let staticValues = $derived(mapping?.static_values ?? {});
  let mappedAll = $derived({ ...mapped, ...staticValues });
  let requiredFields = $derived(
    contract?.fields.filter(
      (field) =>
        field.required &&
        !contract?.defaults[field.name] &&
        field.name !== "CONO" &&
        field.name !== "DIVI",
    ) ?? [],
  );
  let missingRequired = $derived(
    requiredFields.filter((field) => !mappedAll[field.name]).map((field) => field.name),
  );
  let mappedCount = $derived(Object.keys(mappedAll).length);
  let filteredFields = $derived(
    (contract?.fields ?? []).filter((field) => {
      if (requiredOnly && !field.required && !mappedAll[field.name]) return false;
      const needle = search.trim().toLowerCase();
      if (!needle) return true;
      return `${field.name} ${field.desc}`.toLowerCase().includes(needle);
    }),
  );
  let selected = $derived(contract?.fields.find((field) => field.name === selectedField) ?? null);
  let selectedSource = $derived(
    mapping?.static_values[selectedField] !== undefined
      ? `= ${mapping.static_values[selectedField]}`
      : (mapping?.mappings[selectedField] ?? ""),
  );
  let totalIssuePages = $derived(Math.max(1, Math.ceil(issueTotal / PAGE_SIZE)));

  onMount(() => {
    void load();
  });

  async function load() {
    busy = true;
    error = "";
    try {
      const [loadedView, loadedProfile, loadedMapping, snapshot, policy] = await Promise.all([
        invoke<TargetContractView>("target_contract", {
          targetId: run.target_id,
          targetRunId: run.id,
        }),
        invoke<SourceProfile>("source_profile", { targetRunId: run.id }).catch(() => null),
        invoke<Mapping>("mapping_get", { targetRunId: run.id }),
        invoke<ValidationSnapshot>("validation_get", { targetRunId: run.id }).catch(() => ({
          summary: null,
          stale: false,
        })),
        invoke<CustomerIdentityPolicy | null>("customer_policy_get").catch(() => null),
      ]);
      const loadedContract = loadedView.contract;
      contractView = loadedView;
      contract = loadedContract;
      profile = loadedProfile;
      mapping = loadedMapping;
      validation = snapshot.summary;
      validationStale = snapshot.stale;
      company = boundCompany ?? projectCompany;
      division = run.division ?? "";
      const effectivePolicy =
        policy ??
        (loadedContract.entity === "Customer"
          ? {
              mode: "explicit",
              legacy_column: null,
              sequence_start: 1,
              sequence_prefix: null,
            }
          : null);
      customerPolicy = effectivePolicy;
      policyMode = effectivePolicy?.mode ?? "explicit";
      legacyColumn = effectivePolicy?.legacy_column ?? "";
      sequenceStart = effectivePolicy?.sequence_start ?? 1;
      sequencePrefix = effectivePolicy?.sequence_prefix ?? "";
      selectedField =
        loadedContract.fields.find(
          (field) =>
            field.required &&
            !loadedMapping.mappings[field.name] &&
            !loadedMapping.static_values[field.name],
        )?.name ??
        loadedContract.fields[0]?.name ??
        "";
      if (Object.keys(loadedMapping.mappings).length === 0 && loadedProfile) {
        const suggestion = await invoke<Mapping>("mapping_suggest", {
          targetRunId: run.id,
        });
        mapping = suggestion;
        mappingDirty = true;
        localNotice = "Suggested mapping loaded. Adjust it and save.";
      }
      if (snapshot.summary) {
        await loadIssues(0);
      }
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = false;
    }
  }

  function closePanel() {
    if ((mappingDirty || contextDirty || policyDirty) &&
      !window.confirm("Discard unsaved mapping or context changes?")) {
      return;
    }
    onclose();
  }

  function patchMapping(field: string, source: string) {
    if (!mapping) return;
    if (source === "__static__") {
      delete mapping.mappings[field];
      if (mapping.static_values[field] === undefined) {
        mapping.static_values[field] = "";
      }
    } else if (source) {
      mapping.mappings[field] = source;
      delete mapping.static_values[field];
    } else {
      delete mapping.mappings[field];
      delete mapping.static_values[field];
    }
    mappingDirty = true;
    validationStale = Boolean(validation);
  }

  function patchStaticValue(field: string, value: string) {
    if (!mapping) return;
    mapping.static_values[field] = value;
    mappingDirty = true;
    validationStale = Boolean(validation);
  }

  function sourceValue(field: string): string {
    if (mapping?.static_values[field] !== undefined) return "__static__";
    return mapping?.mappings[field] ?? "";
  }

  async function suggestMapping() {
    busy = true;
    error = "";
    try {
      const suggestion = await invoke<Mapping>("mapping_suggest", {
        targetRunId: run.id,
      });
      suggestion.static_values = { ...(mapping?.static_values ?? {}) };
      for (const field of Object.keys(suggestion.static_values)) {
        delete suggestion.mappings[field];
      }
      mapping = suggestion;
      mappingDirty = true;
      validationStale = Boolean(validation);
      localNotice = "Suggested mapping loaded. Review and save.";
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = false;
    }
  }

  async function saveMapping(silent = false): Promise<boolean> {
    if (!mapping) return false;
    busy = true;
    error = "";
    try {
      const result = await invoke<MappingSaveResult>("mapping_save", {
        targetRunId: run.id,
        mapping,
      });
      mapping = result.mapping;
      mappingDirty = false;
      validationStale = Boolean(validation);
      onproject(result.project);
      if (!silent) localNotice = `Mapping saved as version ${result.mapping.version}.`;
      return true;
    } catch (reason) {
      error = String(reason);
      return false;
    } finally {
      busy = false;
    }
  }

  async function saveContext(silent = false): Promise<boolean> {
    busy = true;
    error = "";
    try {
      const project = await invoke<ProjectSnapshot>("project_set_context", {
        targetRunId: run.id,
        company: (boundCompany ?? company).trim() || null,
        division: division.trim() || null,
      });
      contextDirty = false;
      validationStale = Boolean(validation);
      onproject(project);
      if (!silent) localNotice =
        contract?.entity === "Customer"
          ? "Company saved for this target run. Customers use a blank division."
          : "Company and division saved for this target run.";
      return true;
    } catch (reason) {
      error = String(reason);
      return false;
    } finally {
      busy = false;
    }
  }

  async function savePolicy(silent = false): Promise<boolean> {
    if (!customerPolicy) return true;
    busy = true;
    error = "";
    try {
      const policy: CustomerIdentityPolicy = {
        mode: policyMode,
        legacy_column: legacyColumn || null,
        sequence_start: Number(sequenceStart) || 1,
        sequence_prefix: sequencePrefix.trim() || null,
      };
      const project = await invoke<ProjectSnapshot>("customer_policy_save", { policy });
      customerPolicy = policy;
      policyDirty = false;
      validationStale = Boolean(validation);
      onproject(project);
      if (!silent) localNotice = "Customer identity policy saved.";
      return true;
    } catch (reason) {
      error = String(reason);
      return false;
    } finally {
      busy = false;
    }
  }

  async function validate() {
    if (sourceStale) {
      error = "Relink the source before validating.";
      return;
    }
    validating = true;
    error = "";
    try {
      if (mappingDirty && !(await saveMapping(true))) return;
      if (contextDirty && !(await saveContext(true))) return;
      if (policyDirty && !(await savePolicy(true))) return;
      const result = await invoke<ValidationResult>("validation_apply", {
        targetRunId: run.id,
      });
      validation = result.summary;
      validationStale = false;
      issues = result.issues;
      issueTotal = result.summary.total_issues;
      issueOffset = 0;
      activeTab = "issues";
      onproject(result.project);
      onnotice(
        result.summary.blocking
          ? `Validation found ${result.summary.errors} blocking error(s).`
          : `Validation passed with ${result.summary.warnings} warning(s).`,
      );
    } catch (reason) {
      error = String(reason);
    } finally {
      validating = false;
    }
  }

  async function loadIssues(offset: number) {
    try {
      const page = await invoke<ValidationPage>("validation_issues", {
        targetRunId: run.id,
        offset,
        limit: PAGE_SIZE,
      });
      issues = page.issues;
      issueTotal = page.total_rows;
      issueOffset = offset;
    } catch {
      issues = [];
      issueTotal = 0;
    }
  }

  async function exportReview() {
    if (!validation || validationStale) {
      error = "Validate again before exporting.";
      return;
    }
    const folder = await open({
      directory: true,
      multiple: false,
      title: "Choose the review export folder",
    });
    if (typeof folder !== "string") return;
    busy = true;
    error = "";
    try {
      const result = await invoke<ValidationExportResult>("validation_export", {
        targetRunId: run.id,
        folder,
      });
      localNotice = `Exported ${result.files.length} file(s)${result.blocking ? " — review export, approval blocked" : ""}.`;
      onnotice(localNotice);
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = false;
    }
  }

  function useField(field: string) {
    selectedField = field;
  }

  function issueValue(issue: ValidationIssue): string {
    return issue.before ?? issue.after ?? "";
  }

  function formatTimestamp(seconds: number): string {
    if (!seconds) return "—";
    return new Date(seconds * 1000).toLocaleString(undefined, {
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function codeValues(field: string): string[] {
    return contract?.code_columns.find((column) => column.field === field)?.allowed ?? [];
  }

  function fieldDefault(field: string): string {
    return contract?.defaults[field] ?? "";
  }

  function targetHint(): string {
    return `${contract?.mi_program ?? "—"} / ${contract?.transaction ?? "—"} · ${contract?.fields.length ?? 0} fields`;
  }
</script>

<div class={mode === "page" ? "page-shell" : "overlay"}>
  {#if mode === "modal"}
    <button class="scrim" aria-label="Close mapping panel" onclick={closePanel}></button>
  {/if}
  <div
    class={mode === "page" ? "panel page" : "panel"}
    role={mode === "page" ? "region" : "dialog"}
    aria-modal={mode === "modal" ? "true" : undefined}
    aria-label={`Mapping and validation for ${run.label}`}
  >
    <header class="head">
      <div>
        <p class="eyebrow">MAPPING &amp; VALIDATION</p>
        <h2>{run.label}</h2>
        <p class="sub">{targetHint()} <span class="dot">·</span> {target?.entity ?? run.target_id}</p>
      </div>
      <div class="head-actions">
        <button class="secondary" onclick={() => saveMapping()} disabled={busy || validating || !mappingDirty}>
          Save mapping
        </button>
        <button class="primary" onclick={validate} disabled={busy || validating || sourceStale || !mapping}>
          {validating ? "Validating…" : "Validate"}
        </button>
        <button class="secondary" onclick={exportReview} disabled={busy || !validation || validationStale}>
          Export review
        </button>
        <button
          class="close"
          class:back={mode === "page"}
          aria-label={mode === "page" ? "Back to project" : "Close"}
          onclick={closePanel}
        >{mode === "page" ? "← Project" : "×"}</button>
      </div>
    </header>

    <div class="context-bar">
      <label class="ctx">
        <span>Company (CONO){boundCompany ? " · bound" : ""}</span>
        <input
          maxlength="3"
          value={boundCompany ?? company}
          placeholder="001"
          disabled={Boolean(boundCompany)}
          title={boundCompany ? "Change the project binding in Settings." : undefined}
          oninput={(event) => {
            company = event.currentTarget.value.toUpperCase();
            contextDirty = true;
          }}
        />
      </label>
      {#if contract?.entity !== "Customer"}
        <label class="ctx">
          <span>Division (DIVI)</span>
          <input
            maxlength="3"
            value={division}
            placeholder="001"
            oninput={(event) => {
              division = event.currentTarget.value.toUpperCase();
              contextDirty = true;
            }}
          />
        </label>
      {/if}
      <button class="ctx-save" onclick={() => saveContext()} disabled={busy || !contextDirty}>Save context</button>

      {#if contract?.entity === "Customer"}
        <span class="ctx-sep"></span>
        <label class="ctx">
          <span>Customer identity</span>
          <select
            value={policyMode}
            onchange={(event) => {
              policyMode = event.currentTarget.value;
              policyDirty = true;
            }}
          >
            <option value="explicit">Explicit CUNO mapping</option>
            <option value="direct">Direct legacy number</option>
            <option value="sequence">Recorded sequence</option>
          </select>
        </label>
        <label class="ctx">
          <span>Legacy customer column</span>
          <select
            value={legacyColumn}
            onchange={(event) => {
              legacyColumn = event.currentTarget.value;
              policyDirty = true;
            }}
          >
            <option value="">—</option>
            {#each sourceColumns as column}<option value={column}>{column}</option>{/each}
          </select>
        </label>
        {#if policyMode === "explicit"}
          <p class="ctx-hint">Explicit mode needs a CUNO mapping. For the legacy number, choose Direct legacy number.</p>
        {/if}
        {#if policyMode === "sequence"}
          <label class="ctx small">
            <span>Start</span>
            <input
              type="number"
              min="1"
              value={sequenceStart}
              oninput={(event) => {
                sequenceStart = Number(event.currentTarget.value);
                policyDirty = true;
              }}
            />
          </label>
          <label class="ctx small">
            <span>Prefix</span>
            <input
              maxlength="9"
              value={sequencePrefix}
              oninput={(event) => {
                sequencePrefix = event.currentTarget.value.toUpperCase();
                policyDirty = true;
              }}
            />
          </label>
        {/if}
        <button class="ctx-save" onclick={() => savePolicy()} disabled={busy || !policyDirty}>Save policy</button>
      {/if}

      <span class="context-spacer"></span>
      {#if contract?.metadata_source === "mi"}
        <span class="live-chip" title={contract.metadata_snapshot_id ?? ""}>
          Live MI input · {contract.metadata_snapshot_id?.slice(0, 10)}…
        </span>
      {:else}
        <span class="offline-chip" title={contract?.metadata_error ?? "Live metadata is not cached for this scope."}>
          Curated template contract
        </span>
      {/if}
    </div>

    {#if contractView?.metadata_error}
      <div class="banner warn">
        <strong>Live metadata unavailable</strong>
        <span>{contractView.metadata_error} Validation uses the curated template until the cache is refreshed.</span>
      </div>
    {:else if contract?.metadata_source === "mi"}
      <div class="metadata-line">
        <span class="live-chip">MI input snapshot</span>
        <span>{contract.metadata_snapshot_id?.slice(0, 12)}…</span>
        {#if contractView && contractView.drift.length > 0}
          <span>{contractView.drift.length} advisory template difference(s)</span>
        {/if}
      </div>
    {/if}
    {#if sourceStale}
      <div class="banner warn">
        <strong>Source changed</strong>
        <span>Relink the source before validating. Raw findings stay in the source panel.</span>
      </div>
    {/if}
    {#if validationStale && validation}
      <div class="banner warn">
        <strong>Validation stale</strong>
        <span>Mapping, plan, context, or customer policy changed. Validate again before export.</span>
      </div>
    {/if}
    {#if validation?.blocking}
      <div class="banner error">
        <strong>Blocks approval</strong>
        <span>{validation.errors} error(s) must be fixed. Review export is still available.</span>
      </div>
    {/if}
    {#if error}
      <div class="banner error"><strong>Validation problem</strong><span>{error}</span></div>
    {/if}
    {#if localNotice}
      <div class="banner notice">{localNotice}</div>
    {/if}

    <div class="body">
      <section class="mapping">
        <div class="mapping-head">
          <div>
            <h3>Target fields</h3>
            <p>{mappedCount} mapped · {missingRequired.length} required unmapped</p>
          </div>
          <div class="mapping-actions">
            <input class="search" placeholder="Filter fields…" bind:value={search} />
            <label class="check"><input type="checkbox" bind:checked={requiredOnly} /> Required</label>
            <button class="secondary" onclick={suggestMapping} disabled={busy || sourceStale}>Suggest</button>
          </div>
        </div>

        <div class="mapping-scroll">
          <table class="field-table">
            <thead>
              <tr>
                <th>Target field</th>
                <th>Source column</th>
                <th class="num">Len</th>
                <th>Req</th>
              </tr>
            </thead>
            <tbody>
              {#each filteredFields as field}
                <tr
                  class:selected={field.name === selectedField}
                  class:missing={field.required && !mappedAll[field.name]}
                  onclick={() => useField(field.name)}
                >
                  <td>
                    <strong>{field.name}</strong>
                    <small>{field.desc}</small>
                  </td>
                  <td>
                    {#if field.name === "CONO" || field.name === "DIVI"}
                      <span class="from-context">
                        From {field.name === "CONO" ? "project company" : "run division"}
                      </span>
                    {:else}
                      <select
                        value={sourceValue(field.name)}
                        onchange={(event) => patchMapping(field.name, event.currentTarget.value)}
                      >
                        <option value="">
                          {fieldDefault(field.name) ? `— default: ${fieldDefault(field.name)} —` : "— unmapped —"}
                        </option>
                        <option value="__static__">Static value…</option>
                        {#each sourceColumns as column}<option value={column}>{column}</option>{/each}
                      </select>
                      {#if mapping?.static_values[field.name] !== undefined}
                        <input
                          class="static-value"
                          placeholder="Fixed value"
                          value={mapping.static_values[field.name]}
                          onclick={(event) => event.stopPropagation()}
                          oninput={(event) => patchStaticValue(field.name, event.currentTarget.value)}
                        />
                      {/if}
                    {/if}
                  </td>
                  <td class="num">{field.len ?? "—"}</td>
                  <td>{#if field.required}<span class="required">yes</span>{:else}<span class="optional">no</span>{/if}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </section>

      <aside class="result">
        <div class="summary">
          <div><strong>{validation?.rows.toLocaleString() ?? "—"}</strong><span>rows</span></div>
          <div><strong>{validation?.mapped_fields ?? "—"}</strong><span>fields</span></div>
          <div><strong>{validation?.required_mapped ?? "—"}/{validation?.required_fields ?? "—"}</strong><span>required</span></div>
          <div class:errors={validation?.blocking}><strong>{validation?.errors ?? "—"}</strong><span>errors</span></div>
          <div><strong>{validation?.warnings ?? "—"}</strong><span>warnings</span></div>
        </div>

        <nav class="tabs">
          <button class:active={activeTab === "issues"} onclick={() => (activeTab = "issues")}>
            Issues <span>{validation?.total_issues ?? 0}</span>
          </button>
          <button class:active={activeTab === "recipe"} onclick={() => (activeTab = "recipe")}>Plan notes</button>
          <button class:active={activeTab === "field"} onclick={() => (activeTab = "field")}>Field</button>
        </nav>

        <div class="result-body">
          {#if validating}
            <div class="loading">Validating against the target contract…</div>
          {:else if activeTab === "issues"}
            {#if !validation}
              <div class="empty"><strong>No validation result yet.</strong><p>Map the required fields and choose a company, then validate.</p></div>
            {:else if issues.length === 0}
              <div class="empty"><strong>No blocking issues.</strong><p>The prepared table matches the offline target contract.</p></div>
            {:else}
              <div class="issue-head">
                <span>{validationStale ? "Last result (stale)" : `Validated ${formatTimestamp(validation.validated_at)}`}</span>
                <span>{issueTotal.toLocaleString()} issues</span>
              </div>
              <div class="issue-list">
                {#each issues as issue}
                  <button type="button" class="issue {issue.severity}" onclick={() => (selectedField = issue.field)}>
                    <span class="issue-sev">{issue.severity}</span>
                    <span class="issue-copy">
                      <strong>{issue.field || "Target"} <small>row {issue.row ?? "—"}</small></strong>
                      <span class="issue-message">{issue.message}</span>
                      {#if issueValue(issue)}<code>{issueValue(issue)}</code>{/if}
                    </span>
                    <span class="issue-kind">{issue.kind}</span>
                  </button>
                {/each}
              </div>
              <div class="pager">
                <button class="secondary" disabled={issueOffset === 0} onclick={() => loadIssues(Math.max(0, issueOffset - PAGE_SIZE))}>Previous</button>
                <span>Page {Math.floor(issueOffset / PAGE_SIZE) + 1} of {totalIssuePages}</span>
                <button class="secondary" disabled={issueOffset + issues.length >= issueTotal} onclick={() => loadIssues(issueOffset + PAGE_SIZE)}>Next</button>
              </div>
            {/if}
          {:else if activeTab === "recipe"}
            {#if validation}
              <div class="recipe-cards">
                <div><strong>{validation.recipe_changes.toLocaleString()}</strong><span>recipe changes</span></div>
                <div><strong>{validation.recipe_removed.toLocaleString()}</strong><span>deduped rows</span></div>
                <div><strong>{validation.recipe_skipped.toLocaleString()}</strong><span>skipped steps</span></div>
              </div>
              <div class="empty compact">
                <strong>Audit trail is in the export.</strong>
                <p>The Audit sheet combines validation issues with changed-cell and dedupe notes from the cleansing plan, plus source hash and plan/mapping versions.</p>
                <p>Plan version {validation.plan_version} · mapping version {validation.mapping_version} · source {validation.source_sha256.slice(0, 12)}…</p>
              </div>
            {:else}
              <div class="empty compact"><strong>Validate to see recipe counts.</strong></div>
            {/if}
          {:else}
            {#if selected}
              <div class="field-detail">
                <div class="field-title">
                  <div><h3>{selected.name}</h3><p>{selected.desc}</p></div>
                  {#if onreference}
                    <button
                      class="link"
                      onclick={() => {
                        if (mappingDirty && !window.confirm("Leave the mapping panel with unsaved changes?")) return;
                        onreference?.(run.target_id, selected.name);
                      }}
                    >
                      Reference →
                    </button>
                  {/if}
                </div>
                <dl>
                  <dt>Type</dt><dd>{selected.type}</dd>
                  <dt>Length</dt><dd>{selected.len ?? "—"}</dd>
                  <dt>Decimals</dt><dd>{selected.decimals ?? "—"}</dd>
                  <dt>Table</dt><dd>{selected.table ?? "—"}{selected.length_in_table ? ` · ${selected.length_in_table}` : ""}</dd>
                  <dt>Required</dt><dd>{selected.required ? "Yes" : "No"}</dd>
                  <dt>Key</dt><dd>{contract?.keys.includes(selected.name) ? "Yes" : "No"}</dd>
                  <dt>Default</dt><dd>{fieldDefault(selected.name) || "—"}</dd>
                  <dt>Mapped source</dt><dd>{selectedSource || "—"}</dd>
                </dl>
                {#if codeValues(selected.name).length > 0}
                  <p class="detail-label">Allowed code table values</p>
                  <div class="code-values">
                    {#each codeValues(selected.name) as value}<code>{value}</code>{/each}
                  </div>
                {/if}
                {#if selected.rule}
                  <p class="detail-label">Rule</p>
                  <code>{selected.rule}</code>
                {/if}
              </div>
            {:else}
              <div class="empty compact"><strong>Select a target field.</strong></div>
            {/if}
          {/if}
        </div>
      </aside>
    </div>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 47;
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
    width: min(1240px, calc(100vw - 24px));
    height: calc(100vh - 24px);
    max-height: 900px;
    overflow: hidden;
    border: 1px solid #dce4ef;
    border-radius: 14px;
    background: #fff;
    box-shadow: 0 24px 70px rgba(15, 23, 42, 0.3);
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
    gap: 16px;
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
    font-weight: 850;
    letter-spacing: 0.13em;
    text-transform: uppercase;
  }
  h2 {
    margin: 0 0 3px;
    font-size: 19px;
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
  .link {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 7px;
    padding: 7px 10px;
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
  .close:hover {
    color: #172033;
    background: #f1f5f9;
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
  button:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .context-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 7px 10px;
    padding: 8px 18px;
    border-bottom: 1px solid #eef2f7;
    background: #fbfdff;
  }
  .ctx {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .ctx span {
    color: #94a3b8;
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .ctx-hint {
    flex-basis: 100%;
    margin: 0;
    color: #64748b;
    font-size: 12px;
  }
  .ctx input,
  .ctx select {
    width: 92px;
    padding: 4px 6px;
    border: 1px solid #dce4ef;
    border-radius: 5px;
    font-size: 12px;
  }
  .ctx select {
    width: 170px;
  }
  .ctx.small input {
    width: 58px;
  }
  .ctx-save {
    padding: 5px 8px;
    border: 1px solid #dce4ef;
    border-radius: 5px;
    color: #334155;
    background: #fff;
    font-size: 12px;
    font-weight: 650;
  }
  .ctx-sep {
    width: 1px;
    height: 28px;
    background: #e2e8f0;
  }
  .context-spacer {
    flex: 1;
  }
  .offline-chip,
  .live-chip {
    padding: 3px 7px;
    border-radius: 999px;
    color: #92400e;
    background: #fef3c7;
    font-size: 12px;
    font-weight: 700;
  }
  .live-chip {
    color: #065f46;
    background: #d1fae5;
  }
  .metadata-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 5px 18px;
    border-bottom: 1px solid #eef2f7;
    color: #475569;
    background: #f0fdf4;
    font-size: 12px;
  }
  .banner {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 8px;
    margin: 8px 18px 0;
    padding: 8px 10px;
    border-radius: 7px;
    font-size: 12px;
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
  .banner.notice {
    border: 1px solid #a7f3d0;
    color: #065f46;
    background: #ecfdf5;
  }
  .body {
    display: grid;
    grid-template-columns: minmax(0, 1.12fr) minmax(360px, 0.88fr);
    flex: 1;
    min-height: 0;
  }
  .mapping {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-right: 1px solid #e2e8f0;
  }
  .mapping-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 9px 12px 7px;
  }
  .mapping-head h3 {
    margin: 0;
    font-size: 12px;
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }
  .mapping-head p {
    margin: 2px 0 0;
    color: #94a3b8;
    font-size: 12px;
  }
  .mapping-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .search {
    width: 150px;
    padding: 5px 7px;
    border: 1px solid #dce4ef;
    border-radius: 5px;
    font-size: 12px;
  }
  .check {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: #475569;
    font-size: 12px;
  }
  .check input {
    width: auto;
  }
  .mapping-actions button {
    padding: 5px 8px;
    font-size: 12px;
  }
  .mapping-scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  .field-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }
  .field-table th {
    position: sticky;
    top: 0;
    z-index: 1;
    padding: 5px 8px;
    border-bottom: 1px solid #e2e8f0;
    color: #64748b;
    background: #f8fafc;
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.05em;
    text-align: left;
    text-transform: uppercase;
  }
  .field-table td {
    padding: 4px 8px;
    border-top: 1px solid #eef2f7;
    color: #334155;
    vertical-align: top;
  }
  .field-table tr {
    cursor: pointer;
  }
  .field-table tr:hover td {
    background: #fbfdff;
  }
  .field-table tr.selected td {
    background: #f0f7ff;
  }
  .field-table tr.missing td:first-child {
    box-shadow: inset 3px 0 0 #f59e0b;
  }
  .field-table strong {
    display: block;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 12px;
  }
  .field-table small {
    display: block;
    max-width: 260px;
    overflow: hidden;
    color: #94a3b8;
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .field-table select {
    width: 150px;
    padding: 3px 5px;
    border: 1px solid #dce4ef;
    border-radius: 4px;
    font-size: 12px;
  }
  .static-value {
    box-sizing: border-box;
    width: 150px;
    margin-top: 4px;
    padding: 3px 5px;
    border: 1px solid #dce4ef;
    border-radius: 4px;
    font-size: 12px;
  }
  .from-context {
    display: inline-block;
    padding: 4px 6px;
    color: #64748b;
    background: #f1f5f9;
    border-radius: 4px;
    font-size: 12px;
  }
  .num {
    text-align: right;
  }
  .required {
    padding: 2px 4px;
    border-radius: 999px;
    color: #92400e;
    background: #fef3c7;
    font-size: 12px;
    font-weight: 700;
  }
  .optional {
    color: #94a3b8;
    font-size: 12px;
  }
  .result {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .summary {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 5px;
    padding: 9px 10px;
  }
  .summary > div {
    padding: 5px 6px;
    border: 1px solid #e2e8f0;
    border-radius: 6px;
    background: #fff;
  }
  .summary > div.errors {
    border-color: #fecaca;
    color: #b91c1c;
    background: #fef2f2;
  }
  .summary strong,
  .summary span {
    display: block;
  }
  .summary strong {
    font-size: 12px;
  }
  .summary span {
    color: #94a3b8;
    font-size: 12px;
    text-transform: uppercase;
  }
  .tabs {
    display: flex;
    gap: 1px;
    padding: 0 10px;
    border-bottom: 1px solid #e2e8f0;
  }
  .tabs button {
    padding: 7px 8px;
    border: 0;
    border-bottom: 2px solid transparent;
    color: #64748b;
    background: transparent;
    font-size: 12px;
    font-weight: 700;
  }
  .tabs button.active {
    border-bottom-color: #2563eb;
    color: #1d4ed8;
  }
  .tabs span {
    margin-left: 3px;
    padding: 1px 4px;
    border-radius: 999px;
    background: #f1f5f9;
    font-size: 12px;
  }
  .result-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 8px 10px 12px;
  }
  .issue-head {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 5px;
    color: #94a3b8;
    font-size: 12px;
  }
  .issue-list {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .issue {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    width: 100%;
    padding: 5px 6px;
    border: 1px solid #eef2f7;
    border-left: 3px solid #f59e0b;
    border-radius: 5px;
    color: inherit;
    background: #fffdf7;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .issue.error {
    border-left-color: #ef4444;
    background: #fffafa;
  }
  .issue-sev {
    flex: 0 0 auto;
    padding: 1px 4px;
    border-radius: 999px;
    color: #92400e;
    background: #fef3c7;
    font-size: 12px;
    font-weight: 800;
    text-transform: uppercase;
  }
  .issue.error .issue-sev {
    color: #991b1b;
    background: #fee2e2;
  }
  .issue-copy {
    min-width: 0;
    flex: 1;
  }
  .issue-copy strong {
    display: block;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 12px;
  }
  .issue-copy small {
    color: #94a3b8;
    font-size: 12px;
    font-weight: 500;
  }
  .issue-message {
    display: block;
    margin: 1px 0;
    color: #64748b;
    font-size: 12px;
    line-height: 1.35;
  }
  .issue-copy code {
    display: block;
    overflow: hidden;
    color: #b45309;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .issue-kind {
    color: #94a3b8;
    font-size: 12px;
    white-space: nowrap;
  }
  .pager {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    margin-top: 6px;
    color: #64748b;
    font-size: 12px;
  }
  .pager button {
    padding: 4px 7px;
    font-size: 12px;
  }
  .empty {
    padding: 22px 16px;
    border: 1px dashed #cbd5e1;
    border-radius: 7px;
    color: #64748b;
    background: #fbfdff;
    text-align: center;
  }
  .empty.compact {
    padding: 14px;
  }
  .empty strong {
    display: block;
    margin-bottom: 3px;
    color: #172033;
    font-size: 12px;
  }
  .empty p {
    margin: 3px 0;
    font-size: 12px;
    line-height: 1.45;
  }
  .loading {
    padding: 24px;
    color: #64748b;
    font-size: 12px;
    text-align: center;
  }
  .recipe-cards {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 5px;
    margin-bottom: 7px;
  }
  .recipe-cards > div {
    padding: 6px;
    border: 1px solid #e2e8f0;
    border-radius: 6px;
  }
  .recipe-cards strong,
  .recipe-cards span {
    display: block;
  }
  .recipe-cards strong {
    font-size: 13px;
  }
  .recipe-cards span {
    color: #94a3b8;
    font-size: 12px;
    text-transform: uppercase;
  }
  .field-detail {
    padding: 2px 0;
  }
  .field-title {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }
  .field-title h3 {
    margin: 0 0 2px;
    font-size: 13px;
  }
  .field-title p {
    margin: 0;
    color: #64748b;
    font-size: 12px;
  }
  .link {
    padding: 3px 5px;
    border: 0;
    color: #2563eb;
    background: transparent;
    font-size: 12px;
  }
  dl {
    display: grid;
    grid-template-columns: 75px 1fr;
    gap: 3px 7px;
    margin: 8px 0;
    font-size: 12px;
  }
  dt {
    color: #94a3b8;
    font-weight: 700;
    text-transform: uppercase;
    font-size: 12px;
  }
  dd {
    margin: 0;
    color: #334155;
    overflow-wrap: anywhere;
  }
  .detail-label {
    margin: 7px 0 3px;
    color: #94a3b8;
    font-size: 12px;
    font-weight: 800;
    text-transform: uppercase;
  }
  .code-values {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
  }
  .code-values code {
    padding: 2px 4px;
    border-radius: 3px;
    color: #3730a3;
    background: #eef2ff;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 12px;
  }
  @media (max-width: 1000px) {
    .body {
      grid-template-columns: minmax(0, 1fr) minmax(320px, 0.9fr);
    }
    .offline-chip,
    .live-chip {
      display: none;
    }
  }
</style>
