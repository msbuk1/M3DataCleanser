<script lang="ts">
  import Icon from "./Icon.svelte";
  import {
    ACTIONS,
    applyValue,
    columnStats,
    columns,
    conversionTables,
    coverage,
    displayValue,
    kindLabel,
    overLengthValues,
    rawRows,
    referenceKindLabel,
    stepSummary,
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
    onadd: (kind: StepKind, column?: string) => void;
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

  let activeColumn = $state("NAME");
  let addOpen = $state(false);

  let activeDef = $derived(columns.find((column) => column.key === activeColumn) ?? columns[0]);
  let columnSteps = $derived(plan.filter((step) => step.column === activeColumn && step.kind !== "dedupe"));
  let tableActions = $derived(plan.filter((step) => step.kind === "dedupe"));
  let columnFindings = $derived(findings.filter((finding) => finding.column === activeColumn));
  let stats = $derived(columnStats(rawRows, activeColumn));
  let activeSelected = $derived(
    selectedStep && selectedStep.column === activeColumn ? selectedStep : columnSteps[0],
  );
  let activeSelectedResult = $derived(activeSelected ? run.results[activeSelected.id] : undefined);
  let activeSelectedTable = $derived(
    activeSelected?.kind === "lookup" ? tables.find((table) => table.id === activeSelected?.params.tableId) : undefined,
  );
  let activeSelectedOver = $derived(
    activeSelected?.kind === "lookup" ? lengthIssuesFor(activeSelected) : [],
  );
  let highFindings = $derived(findings.filter((finding) => finding.severity === "high").length);

  let trace = $derived.by(() => {
    const steps = columnSteps;
    return rawRows.map((row) => {
      const raw = row[activeColumn] ?? "";
      const values = [raw];
      let current = raw;
      for (const step of steps) {
        if (!step.enabled) {
          values.push(current);
          continue;
        }
        current = applyValue(step, current, conversionTables);
        values.push(current);
      }
      return { src_row: row.src_row, values, changed: current !== raw };
    });
  });

  let changedCount = $derived(trace.filter((row) => row.changed).length);

  function coverageFor(step: Step) {
    const table = tables.find((entry) => entry.id === step.params.tableId);
    const result = run.results[step.id];
    if (!table || !result) return null;
    return coverage(result.beforeRows, step.column, table);
  }

  function lengthIssuesFor(step: Step): string[] {
    const table = tables.find((entry) => entry.id === step.params.tableId);
    const result = run.results[step.id];
    if (!table || !result) return [];
    return overLengthValues(table, step.column, result.beforeRows);
  }

  function actionName(kind: StepKind | undefined): string {
    return ACTIONS.find((action) => action.kind === kind)?.name ?? "action";
  }

  function selectColumn(key: string) {
    activeColumn = key;
    addOpen = false;
    const first = plan.find((step) => step.column === key && step.kind !== "dedupe");
    if (first) onselect(first.id);
  }

  function addAction(kind: StepKind) {
    onadd(kind, activeColumn);
    addOpen = false;
  }
</script>

<div class="pc">
  <header class="pc-top">
    <div class="pc-brand">
      <span class="pc-mark">M3</span>
      <div>
        <strong>Nordic rollout</strong>
        <small>CRS620 · Supplier master</small>
      </div>
    </div>
    <div class="pc-plan">
      <span class="pp-eyebrow">COLUMN MATRIX</span>
      <input
        class="pc-name"
        value={planName}
        oninput={(event) => onrename((event.currentTarget as HTMLInputElement).value)}
        aria-label="Cleansing plan name"
      />
      {#if dirty}<span class="pc-dirty"></span>{/if}
      <span class="pc-saved">{dirty ? "Unsaved" : `Saved ${savedAt}`}</span>
    </div>
    <div class="pc-top-actions">
      <button class="pp-btn pp-btn-ghost" onclick={onexport}><Icon name="file" size={14} /> Export</button>
      <button class="pp-btn pp-btn-primary" onclick={onsave} disabled={!dirty}><Icon name="save" size={14} /> Save plan</button>
    </div>
  </header>

  <div class="pc-body">
    <aside class="pc-columns pp-scroll">
      <div class="pc-side-head">
        <h2>Columns</h2>
        <span>{columns.length}</span>
      </div>
      {#each columns as column}
        {@const stat = columnStats(rawRows, column.key)}
        {@const issues = findings.filter((finding) => finding.column === column.key)}
        <button class:active={column.key === activeColumn} onclick={() => selectColumn(column.key)}>
          <span class="pc-col-main">
            <span class="pc-col-key">{column.key}</span>
            <span class="pc-col-label">{column.label}</span>
          </span>
          <span class="pc-col-meta">
            <code>{column.m3}</code>
            <span>{stat.distinct} values</span>
            {#if stat.blanks > 0}<span class="warn">{stat.blanks} blank</span>{/if}
          </span>
          {#if issues.length > 0}
            <span class="pc-col-badge">{issues.length}</span>
          {/if}
        </button>
      {/each}
    </aside>

    <main class="pc-main pp-scroll">
      <section class="pc-head">
        <div class="pc-head-copy">
          <p class="pp-eyebrow">COLUMN RECIPE</p>
          <h2>{activeColumn} <span>· {activeDef.label}</span></h2>
          <p>
            <code>{activeDef.m3}</code> · {activeDef.file} · {activeDef.program}
            {#if activeDef.maxLength} · length {activeDef.maxLength}{/if}
            {#if activeDef.mandatory} · required{/if}
          </p>
          <p class="pc-origin">
            {activeDef.origin}
            {#if activeDef.reference} · reference <strong>{activeDef.reference}</strong>{/if}
          </p>
        </div>
        <div class="pc-stats">
          <div><b>{stats.distinct}</b><span>distinct</span></div>
          <div><b>{stats.blanks}</b><span>blank</span></div>
          <div><b>{changedCount}</b><span>rows changed</span></div>
          <div><b>{columnSteps.length}</b><span>actions</span></div>
        </div>
      </section>

      <section class="pc-chain-wrap">
        <div class="pc-section-head">
          <div>
            <p class="pp-eyebrow">ORDERED ACTIONS</p>
            <h3>Recipe for {activeColumn}</h3>
          </div>
          <button class="pc-add-inline" onclick={() => (addOpen = !addOpen)}>
            <Icon name="plus" size={13} /> Add action
          </button>
        </div>

        <div class="pc-chain pp-scroll">
          {#each columnSteps as step, index}
            {@const result = run.results[step.id]}
            {@const cov = step.kind === "lookup" ? coverageFor(step) : null}
            {@const over = step.kind === "lookup" ? lengthIssuesFor(step) : []}
            <div
              class="pc-action"
              class:selected={step.id === selectedId}
              class:muted={!step.enabled}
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
              <div class="pc-action-top">
                <span class="pc-icon {step.kind}"><Icon name={step.kind} size={14} /></span>
                <span class="pc-action-index">{String(index + 1).padStart(2, "0")}</span>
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
              <strong>{step.label}</strong>
              <small>{stepSummary(step, tables)}</small>
              <div class="pc-action-foot">
                {#if result?.changed}<span>{result.changed} cells</span>{/if}
                {#if result?.removed}<span>{result.removed} rows</span>{/if}
                {#if cov && cov.unmapped.length > 0}<span class="warn">{cov.unmapped.length} unmapped</span>{/if}
                {#if over.length > 0}<span class="danger">{over.length} too long</span>{/if}
              </div>
            </div>
            <span class="pc-arrow">→</span>
          {/each}

          <button class="pc-add" onclick={() => (addOpen = !addOpen)}>
            <Icon name="plus" size={15} />
            <span>Add action</span>
          </button>
        </div>

        {#if addOpen}
          <div class="pc-menu">
            <div class="pc-menu-head">
              <strong>Add to {activeColumn}</strong>
              <button class="pp-btn-icon" onclick={() => (addOpen = false)} aria-label="Close action menu">
                <Icon name="close" size={12} />
              </button>
            </div>
            <div class="pc-menu-grid">
              {#each ACTIONS as action}
                <button onclick={() => addAction(action.kind)}>
                  <span class="pc-icon {action.kind}"><Icon name={action.kind} size={14} /></span>
                  <span>
                    <strong>{action.name}</strong>
                    <small>{action.description}</small>
                  </span>
                </button>
              {/each}
            </div>
          </div>
        {/if}
      </section>

      <section class="pc-trace-wrap">
        <div class="pc-section-head">
          <div>
            <p class="pp-eyebrow">VALUE TRACE</p>
            <h3>Original → final</h3>
          </div>
          <span class="pc-trace-count">{changedCount} of {trace.length} rows change</span>
        </div>

        <div class="pc-trace-scroll pp-scroll">
          <table>
            <thead>
              <tr>
                <th class="pc-row-head">src_row</th>
                <th>Raw</th>
                {#each columnSteps as step}<th>{step.label}</th>{/each}
                <th>Final</th>
              </tr>
            </thead>
            <tbody>
              {#each trace as row}
                <tr>
                  <td class="pc-row">{row.src_row}</td>
                  <td class="pc-cell raw" title={row.values[0]}>{displayValue(row.values[0])}</td>
                  {#each row.values.slice(1) as value, index}
                    <td
                      class="pc-cell"
                      class:changed={value !== row.values[index]}
                      class:blank={!value}
                      title={value}
                    >{displayValue(value)}</td>
                  {/each}
                  <td class="pc-cell final" class:blank={!row.values[row.values.length - 1]}>
                    {displayValue(row.values[row.values.length - 1])}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </section>

      {#if tableActions.length > 0}
        <section class="pc-table-actions">
          <div class="pc-section-head">
            <div>
              <p class="pp-eyebrow">TABLE ACTIONS</p>
              <h3>Across all columns</h3>
            </div>
          </div>
          {#each tableActions as step}
            {@const result = run.results[step.id]}
            <div class="pc-table-action" class:muted={!step.enabled}>
              <span class="pc-icon dedupe"><Icon name="dedupe" size={14} /></span>
              <span class="pc-table-copy">
                <strong>{step.label}</strong>
                <small>{stepSummary(step, tables)} · {result?.removed ?? 0} rows removed</small>
              </span>
              <button
                class="pp-switch"
                class:on={step.enabled}
                role="switch"
                aria-checked={step.enabled}
                aria-label={`Enable ${step.label}`}
                onclick={() => ontoggle(step.id)}
              ></button>
            </div>
          {/each}
        </section>
      {/if}
    </main>

    <aside class="pc-rail pp-scroll">
      <section class="pc-rail-card">
        <div class="pc-rail-head">
          <h3>Findings in {activeColumn}</h3>
          <span>{columnFindings.length}</span>
        </div>
        {#each columnFindings as finding}
          <div class="pc-finding {finding.severity}">
            <div class="pc-finding-head">
              <span class="pc-dot {finding.severity}"></span>
              <strong>{finding.title}</strong>
              <b>{finding.count}</b>
            </div>
            <p>{finding.detail}</p>
            <div class="pc-finding-foot">
              <span>{finding.suggested}</span>
              {#if finding.stepId}
                <button onclick={() => finding.stepId && onselect(finding.stepId)}>Show step</button>
              {:else if finding.suggestedKind}
                <button onclick={() => finding.suggestedKind && onadd(finding.suggestedKind, finding.column)}>
                  Add {actionName(finding.suggestedKind)}
                </button>
              {/if}
            </div>
          </div>
        {:else}
          <p class="pc-empty">No findings for this column.</p>
        {/each}
      </section>

      {#if activeSelected}
        <section class="pc-rail-card">
          <div class="pc-rail-head">
            <h3>Selected action</h3>
            <span>step {plan.findIndex((step) => step.id === activeSelected.id) + 1}</span>
          </div>
          <div class="pc-selected">
            <span class="pc-icon {activeSelected.kind}"><Icon name={activeSelected.kind} size={15} /></span>
            <div>
              <strong>{activeSelected.label}</strong>
              <small>{kindLabel(activeSelected.kind)} · {stepSummary(activeSelected, tables)}</small>
            </div>
            <button
              class="pp-switch"
              class:on={activeSelected.enabled}
              role="switch"
              aria-checked={activeSelected.enabled}
              aria-label="Enable step"
              onclick={() => ontoggle(activeSelected.id)}
            ></button>
          </div>

          {#if activeSelectedTable}
            <div class="pc-source">
              <span class="pc-source-kind {activeSelectedTable.source.kind}">{referenceKindLabel(activeSelectedTable.source.kind)}</span>
              <span>{activeSelectedTable.source.label}</span>
            </div>
            <button class="pc-rail-link" onclick={() => onopenTables(activeSelectedTable.id, activeSelected.column)}>
              Open conversion table
            </button>
          {/if}

          {#if activeSelectedOver.length > 0}
            <div class="pc-rail-warn">
              <Icon name="warning" size={13} />
              <span>{activeSelectedOver.join(", ")} exceed {activeDef.maxLength} characters.</span>
            </div>
          {/if}

          <div class="pc-rail-stats">
            <span><b>{activeSelectedResult?.changed ?? 0}</b> cells</span>
            <span><b>{activeSelectedResult?.removed ?? 0}</b> removed</span>
            <span><b>{activeSelectedResult?.unmapped.length ?? 0}</b> unmapped</span>
          </div>

          <div class="pc-rail-actions">
            <button class="pp-btn-icon" title="Move earlier" onclick={() => onmove(activeSelected.id, -1)}><Icon name="arrow-up" size={12} /></button>
            <button class="pp-btn-icon" title="Move later" onclick={() => onmove(activeSelected.id, 1)}><Icon name="arrow-down" size={12} /></button>
            <button class="pc-remove" onclick={() => onremove(activeSelected.id)}>Remove</button>
          </div>
        </section>
      {/if}

      <section class="pc-rail-card">
        <div class="pc-rail-head">
          <h3>Plan health</h3>
          <span>{dirty ? "Unsaved" : `Saved ${savedAt}`}</span>
        </div>
        <div class="pc-health">
          <div><span>Actions</span><b>{plan.length}</b></div>
          <div><span>Cell changes</span><b>{run.totalChanges}</b></div>
          <div><span>Rows removed</span><b>{run.totalRemoved}</b></div>
          <div><span>High findings</span><b class="danger">{highFindings}</b></div>
        </div>
        <p class="pc-health-note">
          {highFindings} high-severity finding{highFindings === 1 ? "" : "s"} block approval until converted or explicitly resolved.
        </p>
        <button class="pp-btn pp-btn-primary pc-save" onclick={onsave} disabled={!dirty}>
          <Icon name="save" size={13} /> Save cleansing plan
        </button>
      </section>
    </aside>
  </div>
</div>

<style>
  .pc {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
    background: var(--pp-bg);
  }
  .pc-top {
    display: flex;
    align-items: center;
    gap: 20px;
    min-height: 56px;
    padding: 0 18px;
    border-bottom: 1px solid var(--pp-line);
    background: #fff;
  }
  .pc-brand {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 200px;
  }
  .pc-mark {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 9px;
    color: #fff;
    background: linear-gradient(135deg, #0f766e, #115e59);
    font-size: 10px;
    font-weight: 850;
    box-shadow: 0 4px 10px rgba(15, 118, 110, 0.24);
  }
  .pc-brand strong,
  .pc-brand small {
    display: block;
  }
  .pc-brand strong {
    font-size: 11.5px;
  }
  .pc-brand small {
    margin-top: 1px;
    color: var(--pp-muted);
    font-size: 9px;
  }
  .pc-plan {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 auto;
  }
  .pc-name {
    width: 206px;
    padding: 5px 7px;
    border: 1px solid transparent;
    border-radius: 6px;
    color: var(--pp-ink);
    background: transparent;
    font-size: 13px;
    font-weight: 700;
  }
  .pc-name:hover,
  .pc-name:focus {
    border-color: var(--pp-line);
    outline: 0;
    background: #fbfdff;
  }
  .pc-dirty {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #f59e0b;
    box-shadow: 0 0 0 3px #fef3c7;
  }
  .pc-saved {
    color: var(--pp-faint);
    font-size: 9px;
    white-space: nowrap;
  }
  .pc-top-actions {
    display: flex;
    gap: 6px;
  }
  .pc-body {
    display: grid;
    grid-template-columns: 226px minmax(0, 1fr) 286px;
    min-height: 0;
    flex: 1;
  }
  .pc-columns {
    overflow: auto;
    padding: 12px 9px 24px;
    border-right: 1px solid var(--pp-line);
    background: #fbfdff;
  }
  .pc-side-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: 0 3px 8px;
  }
  .pc-side-head h2 {
    margin: 0;
    color: var(--pp-muted);
    font-size: 8.5px;
    font-weight: 850;
    letter-spacing: 0.11em;
    text-transform: uppercase;
  }
  .pc-side-head span {
    color: var(--pp-faint);
    font-size: 8.5px;
  }
  .pc-columns > button {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 3px;
    width: 100%;
    margin-bottom: 2px;
    padding: 8px 8px 7px;
    border: 1px solid transparent;
    border-radius: 8px;
    color: var(--pp-ink);
    background: transparent;
    text-align: left;
  }
  .pc-columns > button:hover {
    background: #f1f5f9;
  }
  .pc-columns > button.active {
    border-color: #99f6e4;
    background: #f0fdfa;
  }
  .pc-col-main {
    display: flex;
    align-items: baseline;
    gap: 5px;
    min-width: 0;
  }
  .pc-col-key {
    overflow: hidden;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 9px;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pc-col-label {
    overflow: hidden;
    color: var(--pp-muted);
    font-size: 8.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pc-col-meta {
    display: flex;
    align-items: center;
    gap: 5px;
    color: var(--pp-faint);
    font-size: 8px;
  }
  .pc-col-meta code {
    color: var(--pp-brand-dark);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 7.5px;
  }
  .pc-col-meta .warn {
    color: var(--pp-amber);
  }
  .pc-col-badge {
    position: absolute;
    top: 7px;
    right: 7px;
    display: grid;
    place-items: center;
    min-width: 14px;
    height: 14px;
    padding: 0 3px;
    border-radius: 99px;
    color: #92400e;
    background: #fef3c7;
    font-size: 7.5px;
    font-weight: 750;
  }
  .pc-main {
    min-width: 0;
    overflow: auto;
    padding: 15px 20px 36px;
  }
  .pc-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 18px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--pp-line);
  }
  .pc-head h2 {
    margin: 3px 0 4px;
    font-size: 19px;
    letter-spacing: -0.025em;
  }
  .pc-head h2 span {
    color: var(--pp-muted);
    font-size: 13px;
    font-weight: 550;
  }
  .pc-head-copy > p {
    margin: 0;
    color: var(--pp-muted);
    font-size: 9px;
  }
  .pc-head-copy > p code {
    color: var(--pp-brand-dark);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 8.5px;
  }
  .pc-head-copy .pc-origin {
    margin-top: 2px;
    color: var(--pp-faint);
    font-size: 8.5px;
  }
  .pc-head-copy .pc-origin strong {
    color: var(--pp-purple);
    font-weight: 650;
  }
  .pc-stats {
    display: grid;
    grid-template-columns: repeat(2, minmax(70px, 1fr));
    gap: 5px;
  }
  .pc-stats div {
    padding: 6px 8px;
    border: 1px solid var(--pp-line);
    border-radius: 7px;
    background: #fff;
  }
  .pc-stats b {
    display: block;
    font-size: 14px;
    line-height: 1;
  }
  .pc-stats span {
    display: block;
    margin-top: 2px;
    color: var(--pp-faint);
    font-size: 7.5px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }
  .pc-chain-wrap,
  .pc-trace-wrap,
  .pc-table-actions {
    margin-top: 15px;
    padding: 12px;
    border: 1px solid var(--pp-line);
    border-radius: 11px;
    background: #fff;
  }
  .pc-section-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 10px;
  }
  .pc-section-head h3 {
    margin: 2px 0 0;
    font-size: 12px;
    letter-spacing: -0.01em;
  }
  .pc-add-inline {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 5px 8px;
    border: 1px solid #99f6e4;
    border-radius: 6px;
    color: #0f766e;
    background: #f0fdfa;
    font-size: 8.5px;
    font-weight: 650;
  }
  .pc-add-inline:hover {
    border-color: #5eead4;
  }
  .pc-chain {
    display: flex;
    align-items: stretch;
    gap: 0;
    overflow-x: auto;
    padding: 2px 1px 7px;
  }
  .pc-action {
    display: flex;
    flex-direction: column;
    flex: 0 0 158px;
    min-height: 118px;
    padding: 8px 9px;
    border: 1px solid var(--pp-line);
    border-radius: 9px;
    background: #fff;
    text-align: left;
    cursor: pointer;
  }
  .pc-action:hover {
    border-color: #b9c7d8;
    box-shadow: 0 3px 9px rgba(15, 23, 42, 0.05);
  }
  .pc-action.selected {
    border-color: #2dd4bf;
    box-shadow: 0 0 0 3px rgba(13, 148, 136, 0.12);
  }
  .pc-action.muted {
    opacity: 0.5;
  }
  .pc-action-top {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .pc-icon {
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    width: 25px;
    height: 25px;
    border-radius: 7px;
    color: var(--pp-brand);
    background: #e8f0ff;
  }
  .pc-icon.lookup,
  .pc-icon.pattern {
    color: var(--pp-purple);
    background: #f1eafe;
  }
  .pc-icon.truncate,
  .pc-icon.dedupe {
    color: #b45309;
    background: #fef3c7;
  }
  .pc-icon.fill {
    color: #047857;
    background: #d1fae5;
  }
  .pc-icon.trim,
  .pc-icon.case,
  .pc-icon.replace {
    color: #0f766e;
    background: #ccfbf1;
  }
  .pc-action-index {
    color: var(--pp-faint);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 7.5px;
  }
  .pc-action .pp-switch {
    width: 22px;
    height: 13px;
    margin-left: auto;
  }
  .pc-action .pp-switch::after {
    width: 9px;
    height: 9px;
  }
  .pc-action .pp-switch.on::after {
    left: 11px;
  }
  .pc-action > strong {
    display: block;
    margin-top: 6px;
    overflow: hidden;
    font-size: 9.5px;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pc-action > small {
    display: block;
    margin-top: 2px;
    overflow: hidden;
    color: var(--pp-muted);
    font-size: 8px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pc-action-foot {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
    margin-top: auto;
    padding-top: 6px;
  }
  .pc-action-foot span {
    padding: 2px 4px;
    border-radius: 999px;
    color: var(--pp-muted);
    background: #f1f5f9;
    font-size: 7px;
  }
  .pc-action-foot .warn {
    color: #92400e;
    background: #fef3c7;
  }
  .pc-action-foot .danger {
    color: #991b1b;
    background: #fee2e2;
  }
  .pc-arrow {
    display: grid;
    place-items: center;
    flex: 0 0 20px;
    color: #cbd5e1;
    font-size: 12px;
  }
  .pc-add {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 5px;
    flex: 0 0 100px;
    min-height: 118px;
    border: 1px dashed #99f6e4;
    border-radius: 9px;
    color: #0f766e;
    background: #f8fffd;
    font-size: 8.5px;
    font-weight: 650;
  }
  .pc-add:hover {
    border-color: #2dd4bf;
    background: #f0fdfa;
  }
  .pc-menu {
    margin-top: 10px;
    padding: 9px;
    border: 1px solid #99f6e4;
    border-radius: 9px;
    background: #f8fffd;
  }
  .pc-menu-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 7px;
  }
  .pc-menu-head strong {
    color: #0f766e;
    font-size: 9px;
  }
  .pc-menu-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px;
  }
  .pc-menu-grid > button {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    padding: 6px 7px;
    border: 1px solid transparent;
    border-radius: 7px;
    color: var(--pp-ink);
    background: #fff;
    text-align: left;
  }
  .pc-menu-grid > button:hover {
    border-color: #99f6e4;
  }
  .pc-menu-grid strong,
  .pc-menu-grid small {
    display: block;
  }
  .pc-menu-grid strong {
    font-size: 8.5px;
    font-weight: 700;
  }
  .pc-menu-grid small {
    margin-top: 1px;
    color: var(--pp-faint);
    font-size: 7.5px;
    line-height: 1.35;
  }
  .pc-trace-count {
    color: var(--pp-muted);
    font-size: 8.5px;
  }
  .pc-trace-scroll {
    overflow: auto;
    border: 1px solid var(--pp-line-soft);
    border-radius: 8px;
  }
  .pc-trace-scroll table {
    width: 100%;
    border-collapse: collapse;
    font-size: 9px;
  }
  .pc-trace-scroll th {
    position: sticky;
    top: 0;
    z-index: 1;
    min-width: 108px;
    padding: 6px 7px;
    border-bottom: 1px solid var(--pp-line);
    color: var(--pp-muted);
    background: #f8fafc;
    font-size: 7.5px;
    font-weight: 800;
    letter-spacing: 0.05em;
    text-align: left;
    text-transform: uppercase;
  }
  .pc-trace-scroll th:first-child {
    min-width: 44px;
  }
  .pc-trace-scroll td {
    max-width: 150px;
    overflow: hidden;
    padding: 5px 7px;
    border-bottom: 1px solid var(--pp-line-soft);
    text-overflow: ellipsis;
    white-space: pre;
  }
  .pc-trace-scroll th:first-child,
  .pc-trace-scroll td:first-child {
    position: sticky;
    left: 0;
    z-index: 2;
    background: #fff;
  }
  .pc-trace-scroll th:first-child {
    z-index: 3;
    background: #f8fafc;
  }
  .pc-trace-scroll th:last-child,
  .pc-trace-scroll td:last-child {
    position: sticky;
    right: 0;
    z-index: 2;
    background: #f8fffd;
  }
  .pc-trace-scroll th:last-child {
    z-index: 3;
    background: #f8fafc;
  }
  .pc-row-head,
  .pc-row {
    width: 44px;
    color: var(--pp-faint);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 7.5px;
  }
  .pc-cell.raw {
    color: var(--pp-muted);
  }
  .pc-cell.changed {
    color: var(--pp-ink);
    background: #f0fdfa;
  }
  .pc-cell.final {
    color: var(--pp-ink);
    background: #f8fffd;
    font-weight: 650;
  }
  .pc-cell.blank {
    color: #b91c1c;
    background: #fff7f7;
  }
  .pc-table-actions {
    margin-bottom: 10px;
  }
  .pc-table-action {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 8px;
    border: 1px solid var(--pp-line-soft);
    border-radius: 8px;
    background: #fbfdff;
  }
  .pc-table-action.muted {
    opacity: 0.55;
  }
  .pc-table-copy {
    min-width: 0;
    flex: 1;
  }
  .pc-table-copy strong,
  .pc-table-copy small {
    display: block;
  }
  .pc-table-copy strong {
    font-size: 9px;
    font-weight: 700;
  }
  .pc-table-copy small {
    margin-top: 1px;
    color: var(--pp-muted);
    font-size: 8px;
  }
  .pc-rail {
    overflow: auto;
    padding: 13px 11px 24px;
    border-left: 1px solid var(--pp-line);
    background: #fbfdff;
  }
  .pc-rail-card {
    margin-bottom: 10px;
    padding: 10px;
    border: 1px solid var(--pp-line);
    border-radius: 9px;
    background: #fff;
  }
  .pc-rail-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 8px;
  }
  .pc-rail-head h3 {
    margin: 0;
    font-size: 10px;
    font-weight: 750;
  }
  .pc-rail-head span {
    color: var(--pp-faint);
    font-size: 8px;
  }
  .pc-finding {
    padding: 7px 7px 7px 8px;
    margin-bottom: 6px;
    border-left: 2px solid #cbd5e1;
    border-radius: 5px;
    background: #fbfdff;
  }
  .pc-finding.high {
    border-left-color: #ef4444;
    background: #fffafa;
  }
  .pc-finding.medium {
    border-left-color: #f59e0b;
    background: #fffdf5;
  }
  .pc-finding.low {
    border-left-color: #94a3b8;
  }
  .pc-finding-head {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .pc-dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: #94a3b8;
  }
  .pc-dot.high {
    background: #ef4444;
  }
  .pc-dot.medium {
    background: #f59e0b;
  }
  .pc-finding-head strong {
    min-width: 0;
    flex: 1;
    font-size: 8.5px;
    font-weight: 700;
  }
  .pc-finding-head b {
    color: var(--pp-muted);
    font-size: 8px;
  }
  .pc-finding p {
    margin: 3px 0 0;
    color: var(--pp-muted);
    font-size: 8px;
    line-height: 1.4;
  }
  .pc-finding-foot {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 6px;
    margin-top: 5px;
  }
  .pc-finding-foot span {
    color: var(--pp-faint);
    font-size: 7.5px;
    line-height: 1.35;
  }
  .pc-finding-foot button {
    flex: 0 0 auto;
    padding: 0;
    border: 0;
    color: #0f766e;
    background: transparent;
    font-size: 7.5px;
    font-weight: 650;
    text-decoration: underline;
  }
  .pc-empty {
    margin: 5px 0;
    color: var(--pp-faint);
    font-size: 8.5px;
  }
  .pc-selected {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 7px;
    border: 1px solid var(--pp-line-soft);
    border-radius: 7px;
    background: #fbfdff;
  }
  .pc-selected > div {
    min-width: 0;
    flex: 1;
  }
  .pc-selected strong,
  .pc-selected small {
    display: block;
  }
  .pc-selected strong {
    overflow: hidden;
    font-size: 9px;
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pc-selected small {
    margin-top: 1px;
    color: var(--pp-muted);
    font-size: 7.5px;
  }
  .pc-selected .pp-switch {
    width: 22px;
    height: 13px;
  }
  .pc-selected .pp-switch::after {
    width: 9px;
    height: 9px;
  }
  .pc-selected .pp-switch.on::after {
    left: 11px;
  }
  .pc-source {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin-top: 7px;
    padding: 5px 6px;
    border: 1px solid #dbeafe;
    border-radius: 6px;
    background: #f8fbff;
    font-size: 7.5px;
  }
  .pc-source-kind {
    padding: 1px 4px;
    border-radius: 999px;
    color: #1d4ed8;
    background: #e0edff;
    font-size: 6.5px;
    font-weight: 800;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }
  .pc-source-kind.csytab {
    color: #6d28d9;
    background: #f1eafe;
  }
  .pc-source-kind.csv {
    color: #b45309;
    background: #fef3c7;
  }
  .pc-rail-link {
    margin-top: 5px;
    padding: 0;
    border: 0;
    color: #0f766e;
    background: transparent;
    font-size: 7.5px;
    font-weight: 650;
    text-decoration: underline;
  }
  .pc-rail-warn {
    display: flex;
    align-items: flex-start;
    gap: 5px;
    margin-top: 7px;
    padding: 6px;
    border: 1px solid #fecaca;
    border-radius: 6px;
    color: #991b1b;
    background: #fff7f7;
    font-size: 7.5px;
    line-height: 1.4;
  }
  .pc-rail-stats {
    display: flex;
    gap: 8px;
    margin-top: 7px;
    color: var(--pp-muted);
    font-size: 7.5px;
  }
  .pc-rail-stats b {
    color: var(--pp-ink);
  }
  .pc-rail-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 8px;
    padding-top: 7px;
    border-top: 1px solid var(--pp-line-soft);
  }
  .pc-rail-actions .pp-btn-icon {
    width: 24px;
    height: 24px;
  }
  .pc-remove {
    margin-left: auto;
    padding: 0;
    border: 0;
    color: #b91c1c;
    background: transparent;
    font-size: 7.5px;
    font-weight: 650;
  }
  .pc-health {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
  }
  .pc-health div {
    padding: 5px 6px;
    border: 1px solid var(--pp-line-soft);
    border-radius: 5px;
    background: #fbfdff;
  }
  .pc-health span,
  .pc-health b {
    display: block;
  }
  .pc-health span {
    color: var(--pp-faint);
    font-size: 7px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .pc-health b {
    margin-top: 1px;
    font-size: 12px;
  }
  .pc-health b.danger {
    color: #b91c1c;
  }
  .pc-health-note {
    margin: 7px 0;
    color: var(--pp-faint);
    font-size: 7.5px;
    line-height: 1.4;
  }
  .pc-save {
    width: 100%;
    justify-content: center;
    padding: 7px 8px;
    font-size: 9px;
  }
  @media (max-width: 1180px) {
    .pc-body {
      grid-template-columns: 204px minmax(0, 1fr) 260px;
    }
    .pc-plan .pp-eyebrow,
    .pc-saved {
      display: none;
    }
  }
</style>
