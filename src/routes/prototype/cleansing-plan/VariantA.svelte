<script lang="ts">
  import Icon from "./Icon.svelte";
  import {
    ACTIONS,
    DEFAULT_TABLE,
    columnStats,
    coverage,
    columns,
    displayValue,
    kindLabel,
    overLengthValues,
    referenceKindLabel,
    stepSummary,
    tableColumn,
    type ConversionTable,
    type Finding,
    type PlanRun,
    type Step,
    type StepKind,
    type StepResult,
  } from "./data";

  type Props = {
    plan: Step[];
    selectedId: string;
    selectedStep: Step | undefined;
    selectedResult: StepResult | undefined;
    run: PlanRun;
    findings: Finding[];
    tables: ConversionTable[];
    planName: string;
    dirty: boolean;
    savedAt: string;
    onselect: (id: string) => void;
    ontoggle: (id: string) => void;
    onmove: (id: string, delta: number) => void;
    onremove: (id: string) => void;
    onadd: (kind: StepKind) => void;
    onsave: () => void;
    onexport: () => void;
    onopenTables: (tableId: string, column: string) => void;
    onrename: (name: string) => void;
    onupdate: (id: string, mutate: (step: Step) => void) => void;
  };

  let {
    plan,
    selectedId,
    selectedStep,
    selectedResult,
    run,
    findings,
    tables,
    planName,
    dirty,
    savedAt,
    onselect,
    ontoggle,
    onmove,
    onremove,
    onadd,
    onsave,
    onexport,
    onopenTables,
    onrename,
    onupdate,
  }: Props = $props();

  let query = $state("");
  let tab = $state<"config" | "preview">("config");
  let showAll = $state(false);

  let filteredActions = $derived(
    ACTIONS.filter((action) => {
      const needle = query.trim().toLowerCase();
      if (!needle) return true;
      return `${action.name} ${action.description} ${action.group}`.toLowerCase().includes(needle);
    }),
  );

  let groups = $derived(["Clean", "Convert", "Shape"] as const);
  let blocking = $derived(
    findings.some((finding) => finding.severity === "high")
      || plan.some((step) => step.kind === "lookup" && lengthIssuesFor(step).length > 0),
  );

  function tableFor(step: Step): ConversionTable | undefined {
    return tables.find((table) => table.id === step.params.tableId);
  }

  function coverageFor(step: Step) {
    const table = tableFor(step);
    const result = run.results[step.id];
    if (!table || !result) return null;
    return coverage(result.beforeRows, step.column, table);
  }

  function lengthIssuesFor(step: Step): string[] {
    const table = tableFor(step);
    const result = run.results[step.id];
    if (!table || !result) return [];
    return overLengthValues(table, step.column, result.beforeRows);
  }

  function statFor(step: Step) {
    const column = columns.find((entry) => entry.key === step.column);
    return columnStats(run.results[step.id]?.beforeRows ?? [], step.column);
  }

  function patchColumn(step: Step, value: string) {
    onupdate(step.id, (draft) => {
      draft.column = value;
      if (draft.kind === "lookup" && DEFAULT_TABLE[value]) {
        draft.params.tableId = DEFAULT_TABLE[value];
      }
    });
  }

  $effect(() => {
    if (!selectedId) return;
    const element = document.querySelector(`[data-step-id="${selectedId}"]`);
    element?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  });
</script>

