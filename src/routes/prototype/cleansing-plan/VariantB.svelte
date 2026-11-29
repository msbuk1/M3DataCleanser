<script lang="ts">
  import Icon from "./Icon.svelte";
  import MigrationSetCanvas from "./MigrationSetCanvas.svelte";
  import {
    ACTIONS,
    DEFAULT_TABLE,
    coverage,
    columns,
    displayValue,
    kindLabel,
    overLengthValues,
    referenceKindLabel,
    stepSummary,
    targetRuns,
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
    onopenPipeline: (targetId: string) => void;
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
    onopenPipeline,
  }: Props = $props();

  let mode = $state<"plan" | "set">("plan");

  const NODE_W = 200;
  const NODE_H = 112;
  const NODE_Y = 170;
  const CENTER_Y = NODE_Y + NODE_H / 2;
  const STEP_START = 560;
  const STEP_GAP = 242;

  let query = $state("");
  let zoom = $state(0.8);
  let inspectorOpen = $state(true);

  function stepX(index: number) {
    return STEP_START + index * STEP_GAP;
  }

  function outputX() {
    return stepX(plan.length);
  }

  function worldWidth() {
    return outputX() + NODE_W + 90;
  }

  let highCount = $derived(findings.filter((finding) => finding.severity === "high").length);
  let filteredActions = $derived(
    ACTIONS.filter((action) => {
      const needle = query.trim().toLowerCase();
      if (!needle) return true;
      return `${action.name} ${action.description} ${action.group}`.toLowerCase().includes(needle);
    }),
  );

  let hEdges = $derived.by(() => {
    const edges: { from: number; to: number; y: number }[] = [
      { from: 260, to: 310, y: CENTER_Y },
      { from: 510, to: 560, y: CENTER_Y },
    ];
    plan.forEach((_, index) => {
      edges.push({ from: stepX(index) + NODE_W, to: stepX(index + 1), y: CENTER_Y });
    });
    return edges;
  });

  let vEdges = $derived(
    plan
      .map((step, index) => ({ step, index }))
      .filter(({ step }) => step.kind === "lookup")
      .map(({ step, index }) => ({
        x: stepX(index) + NODE_W / 2,
        fromY: NODE_Y + NODE_H,
        toY: 330,
        tableId: step.params.tableId ?? "countries",
        column: step.column,
      })),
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

  let selectedOver = $derived(selectedStep?.kind === "lookup" ? lengthIssuesFor(selectedStep) : []);

  function patchColumn(step: Step, value: string) {
    onupdate(step.id, (draft) => {
      draft.column = value;
      if (draft.kind === "lookup" && DEFAULT_TABLE[value]) {
        draft.params.tableId = DEFAULT_TABLE[value];
      }
    });
  }

  function zoomBy(delta: number) {
    zoom = Math.min(1.1, Math.max(0.45, Math.round((zoom + delta) * 100) / 100));
  }
</script>

<div class="pb">
  <header class="pb-top">
    <div class="pb-brand">
      <span class="pb-mark">M3</span>
      <div>
        <strong>Nordic rollout</strong>
        <small>CRS620 · Supplier master</small>
      </div>
    </div>

    <div class="pb-plan">
      <span class="pp-eyebrow">{mode === "plan" ? "FLOW VIEW" : "MIGRATION SET"}</span>
      <input
        class="pb-name"
        value={planName}
        oninput={(event) => onrename((event.currentTarget as HTMLInputElement).value)}
        aria-label="Cleansing plan name"
      />
      {#if dirty}<span class="pb-dirty"></span>{/if}
      <span class="pb-saved">{dirty ? "Unsaved" : `Saved ${savedAt}`}</span>
    </div>

    <div class="pb-top-actions">
      <button class="pp-btn pp-btn-ghost" onclick={onexport}><Icon name="file" size={14} /> Export</button>
      <button class="pp-btn pp-btn-primary" onclick={onsave} disabled={!dirty}><Icon name="save" size={14} /> Save plan</button>
    </div>
  </header>

  <div class="pb-toolbar">
    <div class="pb-mode">
      <button class:on={mode === "plan"} onclick={() => (mode = "plan")}>Plan</button>
      <button class:on={mode === "set"} onclick={() => (mode = "set")}>Migration set</button>
    </div>

    {#if mode === "plan"}
      <div class="pb-toolgroup">
        <span class="pb-tool-label">Add</span>
        {#each filteredActions as action}
          <button class="pb-action" onclick={() => onadd(action.kind)} title={action.description}>
            <Icon name={action.kind} size={13} />
            {action.name}
          </button>
        {/each}
      </div>
      <label class="pb-search">
        <Icon name="search" size={12} />
        <input class="pp-input" placeholder="Filter actions…" bind:value={query} />
      </label>
      <div class="pb-toolbar-right">
        <button class="pp-btn pp-btn-ghost" onclick={() => onopenTables("payment-terms", "PAY_TERM")}>
          <Icon name="table" size={14} /> Tables
        </button>
        <button class="pp-btn pp-btn-ghost" onclick={() => (inspectorOpen = !inspectorOpen)}>
          <Icon name="layers" size={14} /> Inspector
        </button>
      </div>
    {:else}
      <div class="pb-set-tools">
        <span class="pb-tool-label">SET</span>
        <span class="pb-set-count">{targetRuns.length} targets · suggested load order 01 → 06</span>
      </div>
      <div class="pb-toolbar-right">
        <button class="pp-btn pp-btn-ghost" onclick={() => (mode = "plan")}>
          <Icon name="layers" size={14} /> Back to plan
        </button>
      </div>
    {/if}
  </div>

  <main class="pb-main">
    {#if mode === "plan"}
      <div class="pb-stage pp-scroll">
      <div class="pb-canvas" style={`width:${worldWidth() * zoom}px;height:${470 * zoom}px;`}>
        <div class="pb-world" style={`width:${worldWidth()}px;height:470px;transform:scale(${zoom});`}>
          <svg class="pb-edges" width={worldWidth()} height="470" viewBox={`0 0 ${worldWidth()} 470`} aria-hidden="true">
            <defs>
              <marker id="pb-arrow" markerWidth="7" markerHeight="7" refX="6" refY="3.5" orient="auto">
                <path d="M0 0 7 3.5 0 7z" fill="#a9b8cb" />
              </marker>
            </defs>
            {#each hEdges as edge}
              <path
                d={`M ${edge.from} ${edge.y} C ${edge.from + 22} ${edge.y}, ${edge.to - 22} ${edge.y}, ${edge.to} ${edge.y}`}
                marker-end="url(#pb-arrow)"
              />
            {/each}
            {#each vEdges as edge}
              <path
                class="pb-dashed"
                d={`M ${edge.x} ${edge.fromY} C ${edge.x} ${edge.fromY + 16}, ${edge.x} ${edge.toY - 16}, ${edge.x} ${edge.toY}`}
              />
            {/each}
          </svg>

          <div class="pb-node pb-source" style={`left:60px;top:${NODE_Y}px;width:${NODE_W}px;height:${NODE_H}px;`}>
            <div class="pb-node-head">
              <span class="pb-icon source"><Icon name="table" size={15} /></span>
              <span class="pb-kicker">SOURCE</span>
            </div>
            <strong>suppliers_raw.xlsx</strong>
            <small>path + SHA-256 pinned</small>
            <div class="pb-node-foot"><span class="pb-tag">{run.rows.length + run.totalRemoved} rows</span><span class="pb-tag">{columns.length} columns</span></div>
          </div>

          <div class="pb-node pb-profile" style={`left:310px;top:${NODE_Y}px;width:${NODE_W}px;height:${NODE_H}px;`}>
            <div class="pb-node-head">
              <span class="pb-icon profile"><Icon name="search" size={15} /></span>
              <span class="pb-kicker">PROFILE</span>
            </div>
            <strong>Initial findings</strong>
            <small>{findings.length} findings · {highCount} high</small>
            <div class="pb-mini">
              {#each findings.slice(0, 2) as finding}
                <span>{finding.title} · {finding.count}</span>
              {/each}
            </div>
          </div>

          {#each plan as step, index}
            {@const result = run.results[step.id]}
            {@const cov = step.kind === "lookup" ? coverageFor(step) : null}
            {@const over = step.kind === "lookup" ? lengthIssuesFor(step) : []}
            <div
              class="pb-node pb-step"
              class:selected={step.id === selectedId}
              class:muted={!step.enabled}
              style={`left:${stepX(index)}px;top:${NODE_Y}px;width:${NODE_W}px;height:${NODE_H}px;`}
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
              <div class="pb-node-head">
                <span class="pb-icon {step.kind}"><Icon name={step.kind} size={14} /></span>
                <span class="pb-kicker">{String(index + 1).padStart(2, "0")}</span>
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
              <small><code>{step.column}</code> · {stepSummary(step, tables)}</small>
              <div class="pb-node-foot">
                {#if result?.changed}<span class="pb-tag">{result.changed} cells</span>{/if}
                {#if result?.removed}<span class="pb-tag">{result.removed} removed</span>{/if}
                {#if cov && cov.unmapped.length > 0}<span class="pb-tag warn">{cov.unmapped.length} unmapped</span>{/if}
                {#if over.length > 0}<span class="pb-tag danger">{over.length} too long</span>{/if}
              </div>
            </div>
          {/each}

          <div class="pb-node pb-output" style={`left:${outputX()}px;top:${NODE_Y}px;width:${NODE_W}px;height:${NODE_H}px;`}>
            <div class="pb-node-head">
              <span class="pb-icon output"><Icon name="check" size={15} /></span>
              <span class="pb-kicker">OUTPUT</span>
            </div>
            <strong>Validate & export</strong>
            <small>{run.rows.length} rows · {run.totalChanges} cell changes</small>
            <div class="pb-node-foot"><span class="pb-tag ok">READY</span><span class="pb-tag">src_row kept</span></div>
          </div>

          {#each plan as step, index}
            {#if step.kind === "lookup"}
              {@const table = tableFor(step)}
              {@const cov = coverageFor(step)}
              {@const over = lengthIssuesFor(step)}
              {#if table}
                <button
                  class="pb-table-node"
                  class:problem={over.length > 0 || (cov?.unmapped.length ?? 0) > 0}
                  style={`left:${stepX(index) + 10}px;top:330px;width:180px;height:56px;`}
                  onclick={() => onopenTables(table.id, step.column)}
                >
                  <span class="pb-icon table"><Icon name="table" size={13} /></span>
                  <span>
                    <strong>{table.name}</strong>
                    <small>{referenceKindLabel(table.source.kind)} · {cov?.mapped ?? 0}/{cov?.total ?? 0}{over.length > 0 ? ` · ${over.length} too long` : ""}</small>
                  </span>
                </button>
              {/if}
            {/if}
          {/each}
        </div>
      </div>
    </div>

    <div class="pb-zoom">
      <button onclick={() => zoomBy(-0.1)} aria-label="Zoom out">−</button>
      <span>{Math.round(zoom * 100)}%</span>
      <button onclick={() => zoomBy(0.1)} aria-label="Zoom in">+</button>
      <button class="pb-fit" onclick={() => (zoom = 0.58)}>Fit</button>
    </div>

    <p class="pb-hint">Scroll to pan · click a node to inspect</p>

    {#if inspectorOpen}
      <aside class="pb-inspector">
        {#if selectedStep}
          {@const columnDef = columns.find((column) => column.key === selectedStep.column)}
          <div class="pb-inspector-head">
            <span class="pb-icon {selectedStep.kind}"><Icon name={selectedStep.kind} size={14} /></span>
            <div class="pb-inspector-title">
              <strong>{selectedStep.label}</strong>
              <small>{kindLabel(selectedStep.kind)} · step {plan.findIndex((step) => step.id === selectedStep.id) + 1} of {plan.length}</small>
            </div>
            <button class="pp-btn-icon" onclick={() => (inspectorOpen = false)} aria-label="Close inspector">
              <Icon name="close" size={13} />
            </button>
          </div>

          <div class="pb-inspector-body pp-scroll">
            <div class="pb-field">
              <span class="pb-label">Column</span>
              <select
                class="pp-select"
                value={selectedStep.column}
                onchange={(event) => patchColumn(selectedStep, (event.currentTarget as HTMLSelectElement).value)}
              >
                {#each columns as column}<option value={column.key}>{column.key} · {column.label}</option>{/each}
              </select>
              <p class="pb-field-hint">
                <code>{columnDef?.m3 ?? "—"}</code> · {columnDef?.file ?? "—"} · {columnDef?.program ?? "—"}
                {#if columnDef?.maxLength} · length {columnDef.maxLength}{/if}
              </p>
              <p class="pb-field-hint">{columnDef?.origin ?? "Origin not recorded"}{#if columnDef?.reference} · ref {columnDef.reference}{/if}</p>
            </div>

            {#if selectedStep.kind === "trim"}
              <div class="pb-field">
                <span class="pb-label">Trim mode</span>
                <select
                  class="pp-select"
                  value={selectedStep.params.mode ?? "both"}
                  onchange={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.mode = (event.currentTarget as HTMLSelectElement).value as "both" | "leading" | "trailing";
                  })}
                >
                  <option value="both">Both ends</option>
                  <option value="leading">Leading only</option>
                  <option value="trailing">Trailing only</option>
                </select>
              </div>
              <label class="pb-check">
                <input
                  type="checkbox"
                  checked={selectedStep.params.collapse ?? false}
                  onchange={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.collapse = (event.currentTarget as HTMLInputElement).checked;
                  })}
                />
                Collapse inner spaces
              </label>

            {:else if selectedStep.kind === "case"}
              <div class="pb-field">
                <span class="pb-label">Letter case</span>
                <select
                  class="pp-select"
                  value={selectedStep.params.case ?? "title"}
                  onchange={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.case = (event.currentTarget as HTMLSelectElement).value as "upper" | "lower" | "title";
                  })}
                >
                  <option value="upper">UPPER</option>
                  <option value="lower">lower</option>
                  <option value="title">Proper Case</option>
                </select>
              </div>

            {:else if selectedStep.kind === "replace"}
              <div class="pb-field">
                <span class="pb-label">Find</span>
                <input
                  class="pp-input"
                  value={selectedStep.params.find ?? ""}
                  oninput={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.find = (event.currentTarget as HTMLInputElement).value;
                  })}
                />
              </div>
              <div class="pb-field">
                <span class="pb-label">Replace with</span>
                <input
                  class="pp-input"
                  placeholder="Blank removes"
                  value={selectedStep.params.replace ?? ""}
                  oninput={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.replace = (event.currentTarget as HTMLInputElement).value;
                  })}
                />
              </div>

            {:else if selectedStep.kind === "truncate"}
              <div class="pb-field">
                <span class="pb-label">Maximum length</span>
                <input
                  class="pp-input"
                  type="number"
                  min="1"
                  max="240"
                  value={selectedStep.params.length ?? 40}
                  oninput={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.length = Number((event.currentTarget as HTMLInputElement).value) || 40;
                  })}
                />
              </div>

            {:else if selectedStep.kind === "lookup"}
              {@const table = tableFor(selectedStep)}
              {@const cov = coverageFor(selectedStep)}
              <div class="pb-field">
                <span class="pb-label">Conversion table</span>
                <select
                  class="pp-select"
                  value={selectedStep.params.tableId ?? ""}
                  onchange={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.tableId = (event.currentTarget as HTMLSelectElement).value;
                  })}
                >
                  {#each tables as entry}<option value={entry.id}>{entry.name} · {entry.rows.length}</option>{/each}
                </select>
              </div>
              {#if table}
                <div class="pb-source">
                  <span class="pb-source-kind {table.source.kind}">{referenceKindLabel(table.source.kind)}</span>
                  <span class="pb-source-label">{table.source.label}</span>
                  <span class="pb-source-confidence {table.source.confidence}">{table.source.confidence}</span>
                </div>
              {/if}
              {#if cov && table}
                <div class="pb-coverage">
                  <div><span>Coverage in {selectedStep.column}</span><strong>{cov.percent}%</strong></div>
                  <div class="pb-bar"><span class:partial={cov.percent < 100} style={`width:${cov.percent}%`}></span></div>
                  {#if cov.unmapped.length > 0}
                    <p>{cov.unmapped.join(", ")}</p>
                  {/if}
                  {#if selectedOver.length > 0}
                    <p class="pb-over">Block approval: {selectedOver.join(", ")} · {columnDef?.m3} allows {columnDef?.maxLength} characters.</p>
                  {/if}
                  {#if cov.unmapped.length > 0 || selectedOver.length > 0}
                    <button onclick={() => onopenTables(table.id, selectedStep.column)}>Review table</button>
                  {/if}
                </div>
              {/if}

            {:else if selectedStep.kind === "pattern"}
              <div class="pb-field">
                <span class="pb-label">Target pattern</span>
                <select
                  class="pp-select"
                  value={selectedStep.params.format ?? "e164"}
                  onchange={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.format = (event.currentTarget as HTMLSelectElement).value as "e164" | "digits";
                  })}
                >
                  <option value="e164">E.164 phone</option>
                  <option value="digits">Digits only</option>
                </select>
              </div>

            {:else if selectedStep.kind === "fill"}
              <div class="pb-field">
                <span class="pb-label">Fill value</span>
                <input
                  class="pp-input"
                  value={selectedStep.params.value ?? ""}
                  oninput={(event) => onupdate(selectedStep.id, (step) => {
                    step.params.value = (event.currentTarget as HTMLInputElement).value;
                  })}
                />
              </div>

            {:else if selectedStep.kind === "dedupe"}
              <div class="pb-field">
                <span class="pb-label">Keep</span>
                <div class="pp-seg">
                  <button class:on={selectedStep.params.keep !== "last"} onclick={() => onupdate(selectedStep.id, (step) => { step.params.keep = "first"; })}>First</button>
                  <button class:on={selectedStep.params.keep === "last"} onclick={() => onupdate(selectedStep.id, (step) => { step.params.keep = "last"; })}>Last</button>
                </div>
              </div>
            {/if}

            <div class="pb-preview">
              <div class="pb-preview-head">
                <span>{selectedResult?.changed ?? 0} cells changed</span>
                <span>{selectedResult?.removed ?? 0} removed</span>
                {#if selectedOver.length > 0}<span class="pb-preview-warn">{selectedOver.length} too long</span>{/if}
              </div>
              {#if selectedResult && selectedResult.changes.length > 0}
                {#each selectedResult.changes.slice(0, 3) as change}
                  <div class="pb-change">
                    <span class="pb-change-row">src_row {change.src_row}</span>
                    <span class="pb-change-before">{displayValue(change.before)}</span>
                    <span class="pb-change-arrow">→</span>
                    <span class="pb-change-after">{displayValue(change.after)}</span>
                  </div>
                {/each}
              {:else if selectedResult && selectedResult.removedRows.length > 0}
                <p class="pb-none">Removes src_row {selectedResult.removedRows.map((row) => row.src_row).join(", ")}.</p>
              {:else}
                <p class="pb-none">No values change with these settings.</p>
              {/if}
            </div>
          </div>

          <div class="pb-inspector-foot">
            <button class="pp-btn-icon" title="Move earlier" onclick={() => onmove(selectedStep.id, -1)}><Icon name="arrow-up" size={12} /></button>
            <button class="pp-btn-icon" title="Move later" onclick={() => onmove(selectedStep.id, 1)}><Icon name="arrow-down" size={12} /></button>
            <button class="pb-remove" onclick={() => onremove(selectedStep.id)}>Remove</button>
          </div>
        {:else}
          <div class="pb-none">Select a node to inspect it.</div>
        {/if}
      </aside>
    {:else}
      <button class="pb-inspector-open" onclick={() => (inspectorOpen = true)}>
        <Icon name="layers" size={13} /> Inspector
      </button>
    {/if}
    {:else}
      <MigrationSetCanvas targets={targetRuns} {onopenPipeline} />
    {/if}
  </main>
</div>

<style>
  .pb {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
    background: var(--pp-bg);
  }
  .pb-top {
    display: flex;
    align-items: center;
    gap: 20px;
    min-height: 56px;
    padding: 0 18px;
    border-bottom: 1px solid var(--pp-line);
    background: #fff;
  }
  .pb-brand {
    display: flex;
    align-items: center;
    gap: 9px;
    min-width: 200px;
  }
  .pb-mark {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 9px;
    color: #fff;
    background: linear-gradient(135deg, #6d28d9, #4c1d95);
    font-size: 10px;
    font-weight: 850;
    box-shadow: 0 4px 10px rgba(109, 40, 217, 0.24);
  }
  .pb-brand strong,
  .pb-brand small {
    display: block;
  }
  .pb-brand strong {
    font-size: 11.5px;
  }
  .pb-brand small {
    margin-top: 1px;
    color: var(--pp-muted);
    font-size: 9px;
  }
  .pb-plan {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 auto;
  }
  .pb-name {
    width: 206px;
    padding: 5px 7px;
    border: 1px solid transparent;
    border-radius: 6px;
    color: var(--pp-ink);
    background: transparent;
    font-size: 13px;
    font-weight: 700;
  }
  .pb-name:hover,
  .pb-name:focus {
    border-color: var(--pp-line);
    outline: 0;
    background: #fbfdff;
  }
  .pb-dirty {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #f59e0b;
    box-shadow: 0 0 0 3px #fef3c7;
  }
  .pb-saved {
    color: var(--pp-faint);
    font-size: 9px;
    white-space: nowrap;
  }
  .pb-top-actions {
    display: flex;
    gap: 6px;
  }
  .pb-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 10px;
    min-height: 50px;
    padding: 6px 12px;
    border-bottom: 1px solid var(--pp-line);
    background: #fbfdff;
  }
  .pb-mode {
    display: inline-flex;
    flex: 0 0 auto;
    gap: 2px;
    padding: 3px;
    border-radius: 8px;
    background: #eef2f7;
  }
  .pb-mode button {
    padding: 5px 8px;
    border: 0;
    border-radius: 6px;
    color: var(--pp-muted);
    background: transparent;
    font-size: 8.5px;
    font-weight: 700;
  }
  .pb-mode button.on {
    color: var(--pp-ink);
    background: #fff;
    box-shadow: 0 1px 3px rgba(15, 23, 42, 0.12);
  }
  .pb-set-tools {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }
  .pb-set-count {
    overflow: hidden;
    color: var(--pp-muted);
    font-size: 9px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pb-toolgroup {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .pb-tool-label {
    margin-right: 3px;
    color: var(--pp-faint);
    font-size: 8px;
    font-weight: 850;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  .pb-action {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    flex: 0 0 auto;
    padding: 6px 8px;
    border: 1px solid var(--pp-line);
    border-radius: 7px;
    color: var(--pp-ink);
    background: #fff;
    font-size: 9.5px;
    font-weight: 650;
    white-space: nowrap;
  }
  .pb-action:hover {
    border-color: #93c5fd;
    color: var(--pp-brand-dark);
    background: #f8fbff;
  }
  .pb-search {
    position: relative;
    flex: 0 0 150px;
    color: var(--pp-faint);
  }
  .pb-search :global(svg) {
    position: absolute;
    top: 7px;
    left: 8px;
    pointer-events: none;
  }
  .pb-search input {
    padding-left: 25px;
    font-size: 10px;
  }
  .pb-toolbar-right {
    display: flex;
    gap: 2px;
    margin-left: auto;
    flex: 0 0 auto;
  }
  .pb-toolbar-right .pp-btn {
    padding: 6px 8px;
    font-size: 10px;
  }
  .pb-main {
    position: relative;
    flex: 1;
    min-height: 0;
    background-color: #f8fafc;
    background-image: radial-gradient(#cbd5e1 0.7px, transparent 0.7px);
    background-size: 18px 18px;
  }
  .pb-stage {
    position: absolute;
    inset: 0;
    overflow: auto;
  }
  .pb-canvas {
    position: relative;
    min-width: 100%;
    min-height: 100%;
  }
  .pb-world {
    position: absolute;
    top: 0;
    left: 0;
    transform-origin: top left;
  }
  .pb-edges {
    position: absolute;
    top: 0;
    left: 0;
    overflow: visible;
    pointer-events: none;
  }
  .pb-edges path {
    fill: none;
    stroke: #b4c3d6;
    stroke-width: 1.4;
  }
  .pb-edges .pb-dashed {
    stroke-dasharray: 4 4;
    stroke: #c4b5fd;
    marker-end: none;
  }
  .pb-node {
    position: absolute;
    display: flex;
    flex-direction: column;
    padding: 10px 12px;
    border: 1px solid var(--pp-line);
    border-radius: 12px;
    background: #fff;
    box-shadow: 0 4px 12px rgba(15, 23, 42, 0.06);
    text-align: left;
  }
  .pb-source {
    border-color: #bfdbfe;
    background: linear-gradient(135deg, #f5f9ff, #fff 70%);
  }
  .pb-profile {
    border-color: #e9d5ff;
    background: linear-gradient(135deg, #fbf7ff, #fff 70%);
  }
  .pb-output {
    border-color: #a7f3d0;
    background: linear-gradient(135deg, #f1fdf7, #fff 70%);
  }
  .pb-step {
    cursor: pointer;
    transition: 0.14s ease;
  }
  .pb-step:hover {
    border-color: #b9c7d8;
    box-shadow: 0 7px 18px rgba(15, 23, 42, 0.1);
  }
  .pb-step.selected {
    border-color: #818cf8;
    box-shadow: 0 0 0 3px rgba(99, 102, 241, 0.16), 0 7px 18px rgba(15, 23, 42, 0.08);
  }
  .pb-step.muted {
    opacity: 0.55;
  }
  .pb-node-head {
    display: flex;
    align-items: center;
    gap: 5px;
    min-height: 25px;
  }
  .pb-icon {
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    width: 25px;
    height: 25px;
    border-radius: 7px;
    color: var(--pp-brand);
    background: #e8f0ff;
  }
  .pb-icon.lookup,
  .pb-icon.pattern {
    color: var(--pp-purple);
    background: #f1eafe;
  }
  .pb-icon.truncate,
  .pb-icon.dedupe {
    color: #b45309;
    background: #fef3c7;
  }
  .pb-icon.fill {
    color: #047857;
    background: #d1fae5;
  }
  .pb-icon.profile {
    color: var(--pp-purple);
    background: #f1eafe;
  }
  .pb-icon.source {
    color: #1d4ed8;
    background: #e0e7ff;
  }
  .pb-icon.output {
    color: #047857;
    background: #d1fae5;
  }
  .pb-icon.table {
    width: 23px;
    height: 23px;
    color: var(--pp-purple);
    background: #f1eafe;
  }
  .pb-kicker {
    color: var(--pp-faint);
    font-size: 7.5px;
    font-weight: 850;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }
  .pb-node .pp-switch {
    margin-left: auto;
    width: 24px;
    height: 14px;
  }
  .pb-node .pp-switch::after {
    width: 10px;
    height: 10px;
  }
  .pb-node .pp-switch.on::after {
    left: 12px;
  }
  .pb-node > strong {
    display: block;
    margin-top: 6px;
    overflow: hidden;
    font-size: 10.5px;
    font-weight: 750;
    letter-spacing: -0.005em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pb-node > small {
    display: block;
    margin-top: 2px;
    overflow: hidden;
    color: var(--pp-muted);
    font-size: 8.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pb-node > small code {
    color: var(--pp-brand-dark);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 8px;
  }
  .pb-node-foot {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
    margin-top: auto;
    padding-top: 6px;
  }
  .pb-tag {
    display: inline-flex;
    align-items: center;
    padding: 2px 5px;
    border-radius: 999px;
    color: #475569;
    background: #f1f5f9;
    font-size: 7.5px;
    font-weight: 650;
    white-space: nowrap;
  }
  .pb-tag.warn {
    color: #92400e;
    background: #fef3c7;
  }
  .pb-tag.danger {
    color: #991b1b;
    background: #fee2e2;
  }
  .pb-tag.ok {
    color: #047857;
    background: #d1fae5;
  }
  .pb-mini {
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
    margin-top: 7px;
    overflow: hidden;
  }
  .pb-mini span {
    padding: 2px 5px;
    border-radius: 999px;
    color: var(--pp-purple);
    background: #f5f3ff;
    font-size: 7.5px;
    white-space: nowrap;
  }
  .pb-table-node {
    position: absolute;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 8px 10px;
    border: 1px dashed #c4b5fd;
    border-radius: 9px;
    color: var(--pp-ink);
    background: #fbf9ff;
    text-align: left;
    box-shadow: 0 3px 8px rgba(109, 40, 217, 0.06);
  }
  .pb-table-node:hover {
    border-color: #a78bfa;
    background: #f7f2ff;
  }
  .pb-table-node.problem {
    border-color: #fca5a5;
    background: #fffafa;
  }
  .pb-table-node.problem small {
    color: #b91c1c;
  }
  .pb-table-node strong,
  .pb-table-node small {
    display: block;
  }
  .pb-table-node strong {
    font-size: 9px;
    font-weight: 700;
  }
  .pb-table-node small {
    margin-top: 1px;
    color: var(--pp-muted);
    font-size: 7.5px;
  }
  .pb-inspector {
    position: absolute;
    top: 14px;
    right: 14px;
    bottom: 14px;
    z-index: 4;
    display: flex;
    flex-direction: column;
    width: 300px;
    overflow: hidden;
    border: 1px solid var(--pp-line);
    border-radius: 12px;
    background: #fff;
    box-shadow: 0 16px 40px rgba(15, 23, 42, 0.16);
  }
  .pb-inspector-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 11px 12px;
    border-bottom: 1px solid var(--pp-line-soft);
  }
  .pb-inspector-title {
    min-width: 0;
    flex: 1;
  }
  .pb-inspector-title strong,
  .pb-inspector-title small {
    display: block;
  }
  .pb-inspector-title strong {
    overflow: hidden;
    font-size: 11px;
    font-weight: 750;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pb-inspector-title small {
    margin-top: 1px;
    color: var(--pp-faint);
    font-size: 8.5px;
  }
  .pb-inspector-body {
    flex: 1;
    overflow: auto;
    padding: 12px;
  }
  .pb-field {
    margin-bottom: 12px;
  }
  .pb-field > .pb-label {
    display: block;
    margin-bottom: 4px;
    color: var(--pp-muted);
    font-size: 8px;
    font-weight: 800;
    letter-spacing: 0.09em;
    text-transform: uppercase;
  }
  .pb-field-hint {
    margin: 3px 0 0;
    color: var(--pp-faint);
    font-size: 8px;
    line-height: 1.4;
  }
  .pb-field-hint code {
    color: var(--pp-brand-dark);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 7.5px;
  }
  .pb-source {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
    margin: 6px 0;
    padding: 6px 7px;
    border: 1px solid #dbeafe;
    border-radius: 7px;
    background: #f8fbff;
  }
  .pb-source-kind {
    padding: 1px 5px;
    border-radius: 999px;
    color: #1d4ed8;
    background: #e0edff;
    font-size: 7px;
    font-weight: 800;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .pb-source-kind.csytab {
    color: #6d28d9;
    background: #f1eafe;
  }
  .pb-source-kind.csv {
    color: #b45309;
    background: #fef3c7;
  }
  .pb-source-label {
    min-width: 0;
    flex: 1;
    overflow: hidden;
    color: var(--pp-ink);
    font-size: 8px;
    font-weight: 650;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pb-source-confidence {
    font-size: 7px;
    font-weight: 700;
  }
  .pb-source-confidence.metadata {
    color: var(--pp-green);
  }
  .pb-source-confidence.candidate {
    color: var(--pp-amber);
  }
  .pb-source-confidence.custom {
    color: #b45309;
  }
  .pb-check {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 2px 0 12px;
    font-size: 9.5px;
  }
  .pb-check input {
    accent-color: var(--pp-brand);
  }
  .pb-coverage {
    margin: 7px 0 12px;
    padding: 9px;
    border: 1px solid #ede9fe;
    border-radius: 8px;
    background: #fbf9ff;
  }
  .pb-coverage > div:first-child {
    display: flex;
    justify-content: space-between;
    color: var(--pp-muted);
    font-size: 8.5px;
  }
  .pb-coverage strong {
    color: var(--pp-ink);
  }
  .pb-bar {
    height: 5px;
    margin-top: 6px;
    overflow: hidden;
    border-radius: 99px;
    background: #ede9fe;
  }
  .pb-bar span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: #10b981;
  }
  .pb-bar span.partial {
    background: #f59e0b;
  }
  .pb-coverage p {
    margin: 7px 0 4px;
    color: #92400e;
    font-size: 8.5px;
    word-break: break-word;
  }
  .pb-coverage p.pb-over {
    color: #b91c1c;
    font-weight: 650;
  }
  .pb-coverage button {
    padding: 0;
    border: 0;
    color: var(--pp-purple);
    background: transparent;
    font-size: 8.5px;
    font-weight: 650;
    text-decoration: underline;
  }
  .pb-preview {
    margin-top: 10px;
    padding-top: 9px;
    border-top: 1px solid var(--pp-line-soft);
  }
  .pb-preview-head {
    display: flex;
    justify-content: space-between;
    color: var(--pp-muted);
    font-size: 8.5px;
  }
  .pb-preview-warn {
    color: #b91c1c;
    font-weight: 700;
  }
  .pb-change {
    display: grid;
    grid-template-columns: 46px minmax(0, 1fr) 12px minmax(0, 1fr);
    align-items: baseline;
    gap: 3px;
    padding: 5px 0;
    border-bottom: 1px solid var(--pp-line-soft);
    font-size: 8.5px;
  }
  .pb-change-row {
    color: var(--pp-faint);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 7.5px;
  }
  .pb-change-before {
    color: var(--pp-muted);
    text-decoration: line-through;
    text-decoration-color: #fca5a5;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .pb-change-arrow {
    color: var(--pp-faint);
    text-align: center;
  }
  .pb-change-after {
    color: var(--pp-ink);
    font-weight: 650;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .pb-none {
    margin: 8px 0;
    color: var(--pp-faint);
    font-size: 9px;
  }
  .pb-inspector-foot {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 8px 11px;
    border-top: 1px solid var(--pp-line-soft);
  }
  .pb-inspector-foot .pp-btn-icon {
    width: 26px;
    height: 26px;
  }
  .pb-remove {
    margin-left: auto;
    padding: 3px 0;
    border: 0;
    color: #b91c1c;
    background: transparent;
    font-size: 8.5px;
    font-weight: 650;
  }
  .pb-zoom {
    position: absolute;
    bottom: 14px;
    left: 14px;
    z-index: 3;
    display: flex;
    align-items: center;
    gap: 1px;
    padding: 3px;
    border: 1px solid var(--pp-line);
    border-radius: 9px;
    background: #fff;
    box-shadow: 0 4px 12px rgba(15, 23, 42, 0.1);
  }
  .pb-zoom button {
    display: grid;
    place-items: center;
    min-width: 25px;
    height: 25px;
    padding: 0 5px;
    border: 0;
    border-radius: 6px;
    color: var(--pp-muted);
    background: transparent;
    font-size: 11px;
    font-weight: 700;
  }
  .pb-zoom button:hover {
    background: #f1f5f9;
  }
  .pb-zoom span {
    min-width: 34px;
    color: var(--pp-ink);
    font-size: 9px;
    text-align: center;
  }
  .pb-zoom .pb-fit {
    font-size: 8.5px;
  }
  .pb-hint {
    position: absolute;
    bottom: 18px;
    left: 50%;
    z-index: 2;
    margin: 0;
    padding: 4px 8px;
    border-radius: 6px;
    color: var(--pp-faint);
    background: rgba(248, 250, 252, 0.9);
    font-size: 8.5px;
    transform: translateX(-50%);
    white-space: nowrap;
  }
  .pb-inspector-open {
    position: absolute;
    top: 14px;
    right: 14px;
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 7px 9px;
    border: 1px solid var(--pp-line);
    border-radius: 8px;
    color: var(--pp-muted);
    background: #fff;
    box-shadow: 0 4px 12px rgba(15, 23, 42, 0.08);
    font-size: 9px;
    font-weight: 650;
  }
  @media (max-width: 1100px) {
    .pb-search {
      display: none;
    }
    .pb-plan .pp-eyebrow,
    .pb-saved {
      display: none;
    }
  }
</style>
