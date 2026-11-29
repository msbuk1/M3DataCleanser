<!--
  Throwaway prototype: three variants of the cleansing plan page,
  switchable via ?variant= on the /prototype/cleansing-plan route.
  Variant A = pipeline, B = canvas, C = column matrix.
-->
<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { replaceState } from "$app/navigation";
  import Icon from "./Icon.svelte";
  import TablesDrawer from "./TablesDrawer.svelte";
  import VariantA from "./VariantA.svelte";
  import VariantB from "./VariantB.svelte";
  import VariantC from "./VariantC.svelte";
  import {
    ACTIONS,
    DEFAULT_TABLE,
    buildFindings,
    initialPlan,
    rawRows,
    runPlan,
    tableColumn,
    conversionTables,
    type Step,
    type StepKind,
  } from "./data";
  import "./prototype.css";

  const VARIANTS = { A: "Pipeline", B: "Canvas / set", C: "Column matrix" } as const;
  type VariantKey = keyof typeof VARIANTS;

  let variant = $state<VariantKey>("A");
  let plan = $state<Step[]>(structuredClone(initialPlan));
  let selectedId = $state(plan[0]?.id ?? "");
  let planName = $state("Supplier master cleanup");
  let dirty = $state(false);
  let savedAt = $state("2 min ago");
  let toast = $state("");
  let tablesOpen = $state(false);
  let activeTableId = $state("payment-terms");
  let activeTableColumn = $state("PAY_TERM");
  let toastTimer: ReturnType<typeof setTimeout> | undefined;

  let run = $derived(runPlan(rawRows, plan, conversionTables));
  let findings = $derived(buildFindings(rawRows, plan));
  let selectedStep = $derived(plan.find((step) => step.id === selectedId) ?? plan[0]);
  let selectedResult = $derived(selectedStep ? run.results[selectedStep.id] : undefined);

  onMount(() => {
    const param = new URLSearchParams(window.location.search).get("variant")?.toUpperCase();
    if (param && param in VARIANTS) variant = param as VariantKey;

    const onKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.altKey) return;
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT" || target.isContentEditable)) return;
      if (event.key === "ArrowLeft") cycle(-1);
      if (event.key === "ArrowRight") cycle(1);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  onDestroy(() => {
    if (toastTimer) clearTimeout(toastTimer);
  });

  function showToast(message: string) {
    toast = message;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = ""), 2400);
  }

  function setVariant(next: VariantKey) {
    variant = next;
    const url = new URL(window.location.href);
    url.searchParams.set("variant", next);
    void replaceState(url, {});
  }

  function cycle(delta: number) {
    const keys = Object.keys(VARIANTS) as VariantKey[];
    const index = keys.indexOf(variant);
    setVariant(keys[(index + delta + keys.length) % keys.length]);
  }

  function selectStep(id: string) {
    selectedId = id;
  }

  function toggleStep(id: string) {
    const step = plan.find((entry) => entry.id === id);
    if (!step) return;
    step.enabled = !step.enabled;
    dirty = true;
  }

  function moveStep(id: string, delta: number) {
    const index = plan.findIndex((entry) => entry.id === id);
    const target = index + delta;
    if (index < 0 || target < 0 || target >= plan.length) return;
    [plan[index], plan[target]] = [plan[target], plan[index]];
    selectedId = id;
    dirty = true;
  }

  function removeStep(id: string) {
    const index = plan.findIndex((entry) => entry.id === id);
    if (index < 0) return;
    plan.splice(index, 1);
    selectedId = plan[Math.min(index, plan.length - 1)]?.id ?? "";
    dirty = true;
  }

  function addStep(kind: StepKind, column?: string) {
    const action = ACTIONS.find((entry) => entry.kind === kind);
    if (!action) return;
    const targetColumn = column ?? selectedStep?.column ?? action.defaultColumn;
    const params = { ...action.params };
    if (kind === "lookup") params.tableId = DEFAULT_TABLE[targetColumn] ?? action.params.tableId;
    const step: Step = {
      id: `s${Date.now().toString(36)}`,
      kind,
      label: action.defaultLabel,
      column: targetColumn,
      params,
      enabled: true,
    };

    if (column) {
      let last = -1;
      plan.forEach((entry, index) => {
        if (entry.column === column) last = index;
      });
      if (last >= 0) plan.splice(last + 1, 0, step);
      else plan.push(step);
    } else {
      const index = plan.findIndex((entry) => entry.id === selectedId);
      plan.splice(index >= 0 ? index + 1 : plan.length, 0, step);
    }

    selectedId = step.id;
    dirty = true;
    showToast(`${action.name} added to ${targetColumn}`);
  }

  function updateStep(id: string, mutate: (step: Step) => void) {
    const step = plan.find((entry) => entry.id === id);
    if (!step) return;
    mutate(step);
    dirty = true;
  }

  function renamePlan(name: string) {
    planName = name;
    dirty = true;
  }

  function savePlan() {
    dirty = false;
    savedAt = "just now";
    showToast("Plan saved to the migration project");
  }

  function exportPlan() {
    const payload = {
      version: 1,
      name: planName,
      target: "CRS620 · Supplier master",
      source: "suppliers_raw.xlsx",
      savedAt: new Date().toISOString(),
      steps: plan,
      tables: conversionTables.map((table) => ({
        id: table.id,
        name: table.name,
        source: table.source,
        rows: table.rows,
      })),
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = "supplier-master-cleansing-plan.json";
    document.body.append(anchor);
    anchor.click();
    anchor.remove();
    URL.revokeObjectURL(url);
    showToast("Plan JSON exported");
  }

  function openTables(tableId: string, column: string) {
    activeTableId = tableId;
    activeTableColumn = column;
    tablesOpen = true;
  }

  function selectTable(id: string) {
    activeTableId = id;
    activeTableColumn = tableColumn(id);
  }

  function openPipelineFromSet(targetId: string) {
    if (targetId !== "crs620") return;
    const groupStep = plan.find((step) => step.column === "SUPPLIER_GROUP");
    if (groupStep) selectedId = groupStep.id;
    setVariant("A");
  }
</script>

<svelte:head>
  <title>Cleansing plan prototype · M3 Migration Workbench</title>
</svelte:head>

{#if variant === "A"}
  <VariantA
    {plan}
    {selectedId}
    {selectedStep}
    {selectedResult}
    {run}
    {findings}
    tables={conversionTables}
    {planName}
    {dirty}
    {savedAt}
    onselect={selectStep}
    ontoggle={toggleStep}
    onmove={moveStep}
    onremove={removeStep}
    onadd={addStep}
    onsave={savePlan}
    onexport={exportPlan}
    onopenTables={openTables}
    onrename={renamePlan}
    onupdate={updateStep}
  />
{:else if variant === "B"}
  <VariantB
    {plan}
    {selectedId}
    {selectedStep}
    {selectedResult}
    {run}
    {findings}
    tables={conversionTables}
    {planName}
    {dirty}
    {savedAt}
    onselect={selectStep}
    ontoggle={toggleStep}
    onmove={moveStep}
    onremove={removeStep}
    onadd={addStep}
    onsave={savePlan}
    onexport={exportPlan}
    onopenTables={openTables}
    onrename={renamePlan}
    onupdate={updateStep}
    onopenPipeline={openPipelineFromSet}
  />
{:else}
  <VariantC
    {plan}
    {selectedId}
    {selectedStep}
    {selectedResult}
    {run}
    {findings}
    tables={conversionTables}
    {planName}
    {dirty}
    {savedAt}
    onselect={selectStep}
    ontoggle={toggleStep}
    onmove={moveStep}
    onremove={removeStep}
    onadd={addStep}
    onsave={savePlan}
    onexport={exportPlan}
    onopenTables={openTables}
    onrename={renamePlan}
    onupdate={updateStep}
  />
{/if}

{#if tablesOpen}
  <TablesDrawer
    tables={conversionTables}
    {activeTableId}
    column={activeTableColumn}
    rows={rawRows}
    onclose={() => (tablesOpen = false)}
    onselect={selectTable}
  />
{/if}

{#if toast}
  <div class="pp-toast"><Icon name="check" size={14} /> {toast}</div>
{/if}

{#if !tablesOpen}
  <div class="switcher" role="navigation" aria-label="Prototype variants">
    <span class="switcher-proto"><span></span> PROTOTYPE</span>
    <button onclick={() => cycle(-1)} aria-label="Previous variant">←</button>
    <span class="switcher-label"><b>{variant}</b> · {VARIANTS[variant]}</span>
    <button onclick={() => cycle(1)} aria-label="Next variant">→</button>
    <span class="switcher-hint">← →</span>
  </div>
{/if}

<style>
  .switcher {
    position: fixed;
    bottom: 16px;
    left: 50%;
    z-index: 100;
    display: flex;
    align-items: center;
    gap: 1px;
    padding: 4px 5px 4px 10px;
    border: 1px solid #1f2937;
    border-radius: 999px;
    color: #f8fafc;
    background: #111827;
    box-shadow: 0 14px 34px rgba(15, 23, 42, 0.38);
    transform: translateX(-50%);
  }
  .switcher-proto {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    margin-right: 5px;
    padding-right: 10px;
    border-right: 1px solid #374151;
    color: #94a3b8;
    font-size: 7.5px;
    font-weight: 800;
    letter-spacing: 0.13em;
  }
  .switcher-proto span {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: #fbbf24;
    box-shadow: 0 0 0 3px rgba(251, 191, 36, 0.16);
  }
  .switcher button {
    display: grid;
    place-items: center;
    width: 27px;
    height: 27px;
    border: 0;
    border-radius: 50%;
    color: #e2e8f0;
    background: transparent;
    font-size: 14px;
    line-height: 1;
  }
  .switcher button:hover {
    background: #1f2937;
  }
  .switcher-label {
    min-width: 142px;
    color: #cbd5e1;
    font-size: 10px;
    font-weight: 600;
    text-align: center;
    white-space: nowrap;
  }
  .switcher-label b {
    color: #5eead4;
  }
  .switcher-hint {
    padding: 0 7px 0 5px;
    color: #64748b;
    font-size: 8px;
    letter-spacing: 0.05em;
  }
</style>