<div class="pa">
  <header class="pa-top">
    <div class="pa-brand">
      <span class="pa-mark">M3</span>
      <div class="pa-project">
        <strong>Nordic rollout</strong>
        <small>CRS620 · Supplier master</small>
      </div>
    </div>

    <div class="pa-plan">
      <span class="pp-eyebrow">CLEANSING PLAN</span>
      <input
        class="pa-name"
        value={planName}
        oninput={(event) => onrename((event.currentTarget as HTMLInputElement).value)}
        aria-label="Cleansing plan name"
      />
      {#if dirty}<span class="pa-dirty" title="Unsaved changes"></span>{/if}
      <span class="pa-saved">{dirty ? "Unsaved" : `Saved ${savedAt}`}</span>
    </div>

    <div class="pa-top-actions">
      <button class="pp-btn pp-btn-ghost" onclick={onexport}>
        <Icon name="file" size={14} /> Export
      </button>
      <button class="pp-btn pp-btn-primary" onclick={onsave} disabled={!dirty}>
        <Icon name="save" size={14} /> Save plan
      </button>
    </div>
  </header>

  <div class="pa-body">
    <aside class="pa-palette pp-scroll">
      <div class="pa-side-head">
        <h2>Add action</h2>
        <span>{filteredActions.length}</span>
      </div>
      <label class="pa-search">
        <Icon name="search" size={13} />
        <input class="pp-input" placeholder="Search actions…" bind:value={query} />
      </label>

      {#each groups as group}
        {@const items = filteredActions.filter((action) => action.group === group)}
        {#if items.length > 0}
          <p class="pa-group">{group}</p>
          {#each items as action}
            <button class="pa-action" onclick={() => onadd(action.kind)}>
              <span class="pa-action-icon {action.kind}"><Icon name={action.kind} size={15} /></span>
              <span class="pa-action-copy">
                <strong>{action.name}</strong>
                <small>{action.description}</small>
              </span>
              <span class="pa-plus"><Icon name="plus" size={12} /></span>
            </button>
          {/each}
        {/if}
      {/each}

      <div class="pa-tables">
        <div class="pa-side-head">
          <h2>Conversion tables</h2>
          <button class="pa-link" onclick={() => onopenTables("payment-terms", "PAY_TERM")}>Manage</button>
        </div>
        {#each tables.slice(0, 3) as table}
          <button class="pa-table" onclick={() => onopenTables(table.id, tableColumn(table.id))}>
            <span class="pa-table-icon"><Icon name="table" size={14} /></span>
            <span class="pa-action-copy">
              <strong>{table.name}</strong>
              <small>{table.rows.length} mappings · {table.file}</small>
            </span>
          </button>
        {/each}
        <button class="pa-load-table" onclick={() => onopenTables("payment-terms", "PAY_TERM")}>
          <Icon name="plus" size={13} /> Load CSV table
        </button>
      </div>
    </aside>

    <main class="pa-main pp-scroll">
      <section class="pa-findings">
        <div class="pa-findings-head">
          <div>
            <p class="pp-eyebrow">INITIAL FINDINGS</p>
            <h2>{findings.length} things worth fixing</h2>
          </div>
          <button class="pa-link" onclick={() => (showAll = !showAll)}>
            {showAll ? "Show less" : `Show all ${findings.length}`}
          </button>
        </div>

        <div class="pa-chips">
          {#each (showAll ? findings : findings.slice(0, 5)) as finding}
            <button
              class="pa-chip {finding.severity}"
              class:clickable={!!finding.stepId}
              title={finding.detail}
              onclick={() => finding.stepId && onselect(finding.stepId)}
            >
              <span class="pa-dot"></span>
              <span>{finding.title}</span>
              <b>{finding.count}</b>
            </button>
          {/each}
        </div>

        <div class="pa-profile">
          <span><b>{run.rows.length + run.totalRemoved}</b> source rows</span>
          <span><b>{columns.length}</b> columns</span>
          <span><b>{plan.length}</b> actions</span>
          <span><b>{run.totalChanges}</b> cell changes</span>
          <span><b>{run.totalRemoved}</b> rows removed</span>
        </div>
      </section>

      <section class="pa-flow" aria-label="Cleansing plan pipeline">
        <div class="pa-node pa-source">
          <span class="pa-node-icon source"><Icon name="table" size={17} /></span>
          <div class="pa-step-copy">
            <strong>suppliers_raw.xlsx</strong>
            <small>Source · path + SHA-256 pinned · {run.rows.length + run.totalRemoved} rows</small>
          </div>
          <span class="pa-badge">SOURCE</span>
        </div>

        {#each plan as step, index}
          {@const result = run.results[step.id]}
          {@const cov = step.kind === "lookup" ? coverageFor(step) : null}
          {@const over = step.kind === "lookup" ? lengthIssuesFor(step) : []}
          <div class="pa-connector">
            <button title="Insert an action" onclick={() => onadd("trim")}><Icon name="plus" size={11} /></button>
          </div>
          <div
            class="pa-node pa-step"
            data-step-id={step.id}
            class:selected={step.id === selectedId}
            class:disabled={!step.enabled}
            role="button"
            tabindex="0"
            onclick={() => onselect(step.id)}
            onkeydown={(event) => {
              if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                onselect(step.id);
              }
            }}
          >
            <span class="pa-index">{String(index + 1).padStart(2, "0")}</span>
            <span class="pa-kind {step.kind}"><Icon name={step.kind} size={16} /></span>
            <span class="pa-step-copy">
              <strong>{step.label}</strong>
              <small><code>{step.column}</code><span>·</span>{stepSummary(step, tables)}</small>
            </span>
            <span class="pa-step-badges">
              {#if cov && cov.unmapped.length > 0}
                <span class="pa-badge warn"><Icon name="warning" size={11} /> {cov.unmapped.length} unmapped</span>
              {/if}
              {#if over.length > 0}
                <span class="pa-badge danger"><Icon name="warning" size={11} /> {over.length} too long</span>
              {/if}
              {#if result?.removed}
                <span class="pa-badge">{result.removed} removed</span>
              {/if}
              {#if result?.changed}
                <span class="pa-badge muted">{result.changed} cells</span>
              {/if}
            </span>
            <button
              class="pp-switch"
              class:on={step.enabled}
              role="switch"
              aria-checked={step.enabled}
              aria-label={`Enable ${step.label}`}
              onclick={(event) => {
                event.stopPropagation();
                ontoggle(step.id);
              }}
            ></button>
          </div>
        {/each}

        <div class="pa-connector"><span></span></div>
        <div class="pa-node pa-output" class:blocked={blocking}>
          <span class="pa-node-icon output" class:blocked={blocking}>
            <Icon name={blocking ? "warning" : "check"} size={17} />
          </span>
          <div class="pa-step-copy">
            <strong>Validate → CRS620 load file</strong>
            <small>
              {blocking
                ? "Resolve high findings and target-length overflows before approval"
                : `${run.rows.length} rows out · ${run.totalChanges} cell changes · src_row preserved`}
            </small>
          </div>
          <span class="pa-badge" class:ok={!blocking} class:danger={blocking}>{blocking ? "BLOCKED" : "READY"}</span>
        </div>
      </section>
    </main>

    <aside class="pa-inspector">
      {#if selectedStep}
        <div class="pa-inspector-head">
          <span class="pa-kind {selectedStep.kind}"><Icon name={selectedStep.kind} size={16} /></span>
          <div class="pa-inspector-title">
            <input
              value={selectedStep.label}
              oninput={(event) => onupdate(selectedStep.id, (step) => {
                step.label = (event.currentTarget as HTMLInputElement).value;
              })}
              aria-label="Step name"
            />
            <small>{kindLabel(selectedStep.kind)} · step {plan.findIndex((step) => step.id === selectedStep.id) + 1} of {plan.length}</small>
          </div>
          <button
            class="pp-switch"
            class:on={selectedStep.enabled}
            role="switch"
            aria-checked={selectedStep.enabled}
            aria-label="Enable step"
            onclick={() => ontoggle(selectedStep.id)}
          ></button>
        </div>

        <div class="pa-tabs">
          <button class:on={tab === "config"} onclick={() => (tab = "config")}>Configure</button>
          <button class:on={tab === "preview"} onclick={() => (tab = "preview")}>
            Preview
            {#if selectedResult?.changed}<span>{selectedResult.changed}</span>{/if}
          </button>
        </div>

        <div class="pa-inspector-body pp-scroll">
          {#if tab === "config"}
            {@const columnDef = columns.find((column) => column.key === selectedStep.column)}
            <div class="pa-field">
              <label for="pa-column">Column</label>
              <select
                id="pa-column"
                class="pp-select"
                value={selectedStep.column}
                onchange={(event) => patchColumn(selectedStep, (event.currentTarget as HTMLSelectElement).value)}
              >
                {#each columns as column}
                  <option value={column.key}>{column.key} · {column.label}</option>
                {/each}
              </select>
              <p class="pa-hint">
                <code>{columnDef?.m3 ?? "—"}</code> · {columnDef?.file ?? "—"} · {columnDef?.program ?? "—"}
                {#if columnDef?.maxLength} · length {columnDef.maxLength}{/if}
                · {statFor(selectedStep).distinct} distinct values
              </p>
              <p class="pa-hint">
                {columnDef?.origin ?? "Origin not recorded"}
                {#if columnDef?.reference} · reference {columnDef.reference}{/if}
              </p>
            </div>

            {#if selectedStep.kind === "trim"}
              <div class="pa-field">
                <span class="pa-label">Trim</span>
                <div class="pp-seg">
                  <button class:on={selectedStep.params.mode !== "leading" && selectedStep.params.mode !== "trailing"} onclick={() => onupdate(selectedStep.id, (step) => { step.params.mode = "both"; })}>Both ends</button>
                  <button class:on={selectedStep.params.mode === "leading"} onclick={() => onupdate(selectedStep.id, (step) => { step.params.mode = "leading"; })}>Leading</button>
                  <button class:on={selectedStep.params.mode === "trailing"} onclick={() => onupdate(selectedStep.id, (step) => { step.params.mode = "trailing"; })}>Trailing</button>
                </div>
              </div>
              <label class="pa-check">
                <input
                  type="checkbox"
                  checked={selectedStep.params.collapse ?? false}
                  onchange={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.collapse = (event.currentTarget as HTMLInputElement).checked;
                  })}
                />
                Collapse repeated inner spaces
              </label>

            {:else if selectedStep.kind === "case"}
              <div class="pa-field">
                <span class="pa-label">Letter case</span>
                <div class="pp-seg">
                  <button class:on={selectedStep.params.case === "upper"} onclick={() => onupdate(selectedStep.id, (step) => { step.params.case = "upper"; })}>UPPER</button>
                  <button class:on={selectedStep.params.case === "lower"} onclick={() => onupdate(selectedStep.id, (step) => { step.params.case = "lower"; })}>lower</button>
                  <button class:on={selectedStep.params.case === "title"} onclick={() => onupdate(selectedStep.id, (step) => { step.params.case = "title"; })}>Proper</button>
                </div>
              </div>
              {#if selectedStep.params.case === "title"}
                <p class="pa-hint">Keeps known abbreviations: LTD, AB, GMBH, INC. Everything else becomes Title Case.</p>
              {/if}

            {:else if selectedStep.kind === "replace"}
              <div class="pa-field">
                <label for="pa-find">Find</label>
                <input
                  id="pa-find"
                  class="pp-input"
                  value={selectedStep.params.find ?? ""}
                  oninput={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.find = (event.currentTarget as HTMLInputElement).value;
                  })}
                />
              </div>
              <div class="pa-field">
                <label for="pa-replace">Replace with</label>
                <input
                  id="pa-replace"
                  class="pp-input"
                  placeholder="Leave blank to remove"
                  value={selectedStep.params.replace ?? ""}
                  oninput={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.replace = (event.currentTarget as HTMLInputElement).value;
                  })}
                />
              </div>
              <label class="pa-check">
                <input
                  type="checkbox"
                  checked={selectedStep.params.wholeCell ?? false}
                  onchange={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.wholeCell = (event.currentTarget as HTMLInputElement).checked;
                  })}
                />
                Only when the whole cell matches
              </label>

            {:else if selectedStep.kind === "truncate"}
              <div class="pa-field">
                <label for="pa-length">Maximum length</label>
                <input
                  id="pa-length"
                  class="pp-input"
                  type="number"
                  min="1"
                  max="240"
                  value={selectedStep.params.length ?? 40}
                  oninput={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.length = Number((event.currentTarget as HTMLInputElement).value) || 40;
                  })}
                />
                <p class="pa-hint">Target field allows {columnDef?.maxLength ?? "—"} characters. {statFor(selectedStep).maxLength} is the longest source value.</p>
              </div>

            {:else if selectedStep.kind === "lookup"}
              {@const table = tableFor(selectedStep)}
              {@const cov = coverageFor(selectedStep)}
              {@const over = lengthIssuesFor(selectedStep)}
              <div class="pa-field">
                <label for="pa-table">Conversion table</label>
                <select
                  id="pa-table"
                  class="pp-select"
                  value={selectedStep.params.tableId ?? ""}
                  onchange={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.tableId = (event.currentTarget as HTMLSelectElement).value;
                  })}
                >
                  {#each tables as entry}<option value={entry.id}>{entry.name} · {entry.rows.length} rows</option>{/each}
                </select>
              </div>

              {#if table}
                <div class="pa-source">
                  <span class="pa-source-kind {table.source.kind}">{referenceKindLabel(table.source.kind)}</span>
                  <span class="pa-source-label">{table.source.label}</span>
                  <span class="pa-source-confidence {table.source.confidence}">{table.source.confidence}</span>
                </div>
                {#if table.source.note}<p class="pa-hint">{table.source.note}</p>{/if}
              {/if}

              {#if cov && table}
                <div class="pa-coverage">
                  <div class="pa-cov-head">
                    <span>Coverage for <code>{selectedStep.column}</code></span>
                    <strong>{cov.mapped}/{cov.total} · {cov.percent}%</strong>
                  </div>
                  <div class="pa-cov-bar"><span class:partial={cov.percent < 100} style={`width:${cov.percent}%`}></span></div>
                </div>
                {#if cov.unmapped.length > 0}
                  <div class="pa-warning">
                    <Icon name="warning" size={14} />
                    <div>
                      <strong>{cov.unmapped.length} value{cov.unmapped.length === 1 ? "" : "s"} not covered</strong>
                      <p>{cov.unmapped.join(", ")}</p>
                      <button class="pa-link" onclick={() => onopenTables(selectedStep.params.tableId ?? "countries", selectedStep.column)}>Review table and add mappings</button>
                    </div>
                  </div>
                {/if}
                {#if over.length > 0}
                  <div class="pa-warning danger">
                    <Icon name="warning" size={14} />
                    <div>
                      <strong>Block approval: {over.length} mapped value{over.length === 1 ? "" : "s"} exceed the target length</strong>
                      <p>{over.join(", ")} · {columnDef?.m3} allows {columnDef?.maxLength} characters. Approval stays blocked until this is resolved.</p>
                      <button class="pa-link" onclick={() => onopenTables(selectedStep.params.tableId ?? "countries", selectedStep.column)}>Review mapping</button>
                    </div>
                  </div>
                {/if}
              {/if}

              <div class="pa-field">
                <label for="pa-fallback">When no mapping matches</label>
                <select
                  id="pa-fallback"
                  class="pp-select"
                  value={selectedStep.params.fallback ?? "keep"}
                  onchange={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.fallback = (event.currentTarget as HTMLSelectElement).value as "keep" | "blank" | "block";
                  })}
                >
                  <option value="keep">Keep the original value</option>
                  <option value="blank">Set the value blank</option>
                  <option value="block">Block validation</option>
                </select>
              </div>

            {:else if selectedStep.kind === "pattern"}
              <div class="pa-field">
                <label for="pa-format">Target pattern</label>
                <select
                  id="pa-format"
                  class="pp-select"
                  value={selectedStep.params.format ?? "e164"}
                  onchange={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.format = (event.currentTarget as HTMLSelectElement).value as "e164" | "digits";
                  })}
                >
                  <option value="e164">E.164 phone · +15550102000</option>
                  <option value="digits">Digits only · 15550102000</option>
                </select>
                <p class="pa-hint">{findings.find((finding) => finding.column === selectedStep.column)?.count ?? 0} distinct value shapes detected. The step proposes one target shape and shows every value it cannot convert.</p>
              </div>

            {:else if selectedStep.kind === "fill"}
              <div class="pa-field">
                <label for="pa-fill">Fill value</label>
                <input
                  id="pa-fill"
                  class="pp-input"
                  value={selectedStep.params.value ?? ""}
                  oninput={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.value = (event.currentTarget as HTMLInputElement).value;
                  })}
                />
                <p class="pa-hint">Filling a mandatory field with a placeholder can still fail metadata validation. Use this for genuinely optional fields.</p>
              </div>

            {:else if selectedStep.kind === "dedupe"}
              <div class="pa-field">
                <span class="pa-label">Keep</span>
                <div class="pp-seg">
                  <button class:on={selectedStep.params.keep !== "last"} onclick={() => onupdate(selectedStep.id, (step) => { step.params.keep = "first"; })}>First row</button>
                  <button class:on={selectedStep.params.keep === "last"} onclick={() => onupdate(selectedStep.id, (step) => { step.params.keep = "last"; })}>Last row</button>
                </div>
                <p class="pa-hint">Deduplication runs after earlier steps, so trimming happens before keys are compared. {selectedResult?.removed ?? 0} row{selectedResult?.removed === 1 ? "" : "s"} would be removed now.</p>
              </div>
            {/if}

            <div class="pa-field">
              <label for="pa-note">Step notes</label>
              <textarea
                id="pa-note"
                class="pp-textarea"
                rows="3"
                placeholder="Why this rule exists, or who asked for it."
                value={selectedStep.note ?? ""}
                oninput={(event) => onupdate(selectedStep.id, (step) => {
                  step.note = (event.currentTarget as HTMLTextAreaElement).value;
                })}
              ></textarea>
            </div>
          {:else}
            <div class="pa-preview">
              <div class="pa-preview-head">
                <span><b>{selectedResult?.changed ?? 0}</b> cells changed</span>
                <span><b>{selectedResult?.removed ?? 0}</b> rows removed</span>
                <span><b>{selectedResult?.unmapped.length ?? 0}</b> unmapped</span>
              </div>

              {#if selectedResult && selectedResult.changes.length > 0}
                <table>
                  <thead><tr><th>src_row</th><th>Before</th><th>After</th></tr></thead>
                  <tbody>
                    {#each selectedResult.changes.slice(0, 8) as change}
                      <tr>
                        <td class="pa-row">{change.src_row}</td>
                        <td class="pa-before">{displayValue(change.before)}</td>
                        <td class="pa-after">{displayValue(change.after)}</td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
                {#if selectedResult.changes.length > 8}
                  <p class="pa-hint">Showing 8 of {selectedResult.changes.length} changes.</p>
                {/if}
              {:else if selectedResult && selectedResult.removedRows.length > 0}
                <p class="pa-hint">Rows removed from the plan:</p>
                <div class="pa-removed">
                  {#each selectedResult.removedRows as row}
                    <span>src_row {row.src_row} · <code>{displayValue(row[selectedStep.column] ?? "")}</code></span>
                  {/each}
                </div>
              {:else}
                <div class="pa-empty">No values change with the current settings.</div>
              {/if}
            </div>
          {/if}
        </div>

        <div class="pa-inspector-foot">
          <button class="pp-btn-icon" title="Move earlier" onclick={() => onmove(selectedStep.id, -1)}><Icon name="arrow-up" size={13} /></button>
          <button class="pp-btn-icon" title="Move later" onclick={() => onmove(selectedStep.id, 1)}><Icon name="arrow-down" size={13} /></button>
          <span>{plan.findIndex((step) => step.id === selectedStep.id) + 1} / {plan.length}</span>
          <button class="pa-remove" onclick={() => onremove(selectedStep.id)}>Remove</button>
        </div>
      {:else}
        <div class="pa-empty">Select an action in the plan to configure it.</div>
      {/if}
    </aside>
  </div>
</div>

<style>
  .pa {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
    background: var(--pp-bg);
  }
  .pa-top {
    display: flex;
    align-items: center;
    gap: 22px;
    min-height: 58px;
    padding: 0 20px;
    border-bottom: 1px solid var(--pp-line);
    background: #fff;
  }
  .pa-brand {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 210px;
  }
  .pa-mark {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 9px;
    color: #fff;
    background: linear-gradient(135deg, #2563eb, #1e40af);
    font-size: 11px;
    font-weight: 850;
    letter-spacing: -0.02em;
    box-shadow: 0 4px 10px rgba(37, 99, 235, 0.25);
  }
  .pa-project strong,
  .pa-project small {
    display: block;
  }
  .pa-project strong {
    font-size: 12px;
    letter-spacing: -0.01em;
  }
  .pa-project small {
    margin-top: 2px;
    color: var(--pp-muted);
    font-size: 9.5px;
  }
  .pa-plan {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    margin: 0 auto;
  }
  .pa-name {
    width: 206px;
    padding: 5px 7px;
    border: 1px solid transparent;
    border-radius: 6px;
    color: var(--pp-ink);
    background: transparent;
    font-size: 13px;
    font-weight: 700;
    letter-spacing: -0.01em;
  }
  .pa-name:hover,
  .pa-name:focus {
    border-color: var(--pp-line);
    outline: 0;
    background: #fbfdff;
  }
  .pa-dirty {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #f59e0b;
    box-shadow: 0 0 0 3px #fef3c7;
  }
  .pa-saved {
    color: var(--pp-faint);
    font-size: 9.5px;
    white-space: nowrap;
  }
  .pa-top-actions {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .pa-body {
    display: grid;
    grid-template-columns: 250px minmax(0, 1fr) 324px;
    min-height: 0;
    flex: 1;
  }
  .pa-palette {
    overflow: auto;
    padding: 14px 12px 24px;
    border-right: 1px solid var(--pp-line);
    background: #fbfdff;
  }
  .pa-side-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 8px;
  }
  .pa-side-head h2 {
    margin: 0;
    color: var(--pp-muted);
    font-size: 9px;
    font-weight: 850;
    letter-spacing: 0.11em;
    text-transform: uppercase;
  }
  .pa-side-head > span {
    color: var(--pp-faint);
    font-size: 9px;
  }
  .pa-search {
    position: relative;
    display: block;
    margin-bottom: 4px;
    color: var(--pp-faint);
  }
  .pa-search :global(svg) {
    position: absolute;
    top: 8px;
    left: 8px;
    pointer-events: none;
  }
  .pa-search input {
    padding-left: 26px;
    font-size: 11px;
  }
  .pa-group {
    margin: 15px 2px 5px;
    color: var(--pp-faint);
    font-size: 8.5px;
    font-weight: 850;
    letter-spacing: 0.12em;
    text-transform: uppercase;
  }
  .pa-action {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    width: 100%;
    padding: 7px 6px;
    border: 1px solid transparent;
    border-radius: 8px;
    color: var(--pp-ink);
    background: transparent;
    text-align: left;
  }
  .pa-action:hover {
    border-color: var(--pp-line);
    background: #fff;
  }
  .pa-action-icon {
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    width: 27px;
    height: 27px;
    border-radius: 7px;
    color: var(--pp-brand);
    background: #e8f0ff;
  }
  .pa-action-icon.lookup,
  .pa-action-icon.pattern {
    color: var(--pp-purple);
    background: #f1eafe;
  }
  .pa-action-icon.truncate,
  .pa-action-icon.dedupe {
    color: #b45309;
    background: #fef3c7;
  }
  .pa-action-icon.fill {
    color: #047857;
    background: #d1fae5;
  }
  .pa-action-copy {
    min-width: 0;
    flex: 1;
  }
  .pa-action-copy strong,
  .pa-action-copy small {
    display: block;
  }
  .pa-action-copy strong {
    font-size: 10.5px;
    font-weight: 700;
  }
  .pa-action-copy small {
    margin-top: 2px;
    color: var(--pp-muted);
    font-size: 9px;
    line-height: 1.4;
  }
  .pa-plus {
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    width: 20px;
    height: 20px;
    margin-top: 2px;
    border-radius: 5px;
    color: var(--pp-faint);
    background: #f1f5f9;
    opacity: 0;
  }
  .pa-action:hover .pa-plus {
    opacity: 1;
  }
  .pa-tables {
    margin-top: 20px;
    padding-top: 12px;
    border-top: 1px solid var(--pp-line);
  }
  .pa-table {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 6px;
    border: 1px solid transparent;
    border-radius: 8px;
    color: var(--pp-ink);
    background: transparent;
    text-align: left;
  }
  .pa-table:hover {
    border-color: var(--pp-line);
    background: #fff;
  }
  .pa-table-icon {
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    width: 27px;
    height: 27px;
    border-radius: 7px;
    color: var(--pp-purple);
    background: #f1eafe;
  }
  .pa-load-table {
    display: flex;
    align-items: center;
    gap: 7px;
    width: 100%;
    margin-top: 7px;
    padding: 7px 8px;
    border: 1px dashed #c7d2e1;
    border-radius: 8px;
    color: var(--pp-muted);
    background: transparent;
    font-size: 10px;
    font-weight: 650;
  }
  .pa-load-table:hover {
    border-color: #93c5fd;
    color: var(--pp-brand);
    background: #f8fbff;
  }
  .pa-link {
    padding: 0;
    border: 0;
    color: var(--pp-brand);
    background: transparent;
    font-size: 9.5px;
    font-weight: 650;
  }
  .pa-link:hover {
    text-decoration: underline;
  }
  .pa-main {
    min-width: 0;
    overflow: auto;
    padding: 16px 24px 40px;
  }
  .pa-findings {
    max-width: 820px;
    margin: 0 auto 16px;
    padding: 13px 15px;
    border: 1px solid var(--pp-line);
    border-radius: 12px;
    background: #fff;
    box-shadow: 0 4px 14px rgba(15, 23, 42, 0.03);
  }
  .pa-findings-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
  }
  .pa-findings-head h2 {
    margin: 3px 0 0;
    font-size: 14px;
    letter-spacing: -0.01em;
  }
  .pa-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin-top: 10px;
  }
  .pa-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 8px;
    border: 1px solid var(--pp-line);
    border-radius: 999px;
    color: var(--pp-ink);
    background: #fff;
    font-size: 9.5px;
  }
  .pa-chip.clickable:hover {
    border-color: #93c5fd;
    background: #f8fbff;
  }
  .pa-chip.high {
    border-color: #fecaca;
    background: #fffafa;
  }
  .pa-chip.medium {
    border-color: #fde68a;
    background: #fffdf5;
  }
  .pa-chip b {
    display: inline-grid;
    place-items: center;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 99px;
    color: var(--pp-muted);
    background: #f1f5f9;
    font-size: 8.5px;
  }
  .pa-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #94a3b8;
  }
  .pa-chip.high .pa-dot {
    background: #ef4444;
  }
  .pa-chip.medium .pa-dot {
    background: #f59e0b;
  }
  .pa-profile {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
    margin-top: 10px;
    padding-top: 9px;
    border-top: 1px solid var(--pp-line-soft);
    color: var(--pp-muted);
    font-size: 9.5px;
  }
  .pa-profile b {
    color: var(--pp-ink);
  }
  .pa-flow {
    max-width: 820px;
    margin: 0 auto;
  }
  .pa-node {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 10px 12px;
    border: 1px solid var(--pp-line);
    border-radius: 11px;
    background: #fff;
    box-shadow: 0 2px 5px rgba(15, 23, 42, 0.025);
  }
  .pa-source,
  .pa-output {
    border-color: #c7d2fe;
    background: linear-gradient(135deg, #f5f8ff, #fff 65%);
  }
  .pa-output {
    border-color: #a7f3d0;
    background: linear-gradient(135deg, #f0fdf7, #fff 65%);
  }
  .pa-output.blocked {
    border-color: #fecaca;
    background: linear-gradient(135deg, #fff7f7, #fff 65%);
  }
  .pa-step {
    cursor: pointer;
    transition: 0.14s ease;
  }
  .pa-step:hover {
    border-color: #b9c7d8;
    box-shadow: 0 5px 14px rgba(15, 23, 42, 0.06);
  }
  .pa-step.selected {
    border-color: #60a5fa;
    box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.12), 0 5px 14px rgba(15, 23, 42, 0.05);
  }
  .pa-step.disabled {
    opacity: 0.55;
  }
  .pa-index {
    width: 17px;
    color: var(--pp-faint);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 8.5px;
    text-align: right;
  }
  .pa-kind,
  .pa-node-icon {
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    width: 31px;
    height: 31px;
    border-radius: 8px;
    color: var(--pp-brand);
    background: #e8f0ff;
  }
  .pa-kind.lookup,
  .pa-kind.pattern {
    color: var(--pp-purple);
    background: #f1eafe;
  }
  .pa-kind.truncate,
  .pa-kind.dedupe {
    color: #b45309;
    background: #fef3c7;
  }
  .pa-kind.fill {
    color: #047857;
    background: #d1fae5;
  }
  .pa-node-icon.source {
    color: #1d4ed8;
    background: #e0e7ff;
  }
  .pa-node-icon.output {
    color: #047857;
    background: #d1fae5;
  }
  .pa-node-icon.blocked {
    color: #b91c1c;
    background: #fee2e2;
  }
  .pa-step-copy {
    min-width: 0;
    flex: 1;
  }
  .pa-step-copy strong,
  .pa-step-copy small {
    display: block;
  }
  .pa-step-copy strong {
    overflow: hidden;
    font-size: 11.5px;
    font-weight: 700;
    letter-spacing: -0.005em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pa-step-copy small {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 2px;
    overflow: hidden;
    color: var(--pp-muted);
    font-size: 9.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pa-step-copy small code {
    color: var(--pp-brand-dark);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 9px;
    font-weight: 650;
  }
  .pa-step-badges {
    display: flex;
    flex: 0 0 auto;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 4px;
    max-width: 190px;
  }
  .pa-badge {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 3px 6px;
    border-radius: 999px;
    color: #475569;
    background: #f1f5f9;
    font-size: 8.5px;
    font-weight: 650;
    white-space: nowrap;
  }
  .pa-badge.warn {
    color: #92400e;
    background: #fef3c7;
  }
  .pa-badge.danger {
    color: #991b1b;
    background: #fee2e2;
  }
  .pa-badge.muted {
    color: var(--pp-muted);
    background: #f8fafc;
  }
  .pa-badge.ok {
    color: #047857;
    background: #d1fae5;
  }
  .pa-connector {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    height: 20px;
  }
  .pa-connector::before {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 50%;
    width: 1px;
    background: #d5deea;
    content: "";
  }
  .pa-connector span {
    position: relative;
    width: 1px;
    height: 100%;
    background: #d5deea;
  }
  .pa-connector button {
    position: relative;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 17px;
    height: 17px;
    border: 1px solid #d5deea;
    border-radius: 50%;
    color: var(--pp-faint);
    background: var(--pp-bg);
    opacity: 0;
    transition: 0.12s ease;
  }
  .pa-connector:hover button {
    opacity: 1;
  }
  .pa-connector button:hover {
    border-color: #93c5fd;
    color: var(--pp-brand);
    background: #fff;
  }
  .pa-inspector {
    display: flex;
    flex-direction: column;
    min-height: 0;
    border-left: 1px solid var(--pp-line);
    background: #fff;
  }
  .pa-inspector-head {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 13px 15px;
    border-bottom: 1px solid var(--pp-line-soft);
  }
  .pa-inspector-title {
    min-width: 0;
    flex: 1;
  }
  .pa-inspector-title input {
    width: 100%;
    padding: 2px 0;
    border: 0;
    color: var(--pp-ink);
    background: transparent;
    font-size: 12px;
    font-weight: 750;
    letter-spacing: -0.01em;
  }
  .pa-inspector-title input:focus {
    outline: 0;
  }
  .pa-inspector-title small {
    display: block;
    margin-top: 2px;
    color: var(--pp-faint);
    font-size: 9px;
  }
  .pa-tabs {
    display: flex;
    gap: 3px;
    padding: 7px 14px;
    border-bottom: 1px solid var(--pp-line-soft);
    background: #fbfdff;
  }
  .pa-tabs button {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 5px 8px;
    border: 0;
    border-radius: 6px;
    color: var(--pp-muted);
    background: transparent;
    font-size: 10px;
    font-weight: 650;
  }
  .pa-tabs button.on {
    color: var(--pp-ink);
    background: #fff;
    box-shadow: 0 1px 3px rgba(15, 23, 42, 0.1);
  }
  .pa-tabs button span {
    display: inline-grid;
    place-items: center;
    min-width: 15px;
    height: 15px;
    padding: 0 3px;
    border-radius: 99px;
    color: var(--pp-brand-dark);
    background: #e8f0ff;
    font-size: 8px;
  }
  .pa-inspector-body {
    flex: 1;
    overflow: auto;
    padding: 14px 15px 20px;
  }
  .pa-field {
    margin-bottom: 14px;
  }
  .pa-field > label,
  .pa-field > .pa-label {
    display: block;
    margin-bottom: 5px;
    color: var(--pp-muted);
    font-size: 8.5px;
    font-weight: 800;
    letter-spacing: 0.09em;
    text-transform: uppercase;
  }
  .pa-hint {
    margin: 5px 0 0;
    color: var(--pp-faint);
    font-size: 9px;
    line-height: 1.5;
  }
  .pa-hint code {
    color: var(--pp-brand-dark);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 8.5px;
  }
  .pa-check {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    margin: 6px 0 14px;
    color: var(--pp-ink);
    font-size: 10px;
    line-height: 1.4;
  }
  .pa-check input {
    margin: 1px 0 0;
    accent-color: var(--pp-brand);
  }
  .pa-source {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    margin: 8px 0 4px;
    padding: 7px 8px;
    border: 1px solid #dbeafe;
    border-radius: 8px;
    background: #f8fbff;
  }
  .pa-source-kind {
    padding: 2px 5px;
    border-radius: 999px;
    color: #1d4ed8;
    background: #e0edff;
    font-size: 7.5px;
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .pa-source-kind.csytab {
    color: #6d28d9;
    background: #f1eafe;
  }
  .pa-source-kind.csv {
    color: #b45309;
    background: #fef3c7;
  }
  .pa-source-label {
    min-width: 0;
    flex: 1;
    overflow: hidden;
    color: var(--pp-ink);
    font-size: 8.5px;
    font-weight: 650;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pa-source-confidence {
    font-size: 7.5px;
    font-weight: 700;
  }
  .pa-source-confidence.metadata {
    color: var(--pp-green);
  }
  .pa-source-confidence.candidate {
    color: var(--pp-amber);
  }
  .pa-source-confidence.custom {
    color: #b45309;
  }
  .pa-coverage {
    margin: 8px 0 10px;
    padding: 9px 10px;
    border: 1px solid var(--pp-line);
    border-radius: 8px;
    background: #fbfdff;
  }
  .pa-cov-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    color: var(--pp-muted);
    font-size: 9px;
  }
  .pa-cov-head code {
    color: var(--pp-brand-dark);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 8.5px;
  }
  .pa-cov-head strong {
    color: var(--pp-ink);
    font-size: 9px;
  }
  .pa-cov-bar {
    height: 5px;
    margin-top: 7px;
    overflow: hidden;
    border-radius: 99px;
    background: #e6edf7;
  }
  .pa-cov-bar span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: #10b981;
  }
  .pa-cov-bar span.partial {
    background: #f59e0b;
  }
  .pa-warning {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    margin: 8px 0 12px;
    padding: 9px 10px;
    border: 1px solid #fde68a;
    border-radius: 8px;
    color: #92400e;
    background: #fffbeb;
    font-size: 9.5px;
    line-height: 1.45;
  }
  .pa-warning.danger {
    border-color: #fecaca;
    color: #991b1b;
    background: #fff7f7;
  }
  .pa-warning.danger .pa-link {
    color: #991b1b;
  }
  .pa-warning strong {
    display: block;
    font-size: 9.5px;
  }
  .pa-warning p {
    margin: 3px 0 4px;
    word-break: break-word;
  }
  .pa-warning .pa-link {
    color: #92400e;
    font-size: 9px;
    text-decoration: underline;
  }
  .pa-preview-head {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-bottom: 8px;
    color: var(--pp-muted);
    font-size: 9px;
  }
  .pa-preview-head b {
    color: var(--pp-ink);
  }
  .pa-preview table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
    font-size: 9.5px;
  }
  .pa-preview th {
    padding: 5px 4px;
    border-bottom: 1px solid var(--pp-line);
    color: var(--pp-faint);
    font-size: 8px;
    font-weight: 800;
    letter-spacing: 0.07em;
    text-align: left;
    text-transform: uppercase;
  }
  .pa-preview th:first-child {
    width: 42px;
  }
  .pa-preview td {
    padding: 6px 4px;
    border-bottom: 1px solid var(--pp-line-soft);
    vertical-align: top;
    word-break: break-word;
  }
  .pa-row {
    color: var(--pp-faint);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 8.5px;
  }
  .pa-before {
    color: var(--pp-muted);
    white-space: pre-wrap;
  }
  .pa-after {
    color: var(--pp-ink);
    background: #f0fdf7;
    font-weight: 600;
    white-space: pre-wrap;
  }
  .pa-removed {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--pp-muted);
    font-size: 9px;
  }
  .pa-removed code {
    color: var(--pp-ink);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  }
  .pa-inspector-foot {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 9px 14px;
    border-top: 1px solid var(--pp-line-soft);
    color: var(--pp-faint);
    font-size: 9px;
  }
  .pa-inspector-foot span {
    margin-left: 4px;
  }
  .pa-remove {
    margin-left: auto;
    padding: 4px 2px;
    border: 0;
    color: #b91c1c;
    background: transparent;
    font-size: 9px;
    font-weight: 650;
  }
  .pa-remove:hover {
    text-decoration: underline;
  }
  .pa-empty {
    padding: 30px 10px;
    color: var(--pp-faint);
    font-size: 10px;
    text-align: center;
  }
  @media (max-width: 1120px) {
    .pa-body {
      grid-template-columns: 220px minmax(0, 1fr) 292px;
    }
    .pa-plan .pp-eyebrow,
    .pa-saved {
      display: none;
    }
  }
  @media (max-width: 1200px) {
    .pa-step {
      flex-wrap: wrap;
      row-gap: 4px;
    }
    .pa-step .pp-switch {
      order: 4;
    }
    .pa-step-badges {
      order: 5;
      flex-basis: 100%;
      max-width: none;
      justify-content: flex-start;
      padding-left: 68px;
    }
  }
</style>
