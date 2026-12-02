<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";

  import type {
    CleansingPlan,
    ConversionCoverage,
    ConversionMapping,
    ConversionTable,
    M3CodePage,
    PlanApplyResult,
    PlanPage,
    PlanParams,
    PlanSaveResult,
    PlanStep,
    PlanTracePage,
    ProjectSnapshot,
    SourceProfile,
    SourceStatus,
    TargetRun,
    TargetSummary,
  } from "$lib/workbench-types";

  type Props = {
    run: TargetRun;
    target?: TargetSummary;
    sourceStatus: SourceStatus | null;
    onclose: () => void;
    onproject: (project: ProjectSnapshot) => void;
    onnotice: (message: string) => void;
    mode?: "modal" | "page";
  };

  let {
    run,
    target,
    sourceStatus,
    onclose,
    onproject,
    onnotice,
    mode = "modal",
  }: Props = $props();

  type ActionMeta = {
    op: string;
    name: string;
    group: "Clean" | "Convert" | "Shape";
    description: string;
    defaultLabel: string;
    defaults: PlanParams;
  };

  const ACTIONS: ActionMeta[] = [
    {
      op: "trim",
      name: "Trim whitespace",
      group: "Clean",
      description: "Remove edge spaces; optionally collapse inner runs.",
      defaultLabel: "Trim whitespace",
      defaults: { mode: "both", collapse_inner: true },
    },
    {
      op: "trim",
      name: "Collapse spaces",
      group: "Clean",
      description: "Turn repeated spaces or tabs into one space, without trimming the ends.",
      defaultLabel: "Collapse spaces",
      defaults: { mode: "none", collapse_inner: true },
    },
    {
      op: "find_replace",
      name: "Remove all spaces",
      group: "Clean",
      description: "Delete every space, tab, and line break in the value.",
      defaultLabel: "Remove all spaces",
      defaults: {
        find: "\\s+",
        replace: "",
        regex: true,
        whole_cell: false,
        case_sensitive: true,
      },
    },
    {
      op: "change_case",
      name: "Change case",
      group: "Clean",
      description: "UPPER, lower, or Title case.",
      defaultLabel: "Change case",
      defaults: { case: "title" },
    },
    {
      op: "find_replace",
      name: "Find and replace",
      group: "Clean",
      description: "Replace text, with optional regex or whole-cell matching.",
      defaultLabel: "Find and replace",
      defaults: { find: ".", replace: "", regex: false, whole_cell: false, case_sensitive: true },
    },
    {
      op: "truncate",
      name: "Truncate",
      group: "Clean",
      description: "Cap a value at a fixed character length.",
      defaultLabel: "Truncate",
      defaults: { length: 40 },
    },
    {
      op: "normalize_number",
      name: "Normalize number",
      group: "Convert",
      description: "Parse separators and parentheses into a decimal or integer.",
      defaultLabel: "Normalize number",
      defaults: { output_type: "decimal" },
    },
    {
      op: "normalize_date",
      name: "Normalize date",
      group: "Convert",
      description: "Convert common dates and Excel serials to YYYYMMDD.",
      defaultLabel: "Normalize date",
      defaults: { dayfirst: false },
    },
    {
      op: "map_codes",
      name: "Map code domain",
      group: "Convert",
      description: "Translate a value by code-domain aliases.",
      defaultLabel: "Map code domain",
      defaults: { table_id: "", domain: "" },
    },
    {
      op: "lookup",
      name: "Conversion table",
      group: "Convert",
      description: "Map values with a shared or project conversion table.",
      defaultLabel: "Map values",
      defaults: { table_id: "", unmapped: "keep" },
    },
    {
      op: "pattern",
      name: "Normalize pattern",
      group: "Convert",
      description: "Keep digits or build an E.164 phone value.",
      defaultLabel: "Normalize pattern",
      defaults: { format: "e164" },
    },
    {
      op: "fill",
      name: "Fill blanks",
      group: "Shape",
      description: "Replace blank cells with a default value.",
      defaultLabel: "Fill blanks",
      defaults: { value: "UNKNOWN" },
    },
    {
      op: "fill_defaults",
      name: "Fill defaults (legacy)",
      group: "Shape",
      description: "Legacy fill operation with the same behavior.",
      defaultLabel: "Fill defaults",
      defaults: { fill_value: "UNKNOWN" },
    },
    {
      op: "drop_duplicates",
      name: "Deduplicate",
      group: "Shape",
      description: "Keep the first or last row for the selected key.",
      defaultLabel: "Deduplicate",
      defaults: { keep: "first" },
    },
  ];

  const DOMAIN_COLUMNS: Record<string, string[]> = {
    country: ["COUNTRY", "CSCD", "COUNTRY_CODE"],
    currency: ["CURRENCY", "CUCD"],
    uom: ["UNMS", "UOM"],
    status: ["STATUS", "STAT"],
    payment: ["TEPY", "PAY_TERM", "PAYMENT_TERMS"],
    account: ["ACCOUNT_TYPE"],
  };

  const PAGE_SIZE = 50;

  let plan = $state<CleansingPlan>({
    schema_version: 1,
    version: 0,
    updated_at: 0,
    notes: "",
    steps: [],
  });
  let dirty = $state(false);
  let profile = $state<SourceProfile | null>(null);
  let tables = $state<ConversionTable[]>([]);
  let summary = $state<PlanApplyResult | null>(null);
  let trace = $state<PlanTracePage | null>(null);
  let preview = $state<PlanPage | null>(null);
  let coverage = $state<ConversionCoverage | null>(null);
  let selectedId = $state("");
  let selectedTableId = $state("");
  let editingTable = $state<ConversionTable | null>(null);
  let editBusy = $state(false);
  let editError = $state("");
  let syncOpen = $state(false);
  let syncTargetId = $state<string | null>(null);
  let syncCodeType = $state("TEPY");
  let syncName = $state("");
  let syncPage = $state<M3CodePage | null>(null);
  let syncBusy = $state(false);
  let syncError = $state("");

  const STCO_INFO: Record<
    string,
    { label: string; domain: string; length: number | null; program: string }
  > = {
    CSCD: { label: "Country codes", domain: "country", length: 3, program: "CRS045" },
    TEPY: { label: "Payment terms", domain: "payment", length: 3, program: "CRS075" },
    CUCD: { label: "Currency codes", domain: "currency", length: 3, program: "CRS055" },
    UNIT: { label: "Units of measure", domain: "uom", length: 3, program: "CRS050" },
    MODL: { label: "Delivery methods", domain: "delivery_method", length: null, program: "CRS070" },
    TEDL: { label: "Delivery terms", domain: "delivery_terms", length: null, program: "CRS065" },
    PYME: { label: "Payment methods", domain: "payment_method", length: null, program: "CRS076" },
    LNCD: { label: "System languages", domain: "language", length: 3, program: "CRS010" },
    CUGP: { label: "Customer groups", domain: "customer_group", length: 3, program: "CRS090" },
    ITGR: { label: "Item groups", domain: "item_group", length: 3, program: "CRS025" },
    ITCL: { label: "Product groups", domain: "product_group", length: 3, program: "CRS035" },
    ARCD: { label: "Reason codes", domain: "reason_code", length: null, program: "CRS105" },
  };
  let traceColumn = $state("");
  let activeTab = $state<"trace" | "preview" | "tables">("trace");
  let selectedActionName = $state("");
  let newColumn = $state("");
  let busy = $state(false);
  let applying = $state(false);
  let error = $state("");
  let localNotice = $state("");
  let traceOffset = $state(0);
  let previewOffset = $state(0);
  let coverageRequest = 0;

  let columns = $derived(profile?.table.columns ?? []);
  let columnNames = $derived(columns.map((column) => column.name));
  let selectedStep = $derived(plan.steps.find((step) => step.id === selectedId) ?? null);
  let selectedTable = $derived(tables.find((table) => table.id === selectedTableId) ?? null);
  let selectedSummary = $derived(
    summary?.steps.find((step) => step.step_id === selectedId) ?? null,
  );
  let stepsSummary = $derived(summary?.steps ?? []);
  let actionGroups = $derived(["Clean", "Convert", "Shape"] as const);
  let selectedAction = $derived(ACTIONS.find((action) => action.name === selectedActionName) ?? null);
  let traceStages = $derived(trace?.stages ?? summary?.trace_stages ?? []);
  let tracePages = $derived(
    trace ? Math.max(1, Math.ceil(trace.total_rows / PAGE_SIZE)) : 0,
  );
  let previewPages = $derived(
    preview ? Math.max(1, Math.ceil(preview.total_rows / PAGE_SIZE)) : 0,
  );
  let overLengthCount = $derived(
    summary?.steps.reduce((total, step) => total + step.over_length_values.length, 0) ?? 0,
  );
  let sourceStale = $derived(sourceStatus !== null && sourceStatus.state !== "ok");

  $effect(() => {
    if (columnNames.length > 0 && !columnNames.includes(newColumn)) {
      newColumn = columnNames[0];
    }
  });

  onMount(() => {
    void load();
  });

  $effect(() => {
    const step = selectedStep;
    if (!profile || !step || !["lookup", "map_codes"].includes(step.op) || !step.column) {
      coverage = null;
      return;
    }
    const tableId = tableIdForStep(step);
    const column = step.column;
    if (!tableId) {
      coverage = null;
      return;
    }
    void loadCoverage(tableId, column);
  });

  function closePanel() {
    if (dirty && !window.confirm("Discard unsaved plan changes?")) return;
    onclose();
  }

  async function load() {
    busy = true;
    error = "";
    try {
      const [loadedPlan, loadedProfile, loadedTables] = await Promise.all([
        invoke<CleansingPlan>("plan_get", { targetRunId: run.id }),
        invoke<SourceProfile>("source_profile", { targetRunId: run.id }).catch(() => null),
        invoke<ConversionTable[]>("conversion_list").catch(() => []),
      ]);
      plan = loadedPlan;
      profile = loadedProfile;
      tables = loadedTables;
      selectedId = plan.steps[0]?.id ?? "";
      selectedTableId = tables[0]?.id ?? "";
      traceColumn =
        plan.steps.find((step) => step.column)?.column ??
        columnNames[0] ??
        "";
      if (!loadedProfile && !sourceStale) {
        error = "The source profile could not be loaded. Check or relink the source.";
      }
      if (plan.steps.length > 0 && !sourceStale) {
        await applyPlan(true);
      }
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = false;
    }
  }

  async function refreshTables() {
    try {
      tables = await invoke<ConversionTable[]>("conversion_list");
      if (!tables.some((table) => table.id === selectedTableId)) {
        selectedTableId = tables[0]?.id ?? "";
      }
    } catch (reason) {
      error = String(reason);
    }
  }

  function newId(): string {
    if (typeof crypto !== "undefined" && "randomUUID" in crypto) {
      return crypto.randomUUID();
    }
    return `step-${Date.now()}-${Math.floor(Math.random() * 100000)}`;
  }

  function tableIdForStep(step: PlanStep | null): string {
    if (!step) return "";
    if (step.params.table_id) return step.params.table_id;
    const domain = step.params.domain;
    if (domain) return tables.find((table) => table.domain === domain)?.id ?? "";
    return "";
  }

  function tableForColumn(column: string | null): ConversionTable | undefined {
    if (!column) return undefined;
    for (const [domain, names] of Object.entries(DOMAIN_COLUMNS)) {
      if (names.includes(column)) {
        return tables.find((table) => table.domain === domain);
      }
    }
    return undefined;
  }

  function defaultColumn(op: string): string | null {
    if (columnNames.length === 0) return null;
    if (op === "trim") {
      return columns.find((column) => column.whitespace > 0)?.name ?? columnNames[0];
    }
    if (op === "change_case") {
      return columns.find((column) => column.case_collisions > 0)?.name ?? columnNames[0];
    }
    if (op === "truncate") {
      return [...columns].sort((a, b) => b.max_length - a.max_length)[0]?.name ?? columnNames[0];
    }
    if (op === "fill" || op === "fill_defaults") {
      return columns.find((column) => column.missing > 0)?.name ?? columnNames[0];
    }
    if (op === "lookup" || op === "map_codes") {
      for (const column of columnNames) {
        if (tableForColumn(column)) return column;
      }
      return columnNames[0];
    }
    if (op === "pattern") {
      return columns.find((column) => column.patterns.length > 1)?.name ?? columnNames[0];
    }
    if (op === "drop_duplicates") {
      return columnNames.find((column) => column === "ITNO") ??
        columns.find((column) => column.repeated_values > 0)?.name ??
        columnNames[0];
    }
    return columnNames[0];
  }

  function addStep(action: ActionMeta, columnOverride: string | null = null) {
    if (sourceStale) {
      error = "Relink the source before adding a cleansing step.";
      return;
    }
    const column = columnOverride ?? defaultColumn(action.op);
    const defaults = { ...action.defaults };
    if (action.op === "lookup" || action.op === "map_codes") {
      const table = tableForColumn(column) ?? tables[0];
      if (table) {
        defaults.table_id = table.id;
        defaults.domain = table.domain ?? "";
      }
    }
    const step: PlanStep = {
      id: newId(),
      op: action.op,
      label: action.defaultLabel,
      column,
      params: defaults,
      enabled: true,
      note: "",
    };
    plan.steps.push(step);
    selectedId = step.id;
    dirty = true;
    localNotice = `${action.name} added.`;
  }

  function addSelected() {
    if (!selectedAction) return;
    addStep(selectedAction, newColumn || null);
    selectedActionName = "";
  }

  function selectStep(step: PlanStep) {
    selectedId = step.id;
    const tableId = tableIdForStep(step);
    if (tableId) selectedTableId = tableId;
    if (step.column && step.column !== traceColumn) {
      traceColumn = step.column;
      trace = null;
      traceOffset = 0;
      if (activeTab === "trace") {
        if (summary && !dirty && !applying && !sourceStale) {
          void changeTraceColumn(step.column);
        } else {
          void loadTrace(0, step.column);
        }
      }
    }
  }

  function patchStep(id: string, mutate: (step: PlanStep) => void) {
    const step = plan.steps.find((entry) => entry.id === id);
    if (!step) return;
    mutate(step);
    dirty = true;
  }

  function setParam(step: PlanStep, key: keyof PlanParams, value: PlanParams[keyof PlanParams]) {
    patchStep(step.id, (draft) => {
      draft.params[key] = value as never;
    });
  }

  function moveStep(id: string, delta: number) {
    const index = plan.steps.findIndex((step) => step.id === id);
    const target = index + delta;
    if (index < 0 || target < 0 || target >= plan.steps.length) return;
    const [step] = plan.steps.splice(index, 1);
    plan.steps.splice(target, 0, step);
    dirty = true;
  }

  function removeStep(id: string) {
    plan.steps = plan.steps.filter((step) => step.id !== id);
    if (selectedId === id) {
      selectedId = plan.steps[0]?.id ?? "";
    }
    dirty = true;
  }

  function toggleStep(step: PlanStep) {
    patchStep(step.id, (draft) => {
      draft.enabled = !draft.enabled;
    });
  }

  async function savePlan(silent = false): Promise<boolean> {
    try {
      const result = await invoke<PlanSaveResult>("plan_save", {
        targetRunId: run.id,
        plan,
      });
      plan = result.plan;
      dirty = false;
      summary = null;
      trace = null;
      preview = null;
      onproject(result.project);
      if (!silent) localNotice = `Plan saved as version ${result.plan.version}. Apply to refresh results.`;
      return true;
    } catch (reason) {
      error = String(reason);
      return false;
    }
  }

  async function applyPlan(silent = false) {
    if (sourceStale) {
      error = "The source has changed. Relink it before applying the plan.";
      return;
    }
    applying = true;
    error = "";
    try {
      if (dirty || plan.version === 0) {
        if (!(await savePlan(true))) return;
      }
      const column = traceColumn || selectedStep?.column || columnNames[0] || null;
      const result = await invoke<PlanApplyResult>("plan_apply", {
        targetRunId: run.id,
        traceColumn: column,
      });
      summary = result;
      traceOffset = 0;
      preview = null;
      if (result.trace_path && column) {
        await loadTrace(0, column);
      } else {
        trace = null;
      }
      if (activeTab === "preview") {
        await loadPreview(0);
      }
      if (!silent) localNotice = "Plan applied.";
    } catch (reason) {
      error = String(reason);
    } finally {
      applying = false;
    }
  }

  async function loadTrace(offset: number, column = traceColumn) {
    if (!column) return;
    try {
      trace = await invoke<PlanTracePage>("plan_trace_page", {
        targetRunId: run.id,
        column,
        offset,
        limit: PAGE_SIZE,
      });
      traceOffset = offset;
      error = "";
      activeTab = "trace";
    } catch (reason) {
      const message = String(reason);
      if (message.includes("Apply the plan with this column selected")) {
        trace = null;
        traceOffset = 0;
        return;
      }
      error = message;
    }
  }

  async function changeTraceColumn(column: string) {
    traceColumn = column;
    trace = null;
    preview = null;
    if (dirty || plan.version === 0) {
      if (!(await savePlan(true))) return;
    }
    if (summary) {
      applying = true;
      try {
        const result = await invoke<PlanApplyResult>("plan_apply", {
          targetRunId: run.id,
          traceColumn: column,
        });
        summary = result;
        if (result.trace_path) await loadTrace(0, column);
      } catch (reason) {
        error = String(reason);
      } finally {
        applying = false;
      }
    } else {
      await applyPlan(true);
    }
  }

  async function loadPreview(offset = 0) {
    try {
      preview = await invoke<PlanPage>("plan_page", {
        targetRunId: run.id,
        offset,
        limit: PAGE_SIZE,
      });
      previewOffset = offset;
    } catch (reason) {
      error = String(reason);
    }
  }

  async function openTab(tab: "trace" | "preview" | "tables") {
    activeTab = tab;
    if (tab === "preview" && !preview) {
      await loadPreview(0);
    }
    if (tab === "trace" && !trace && traceColumn) {
      await loadTrace(0);
    }
  }

  async function loadCoverage(tableId: string, column: string) {
    const token = ++coverageRequest;
    try {
      const result = await invoke<ConversionCoverage>("conversion_coverage", {
        targetRunId: run.id,
        tableId,
        column,
      });
      if (token === coverageRequest) coverage = result;
    } catch {
      if (token === coverageRequest) coverage = null;
    }
  }

  async function selectTable(table: ConversionTable) {
    selectedTableId = table.id;
    if (traceColumn) {
      await loadCoverage(table.id, traceColumn);
    }
  }

  function useTable(table: ConversionTable) {
    if (!selectedStep || !["lookup", "map_codes"].includes(selectedStep.op)) {
      selectedTableId = table.id;
      void loadCoverage(table.id, traceColumn);
      return;
    }
    patchStep(selectedStep.id, (draft) => {
      draft.params.table_id = table.id;
      draft.params.domain = table.domain ?? "";
    });
    selectedTableId = table.id;
    localNotice = `${table.name} selected for ${selectedStep.label}.`;
  }

  async function importTable() {
    const selected = await open({
      multiple: false,
      title: "Choose a conversion CSV",
      filters: [{ name: "Conversion CSV", extensions: ["csv"] }],
    });
    if (typeof selected !== "string") return;
    const stem = selected.split(/[\\/]/).pop()?.replace(/\.[^.]+$/, "") ?? "Custom conversion";
    const lengthText = window.prompt("Target field length for over-length checks (optional)", "");
    const targetLength =
      lengthText && /^\d+$/.test(lengthText.trim()) ? Number(lengthText.trim()) : null;
    busy = true;
    error = "";
    try {
      const table = await invoke<ConversionTable>("conversion_import_csv", {
        path: selected,
        name: stem,
        targetLength,
        domain: null,
      });
      await refreshTables();
      selectedTableId = table.id;
      localNotice = `${table.name} imported as a project table.`;
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = false;
    }
  }

  async function deleteTable(table: ConversionTable) {
    if (table.scope !== "project") return;
    if (!window.confirm(`Remove the project conversion table "${table.name}"?`)) return;
    busy = true;
    try {
      await invoke("conversion_delete_custom", { tableId: table.id });
      await refreshTables();
      localNotice = `${table.name} removed.`;
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = false;
    }
  }

  function openTableEditor(table: ConversionTable) {
    editError = "";
    const isProject = table.scope === "project";
    editingTable = {
      ...table,
      id: isProject ? table.id : "",
      name: isProject ? table.name : `${table.name} (project)`,
      scope: "project",
      source_kind: "custom",
      source_label: table.source_label,
      note: isProject ? table.note : `Project copy of ${table.name}.`,
      mappings: table.mappings.map((mapping) => ({ ...mapping })),
    };
  }

  function setDraftMapping(index: number, key: keyof ConversionMapping, value: string) {
    if (!editingTable) return;
    editingTable.mappings[index][key] = value;
  }

  function addDraftMapping() {
    editingTable?.mappings.push({ from: "", to: "", note: "" });
  }

  function removeDraftMapping(index: number) {
    editingTable?.mappings.splice(index, 1);
  }

  async function saveTableDraft() {
    if (!editingTable) return;
    editBusy = true;
    editError = "";
    try {
      const saved = await invoke<ConversionTable>("conversion_save", { table: editingTable });
      await refreshTables();
      selectedTableId = saved.id;
      editingTable = null;
      activeTab = "tables";
      localNotice = `${saved.name} saved as a project table.`;
      if (traceColumn) await loadCoverage(saved.id, traceColumn);
    } catch (reason) {
      editError = String(reason);
    } finally {
      editBusy = false;
    }
  }

  function cancelTableEdit() {
    editingTable = null;
    editError = "";
  }

  function openM3Sync() {
    syncTargetId = null;
    syncOpen = true;
    syncPage = null;
    syncError = "";
    syncCodeType = "TEPY";
    syncName = "M3 payment terms";
  }

  function openM3Rebuild(table: ConversionTable) {
    const derived = table.stco ?? (table.id.startsWith("custom-m3-") ? table.id.slice("custom-m3-".length) : "");
    syncTargetId = table.id;
    syncOpen = true;
    syncPage = null;
    syncError = "";
    syncCodeType = derived.toUpperCase();
    syncName = table.name;
  }

  function cancelM3Sync() {
    syncOpen = false;
    syncTargetId = null;
    syncPage = null;
    syncError = "";
  }

  function targetLengthForCodeType(code: string): number | null {
    return STCO_INFO[code]?.length ?? null;
  }

  function tableScopeLabel(table: ConversionTable): string {
    if (table.scope === "project") {
      if (table.source_kind === "m3" || table.stco || table.id.startsWith("custom-m3-")) {
        return "project · M3 snapshot";
      }
      if (table.source_kind === "custom") return "project · editable";
      return "project";
    }
    if (table.scope === "shared") return "shared · bundled";
    return `${table.scope} · ${table.source_kind}`;
  }

  function openTableMaintenance() {
    activeTab = "tables";
    const id = selectedStep?.params.table_id;
    if (id && tables.some((table) => table.id === id)) {
      selectedTableId = id;
    }
  }

  function stcoLabel(code: string): string {
    return STCO_INFO[code]?.label ?? `${code} codes`;
  }

  async function readM3Codes(more = false) {
    const code = syncCodeType.trim().toUpperCase();
    if (!code) {
      syncError = "Enter a CSYTAB code type (STCO).";
      return;
    }
    syncBusy = true;
    syncError = "";
    try {
      const page = await invoke<M3CodePage>("conversion_m3_preview", {
        codeType: code,
        startAfter: more ? (syncPage?.next_start ?? null) : null,
        pageSize: 500,
      });
      if (more && syncPage) {
        const seen = new Set(syncPage.values.map((value) => value.key));
        syncPage = {
          ...page,
          values: [
            ...syncPage.values,
            ...page.values.filter((value) => !seen.has(value.key)),
          ],
        };
      } else {
        syncPage = page;
        syncName = `M3 ${stcoLabel(code).toLowerCase()}`;
      }
    } catch (reason) {
      const message = String(reason);
      syncError = message.includes("Record does not exist")
        ? `No ${code} codes exist in company 750.`
        : message;
    } finally {
      syncBusy = false;
    }
  }

  async function saveM3Table() {
    if (!syncPage || syncPage.values.length === 0) return;
    syncBusy = true;
    syncError = "";
    const code = syncPage.code_type;
    const info = STCO_INFO[code];
    const existing = syncTargetId
      ? (tables.find((candidate) => candidate.id === syncTargetId) ?? null)
      : null;
    const table: ConversionTable = {
      id: existing?.id ?? `custom-m3-${code.toLowerCase()}`,
      name: syncName.trim() || `M3 ${stcoLabel(code).toLowerCase()}`,
      domain: info?.domain ?? existing?.domain ?? code.toLowerCase(),
      scope: "project",
      source_kind: "m3",
      source_label: `CRS175MI/LstGeneralCode · STCO=${code}`,
      target_length: info?.length ?? existing?.target_length ?? null,
      note: `${existing ? "Rebuilt" : "Synced"} from CSYTAB ${code} (${stcoLabel(code)}) via CRS175MI/LstGeneralCode · maintained in ${
        info?.program ?? "the M3 maintenance program"
      } · ${syncPage.values.length} values${syncPage.has_more ? " (first 500)" : ""}`,
      stco: code,
      synced_at: Math.floor(Date.now() / 1000),
      mappings: syncPage.values.map((value) => ({
        from: value.key,
        to: value.key,
        note: value.name,
      })),
    };
    try {
      const saved = await invoke<ConversionTable>("conversion_save", { table });
      await refreshTables();
      selectedTableId = saved.id;
      syncOpen = false;
      syncTargetId = null;
      syncPage = null;
      localNotice = `${saved.name} ${existing ? "rebuilt" : "synced"} from M3.`;
      if (traceColumn) await loadCoverage(saved.id, traceColumn);
    } catch (reason) {
      syncError = String(reason);
    } finally {
      syncBusy = false;
    }
  }

  function summaryFor(stepId: string) {
    return stepsSummary.find((step) => step.step_id === stepId);
  }

  function statusLabel(step: PlanStep): string {
    const result = summaryFor(step.id);
    if (!step.enabled) return "off";
    if (!result) return "not applied";
    if (result.status === "skipped") return "skipped";
    if (result.changed) return `${result.changed} changed`;
    if (result.removed) return `${result.removed} removed`;
    return "no change";
  }

  function opLabel(op: string): string {
    return ACTIONS.find((action) => action.op === op)?.name ?? op;
  }

  function formatTimestamp(seconds: number): string {
    if (!seconds) return "not saved";
    return new Date(seconds * 1000).toLocaleString(undefined, {
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function formatValue(value: string | number | boolean | null): string {
    if (value === null) return "";
    if (typeof value === "boolean") return value ? "true" : "false";
    const text = String(value);
    if (!text || text === text.trim()) return text;
    const leading = text.length - text.trimStart().length;
    const trailing = text.length - text.trimEnd().length;
    const marker = (count: number) => `${"␣".repeat(Math.min(count, 8))}${count > 8 ? "…" : ""}`;
    if (!text.trim()) return marker(text.length);
    return `${marker(leading)}${text.trim()}${marker(trailing)}`;
  }

</script>

<div class={mode === "page" ? "page-shell" : "overlay"}>
  {#if mode === "modal"}
    <button class="scrim" aria-label="Close plan panel" onclick={closePanel}></button>
  {/if}
  <div
    class={mode === "page" ? "panel page" : "panel"}
    role={mode === "page" ? "region" : "dialog"}
    aria-modal={mode === "modal" ? "true" : undefined}
    aria-label={`Cleansing plan for ${run.label}`}
  >
    <header class="head">
      <div class="head-copy">
        <p class="eyebrow">CLEANSING PLAN</p>
        <h2>{run.label}</h2>
        <p class="sub">
          {target?.entity ?? run.target_id}
          <span class="dot">·</span>
          Plan {plan.version ? `v${plan.version}` : "draft"}
          <span class="dot">·</span>
          {formatTimestamp(plan.updated_at)}
          {#if dirty}<span class="dirty">Unsaved changes</span>{/if}
        </p>
      </div>
      <div class="head-actions">
        <button class="secondary" onclick={openTableMaintenance}>Conversion tables</button>
        <button class="secondary" onclick={() => savePlan()} disabled={busy || applying || !dirty}>
          Save plan
        </button>
        <button class="primary" onclick={() => applyPlan()} disabled={busy || applying || sourceStale}>
          {applying ? "Applying…" : "Apply plan"}
        </button>
        <button
          class="close"
          class:back={mode === "page"}
          aria-label={mode === "page" ? "Back to project" : "Close"}
          onclick={closePanel}
        >{mode === "page" ? "← Project" : "×"}</button>
      </div>
    </header>

    <div class="summary-bar">
      <div><strong>{summary?.rows_after.toLocaleString() ?? "—"}</strong><span>rows after</span></div>
      <div><strong>{summary?.changed.toLocaleString() ?? "—"}</strong><span>changed</span></div>
      <div><strong>{summary?.removed.toLocaleString() ?? "—"}</strong><span>removed</span></div>
      <div><strong>{summary?.skipped.toLocaleString() ?? "—"}</strong><span>skipped</span></div>
      <div><strong>{summary?.unmapped.toLocaleString() ?? "—"}</strong><span>unmapped</span></div>
      <div class:blocking={summary?.blocking}>
        <strong>{overLengthCount.toLocaleString()}</strong><span>over length</span>
      </div>
      <div class="summary-note">
        {#if summary?.blocking}<span class="blocking-badge">Blocks approval</span>{/if}
        {localNotice || "Plan steps run in order; one action targets one column."}
      </div>
    </div>

    {#if sourceStale}
      <div class="banner warn">
        <strong>Source changed</strong>
        <span>Relink the source in the source panel before applying this plan.</span>
      </div>
    {/if}
    {#if error}
      <div class="banner error"><strong>Plan problem</strong><span>{error}</span></div>
    {/if}

    <div class="body">
        <section class="inspector">
          <div class="pane-head">
            <h3>Step inspector</h3>
            {#if selectedStep}<span>{opLabel(selectedStep.op)}</span>{/if}
          </div>
          <div class="inspector-scroll">
            <div class="add-step-form">
              <p class="form-title">Add a step</p>
              <label class="field">
                <span>Field</span>
                <select bind:value={newColumn} disabled={sourceStale || busy}>
                  {#each columnNames as column}<option value={column}>{column}</option>{/each}
                </select>
              </label>
              <label class="field">
                <span>Action</span>
                <select
                  aria-label="Action to add"
                  bind:value={selectedActionName}
                  disabled={sourceStale || busy}
                >
                  <option value="">Choose an action…</option>
                  {#each actionGroups as group}
                    <optgroup label={group}>
                      {#each ACTIONS.filter((action) => action.group === group) as action}
                        <option value={action.name}>{action.name}</option>
                      {/each}
                    </optgroup>
                  {/each}
                </select>
              </label>
              {#if selectedAction}<p class="action-help">{selectedAction.description}</p>{/if}
              <button
                class="primary add-button"
                onclick={addSelected}
                disabled={!selectedAction || sourceStale || busy}
              >Add to plan</button>
            </div>

            {#if selectedStep}
              <div class="edit-head">
                <strong>Editing step {String(plan.steps.findIndex((step) => step.id === selectedStep!.id) + 1).padStart(2, "0")}</strong>
                <span>{selectedStep.label}</span>
              </div>
              <label class="field">
                <span>Label</span>
                <input
                  value={selectedStep.label}
                  oninput={(event) => patchStep(selectedStep!.id, (step) => (step.label = event.currentTarget.value))}
                />
              </label>

              <div class="field-pair">
                <label class="field">
                  <span>Column</span>
                  <select
                    value={selectedStep.column ?? ""}
                    onchange={(event) => patchStep(selectedStep!.id, (step) => {
                      step.column = event.currentTarget.value || null;
                      if (step.op === "drop_duplicates") step.params.subset = step.column ? [step.column] : [];
                      if (["lookup", "map_codes"].includes(step.op)) {
                        const table = tableForColumn(step.column);
                        if (table) {
                          step.params.table_id = table.id;
                          step.params.domain = table.domain ?? "";
                        }
                      }
                    })}
                  >
                    {#if !selectedStep.column}<option value="">—</option>{/if}
                    {#each columnNames as column}<option value={column}>{column}</option>{/each}
                  </select>
                </label>
                <div class="field">
                  <span>Status</span>
                  <div class="readonly">{selectedStep.enabled ? "Enabled" : "Disabled"}</div>
                </div>
              </div>

              {#if selectedStep.op === "trim"}
                <div class="field-pair">
                  <label class="field">
                    <span>Mode</span>
                    <select
                      value={selectedStep.params.mode ?? "both"}
                      onchange={(event) => setParam(selectedStep!, "mode", event.currentTarget.value as PlanParams["mode"])}
                    >
                      <option value="both">Both ends</option>
                      <option value="leading">Leading</option>
                      <option value="trailing">Trailing</option>
                      <option value="none">No edge trim</option>
                    </select>
                  </label>
                  <label class="check">
                    <input
                      type="checkbox"
                      checked={Boolean(selectedStep.params.collapse_inner)}
                      onchange={(event) => setParam(selectedStep!, "collapse_inner", event.currentTarget.checked)}
                    />
                    Collapse inner spaces
                  </label>
                </div>
              {:else if selectedStep.op === "change_case"}
                <label class="field">
                  <span>Letter case</span>
                  <select
                    value={selectedStep.params.case ?? "title"}
                    onchange={(event) => setParam(selectedStep!, "case", event.currentTarget.value as PlanParams["case"])}
                  >
                    <option value="title">Title Case</option>
                    <option value="upper">UPPER</option>
                    <option value="lower">lower</option>
                  </select>
                </label>
              {:else if selectedStep.op === "find_replace"}
                <div class="field-pair">
                  <label class="field">
                    <span>Find</span>
                    <input
                      value={selectedStep.params.find ?? ""}
                      oninput={(event) => setParam(selectedStep!, "find", event.currentTarget.value)}
                    />
                  </label>
                  <label class="field">
                    <span>Replace</span>
                    <input
                      value={selectedStep.params.replace ?? ""}
                      oninput={(event) => setParam(selectedStep!, "replace", event.currentTarget.value)}
                    />
                  </label>
                </div>
                <div class="checks">
                  <label class="check">
                    <input type="checkbox" checked={Boolean(selectedStep.params.regex)} onchange={(event) => setParam(selectedStep!, "regex", event.currentTarget.checked)} />
                    Regex
                  </label>
                  <label class="check">
                    <input type="checkbox" checked={Boolean(selectedStep.params.whole_cell)} onchange={(event) => setParam(selectedStep!, "whole_cell", event.currentTarget.checked)} />
                    Whole cell
                  </label>
                  <label class="check">
                    <input type="checkbox" checked={selectedStep.params.case_sensitive !== false} onchange={(event) => setParam(selectedStep!, "case_sensitive", event.currentTarget.checked)} />
                    Case sensitive
                  </label>
                </div>
              {:else if selectedStep.op === "truncate"}
                <label class="field">
                  <span>Maximum length</span>
                  <input
                    type="number"
                    min="1"
                    max="10000"
                    value={selectedStep.params.length ?? 40}
                    oninput={(event) => setParam(selectedStep!, "length", Number(event.currentTarget.value))}
                  />
                </label>
              {:else if selectedStep.op === "normalize_number"}
                <label class="field">
                  <span>Output</span>
                  <select
                    value={selectedStep.params.output_type ?? "decimal"}
                    onchange={(event) => setParam(selectedStep!, "output_type", event.currentTarget.value as PlanParams["output_type"])}
                  >
                    <option value="decimal">Decimal</option>
                    <option value="int">Whole number</option>
                  </select>
                </label>
              {:else if selectedStep.op === "normalize_date"}
                <label class="check">
                  <input type="checkbox" checked={Boolean(selectedStep.params.dayfirst)} onchange={(event) => setParam(selectedStep!, "dayfirst", event.currentTarget.checked)} />
                  Day first (01/03 = 1 March)
                </label>
              {:else if selectedStep.op === "map_codes" || selectedStep.op === "lookup"}
                <label class="field">
                  <span>Conversion table</span>
                  <select
                    value={selectedStep.params.table_id ?? ""}
                    onchange={(event) => patchStep(selectedStep!.id, (step) => {
                      step.params.table_id = event.currentTarget.value;
                      step.params.domain = tables.find((table) => table.id === event.currentTarget.value)?.domain ?? "";
                    })}
                  >
                    {#each tables as table}<option value={table.id}>{table.name} · {table.scope}</option>{/each}
                  </select>
                </label>
                <div class="field-actions">
                  <button class="ghost field-link" onclick={openTableMaintenance}>Manage conversion tables →</button>
                </div>
                {#if selectedStep.op === "lookup"}
                  <label class="field">
                    <span>Unmapped values</span>
                    <select
                      value={selectedStep.params.unmapped ?? "keep"}
                      onchange={(event) => setParam(selectedStep!, "unmapped", event.currentTarget.value as PlanParams["unmapped"])}
                    >
                      <option value="keep">Keep unchanged</option>
                      <option value="blank">Blank</option>
                    </select>
                  </label>
                {/if}
                {#if coverage}
                  <div class="coverage">
                    <div class="coverage-head">
                      <strong>Source coverage · {coverage.column}</strong>
                      <span>{coverage.mapped_pct}%</span>
                    </div>
                    <div class="bar"><span style={`width:${coverage.mapped_pct}%`}></span></div>
                    <p>{coverage.mapped} mapped · {coverage.unmapped} unmapped of {coverage.total_distinct} distinct values</p>
                    {#if coverage.unmapped_values.length > 0}
                      <p class="values">Unmapped: {coverage.unmapped_values.slice(0, 8).join(", ")}</p>
                    {/if}
                    {#if coverage.over_length_values.length > 0}
                      <p class="values blocking">Over target length: {coverage.over_length_values.join(", ")}</p>
                    {/if}
                  </div>
                {/if}
              {:else if selectedStep.op === "pattern"}
                <label class="field">
                  <span>Pattern</span>
                  <select
                    value={selectedStep.params.format ?? "e164"}
                    onchange={(event) => setParam(selectedStep!, "format", event.currentTarget.value as PlanParams["format"])}
                  >
                    <option value="e164">E.164 phone</option>
                    <option value="digits">Digits only</option>
                  </select>
                </label>
              {:else if selectedStep.op === "fill" || selectedStep.op === "fill_defaults"}
                <label class="field">
                  <span>Fill value</span>
                  <input
                    value={selectedStep.op === "fill" ? selectedStep.params.value ?? "" : selectedStep.params.fill_value ?? ""}
                    oninput={(event) => setParam(selectedStep!, selectedStep!.op === "fill" ? "value" : "fill_value", event.currentTarget.value)}
                  />
                </label>
              {:else if selectedStep.op === "drop_duplicates"}
                <label class="field">
                  <span>Keep</span>
                  <select
                    value={selectedStep.params.keep ?? "first"}
                    onchange={(event) => setParam(selectedStep!, "keep", event.currentTarget.value as PlanParams["keep"])}
                  >
                    <option value="first">First row</option>
                    <option value="last">Last row</option>
                  </select>
                </label>
                {#if selectedSummary}
                  <p class="hint">{selectedSummary.removed} row(s) removed by this step.</p>
                {/if}
              {/if}

              <label class="field">
                <span>Note</span>
                <textarea
                  rows="2"
                  value={selectedStep.note}
                  oninput={(event) => patchStep(selectedStep!.id, (step) => (step.note = event.currentTarget.value))}
                ></textarea>
              </label>
              {#if selectedSummary?.message}
                <p class="skipped-note">{selectedSummary.message}</p>
              {/if}
            {:else}
              <div class="empty compact"><strong>No step selected.</strong><p>Add a step above, or select one in the plan.</p></div>
            {/if}
          </div>
        </section>

      <main class="workspace">
        <section class="pipeline">
          <div class="pane-head">
            <h3>Plan steps <span>{plan.steps.length}</span></h3>
          </div>
          <div class="pipeline-scroll">
            {#if plan.steps.length === 0}
              <div class="empty">
                <strong>No cleansing steps yet.</strong>
                <p>Add a step from the inspector on the left. Raw values stay unchanged until you apply the plan.</p>
              </div>
            {:else}
              {#each plan.steps as step, index}
                <div class="step-row" class:active={step.id === selectedId} class:disabled={!step.enabled}>
                  <button class="step-select" onclick={() => selectStep(step)}>
                    <span class="step-index">{String(index + 1).padStart(2, "0")}</span>
                    <span class="step-copy">
                      <strong>{step.label}</strong>
                      <small>{step.column ?? "table action"} · {statusLabel(step)}</small>
                    </span>
                    {#if summaryFor(step.id)}
                      {@const result = summaryFor(step.id)!}
                      <span class="step-counts">
                        {#if result.changed}<span>{result.changed}✓</span>{/if}
                        {#if result.removed}<span>{result.removed}−</span>{/if}
                        {#if result.skipped}<span class="warn-count">{result.skipped}!</span>{/if}
                      </span>
                    {/if}
                  </button>
                  <div class="step-controls">
                    <button class="icon" title={step.enabled ? "Disable" : "Enable"} onclick={() => toggleStep(step)}>
                      {step.enabled ? "◉" : "○"}
                    </button>
                    <button class="icon" title="Move up" onclick={() => moveStep(step.id, -1)} disabled={index === 0}>↑</button>
                    <button class="icon" title="Move down" onclick={() => moveStep(step.id, 1)} disabled={index === plan.steps.length - 1}>↓</button>
                    <button class="icon danger" title="Remove" onclick={() => removeStep(step.id)}>×</button>
                  </div>
                </div>
              {/each}
            {/if}
          </div>
        </section>


      </main>

      <aside class="right">
        <nav class="tabs">
          <button class:active={activeTab === "trace"} onclick={() => openTab("trace")}>Trace</button>
          <button class:active={activeTab === "preview"} onclick={() => openTab("preview")}>Preview</button>
          <button class:active={activeTab === "tables"} onclick={() => openTab("tables")}>Tables</button>
        </nav>

        <div class="right-body">
          {#if dirty}
            <div class="stale-note">Showing the last applied version. Apply to refresh.</div>
          {/if}
          {#if activeTab === "trace"}
            <div class="trace-controls">
              <select value={traceColumn} onchange={(event) => changeTraceColumn(event.currentTarget.value)}>
                {#each columnNames as column}<option value={column}>{column}</option>{/each}
              </select>
              <button class="secondary" onclick={() => loadTrace(traceOffset)} disabled={applying || !summary}>Refresh</button>
            </div>
            {#if applying}
              <div class="loading">Applying plan…</div>
            {:else if !trace}
              <div class="empty compact"><strong>No trace yet.</strong><p>Apply the plan to see raw → each step → final for this column.</p></div>
            {:else}
              <div class="stage-strip">
                {#each trace.stages as stage}
                  <span class:final={stage.index === trace.stages.length - 1}>
                    {stage.label}
                    <small>{stage.changed}✓{stage.removed ? ` · ${stage.removed}−` : ""} · {stage.rows} rows</small>
                  </span>
                {/each}
              </div>
              <div class="table-wrap">
                <table class="trace-table">
                  <thead>
                    <tr>
                      {#each trace.columns as column, index}
                        <th class:src={index === 0}>{index === 0 ? "src_row" : trace.stages[index - 1]?.label ?? column.name}</th>
                      {/each}
                    </tr>
                  </thead>
                  <tbody>
                    {#each trace.rows as row}
                      <tr>
                        {#each row as value, index}
                          <td class:src={index === 0}>{formatValue(value)}</td>
                        {/each}
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
              <div class="pager">
                <button class="secondary" disabled={traceOffset === 0} onclick={() => loadTrace(Math.max(0, traceOffset - PAGE_SIZE))}>Previous</button>
                <span>Page {Math.floor(traceOffset / PAGE_SIZE) + 1} of {tracePages}</span>
                <button class="secondary" disabled={traceOffset + trace.rows.length >= trace.total_rows} onclick={() => loadTrace(traceOffset + PAGE_SIZE)}>Next</button>
              </div>
            {/if}
          {:else if activeTab === "preview"}
            {#if !preview}
              <div class="empty compact"><strong>No cleaned preview yet.</strong><p>Apply the plan, then page the cleaned table.</p></div>
            {:else}
              <div class="pager top">
                <span>{preview.total_rows.toLocaleString()} rows after the plan</span>
                <button class="secondary" onclick={() => loadPreview(previewOffset)}>Refresh</button>
              </div>
              <div class="table-wrap">
                <table class="preview-table">
                  <thead>
                    <tr>{#each preview.columns as column}<th class:src={column.name === "src_row"}>{column.name}</th>{/each}</tr>
                  </thead>
                  <tbody>
                    {#each preview.rows as row}
                      <tr>{#each row as value, index}<td class:src={preview.columns[index]?.name === "src_row"}>{formatValue(value)}</td>{/each}</tr>
                    {/each}
                  </tbody>
                </table>
              </div>
              <div class="pager">
                <button class="secondary" disabled={previewOffset === 0} onclick={() => loadPreview(Math.max(0, previewOffset - PAGE_SIZE))}>Previous</button>
                <span>Page {Math.floor(previewOffset / PAGE_SIZE) + 1} of {previewPages}</span>
                <button class="secondary" disabled={previewOffset + preview.rows.length >= preview.total_rows} onclick={() => loadPreview(previewOffset + PAGE_SIZE)}>Next</button>
              </div>
            {/if}
          {:else}
            {#if editingTable}
              {@const draft = editingTable}
              <div class="table-editor">
                <div class="editor-head">
                  <h3>{draft.id ? "Edit conversion table" : "New project table"}</h3>
                  <span>Project-scoped</span>
                </div>
                <div class="editor-grid">
                  <label class="field">
                    <span>Name</span>
                    <input value={draft.name} oninput={(event) => (draft.name = event.currentTarget.value)} />
                  </label>
                  <label class="field">
                    <span>Domain</span>
                    <input
                      value={draft.domain ?? ""}
                      placeholder="e.g. payment"
                      oninput={(event) => (draft.domain = event.currentTarget.value || null)}
                    />
                  </label>
                  <label class="field">
                    <span>Target length</span>
                    <input
                      type="number"
                      min="1"
                      value={draft.target_length ?? ""}
                      oninput={(event) => {
                        const value = Number(event.currentTarget.value);
                        draft.target_length = value > 0 ? value : null;
                      }}
                    />
                  </label>
                </div>
                <label class="field">
                  <span>Note</span>
                  <input value={draft.note} oninput={(event) => (draft.note = event.currentTarget.value)} />
                </label>

                <div class="mapping-editor">
                  <div class="mapping-editor-head">
                    <span>From</span><span>To</span><span>Note</span><span></span>
                  </div>
                  <div class="mapping-editor-scroll">
                    {#each draft.mappings as mapping, index}
                      <div class="mapping-edit-row">
                        <input
                          value={mapping.from}
                          placeholder="Source value"
                          oninput={(event) => setDraftMapping(index, "from", event.currentTarget.value)}
                        />
                        <input
                          value={mapping.to}
                          placeholder="Target value"
                          oninput={(event) => setDraftMapping(index, "to", event.currentTarget.value)}
                        />
                        <input
                          value={mapping.note}
                          placeholder="Optional"
                          oninput={(event) => setDraftMapping(index, "note", event.currentTarget.value)}
                        />
                        <button class="icon danger" title="Remove row" onclick={() => removeDraftMapping(index)}>×</button>
                      </div>
                    {/each}
                  </div>
                </div>
                <button class="secondary" onclick={addDraftMapping} disabled={editBusy}>Add mapping</button>
                {#if editError}
                  <div class="banner error"><strong>Table problem</strong><span>{editError}</span></div>
                {/if}
                <div class="table-detail-actions">
                  <button class="primary" onclick={saveTableDraft} disabled={editBusy}>
                    {editBusy ? "Saving…" : "Save table"}
                  </button>
                  <button class="ghost" onclick={cancelTableEdit} disabled={editBusy}>Cancel</button>
                </div>
              </div>
            {:else if syncOpen}
              <div class="m3-sync">
                <div class="editor-head">
                  <h3>{syncTargetId ? "Rebuild from M3" : "Sync from M3"}</h3>
                  <span>CSYTAB · CRS175MI/LstGeneralCode</span>
                </div>
                <div class="editor-grid">
                  <label class="field">
                    <span>Code type (STCO)</span>
                    <input
                      list="stco-options"
                      value={syncCodeType}
                      placeholder="TEPY"
                      oninput={(event) => (syncCodeType = event.currentTarget.value.toUpperCase())}
                    />
                    <datalist id="stco-options">
                      {#each Object.entries(STCO_INFO) as [code, info]}
                        <option value={code}>{info.label} · {info.program}</option>
                      {/each}
                    </datalist>
                  </label>
                  <label class="field">
                    <span>Table name</span>
                    <input value={syncName} oninput={(event) => (syncName = event.currentTarget.value)} />
                  </label>
                  <div class="field">
                    <span>Target length</span>
                    <div class="readonly">{targetLengthForCodeType(syncCodeType.trim().toUpperCase()) ?? "—"}</div>
                  </div>
                </div>
                <p class="table-source">
                  {STCO_INFO[syncCodeType.trim().toUpperCase()]?.label ?? "Custom CSYTAB code type"}
                  {#if STCO_INFO[syncCodeType.trim().toUpperCase()]?.program}
                    · maintained in {STCO_INFO[syncCodeType.trim().toUpperCase()]?.program}
                  {/if}
                  {#if ["UNIT", "UNMS"].includes(syncCodeType.trim().toUpperCase())}
                    · use UNIT as the CSYTAB key (UNMS is the target field)
                  {/if}
                </p>
                <div class="table-detail-actions">
                  <button class="secondary" onclick={() => readM3Codes(false)} disabled={syncBusy}>
                    {syncBusy ? "Reading…" : "Read from M3"}
                  </button>
                  {#if syncPage}
                    <span class="sync-count">
                      {syncPage.values.length} values{syncPage.has_more ? " · first 500 shown" : ""}
                    </span>
                  {/if}
                </div>
                {#if syncError}
                  <div class="banner error"><strong>M3 sync problem</strong><span>{syncError}</span></div>
                {/if}
                {#if syncPage}
                  <div class="mapping-editor">
                    <div class="mapping-editor-head sync-row"><span>Key (STKY)</span><span>Name (TX40)</span></div>
                    <div class="mapping-editor-scroll">
                      {#each syncPage.values as value}
                        <div class="mapping-edit-row sync-row">
                          <code>{value.key}</code>
                          <span>{value.name || "—"}</span>
                        </div>
                      {/each}
                    </div>
                  </div>
                  <div class="table-detail-actions">
                    <button class="primary" onclick={saveM3Table} disabled={syncBusy || syncPage.values.length === 0}>
                      {syncBusy ? "Saving…" : syncTargetId ? "Rebuild table" : "Create project table"}
                    </button>
                    <button class="ghost" onclick={cancelM3Sync} disabled={syncBusy}>Cancel</button>
                  </div>
                {:else}
                  <button class="ghost" onclick={cancelM3Sync} disabled={syncBusy}>Cancel</button>
                {/if}
              </div>
            {:else}
              <div class="table-actions">
                <span>{tables.length} conversion tables</span>
                <button class="secondary" onclick={openM3Sync} disabled={busy}>Sync from M3</button>
                <button class="secondary" onclick={importTable} disabled={busy}>Import CSV</button>
              </div>
              <p class="table-scope-note">
                Shared tables are bundled with the app and read-only. Project tables are editable and live in this project.
              </p>
              <div class="table-list">
                {#each tables as table}
                  <button class="table-card" class:active={table.id === selectedTableId} onclick={() => selectTable(table)}>
                    <span class="table-copy">
                      <strong>{table.name}</strong>
                      <small>{tableScopeLabel(table)} · {table.mappings.length} values</small>
                    </span>
                    {#if table.target_length}<span class="length">max {table.target_length}</span>{/if}
                  </button>
                {/each}
              </div>
              {#if selectedTable}
                <div class="table-detail">
                  <h3>{selectedTable.name}</h3>
                  <p class="table-source">{selectedTable.source_label}</p>
                  {#if selectedTable.synced_at}
                    <p class="table-source">Last rebuilt {new Date(selectedTable.synced_at * 1000).toLocaleString()}</p>
                  {/if}
                  <p class="table-note">{selectedTable.note}</p>
                  {#if coverage && coverage.table_id === selectedTable.id}
                    <div class="coverage">
                      <div class="coverage-head"><strong>Source coverage · {coverage.column}</strong><span>{coverage.mapped_pct}%</span></div>
                      <div class="bar"><span style={`width:${coverage.mapped_pct}%`}></span></div>
                      <p>{coverage.mapped} mapped · {coverage.unmapped} unmapped</p>
                      {#if coverage.over_length_values.length > 0}
                        <p class="values blocking">Over length: {coverage.over_length_values.join(", ")}</p>
                      {/if}
                    </div>
                  {/if}
                  <div class="mapping-list">
                    {#each selectedTable.mappings as mapping}
                      <div class="mapping-row"><code>{mapping.from}</code><span>→</span><code>{mapping.to}</code></div>
                    {/each}
                  </div>
                  <div class="table-detail-actions">
                    {#if selectedStep && ["lookup", "map_codes"].includes(selectedStep.op)}
                      <button class="primary" onclick={() => useTable(selectedTable!)}>Use in selected step</button>
                    {/if}
                    {#if selectedTable.scope === "project"}
                      <button class="secondary" onclick={() => openM3Rebuild(selectedTable!)} disabled={busy}>Rebuild from M3</button>
                    {/if}
                    <button class="secondary" onclick={() => openTableEditor(selectedTable!)} disabled={busy}>
                      {selectedTable.scope === "project" ? "Edit table" : "Edit as project copy"}
                    </button>
                    {#if selectedTable.scope === "project"}
                      <button class="ghost danger" onclick={() => deleteTable(selectedTable!)} disabled={busy}>Remove table</button>
                    {/if}
                  </div>
                </div>
              {/if}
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
    z-index: 45;
    display: grid;
    place-items: center;
    padding: 12px;
  }
  .scrim {
    position: absolute;
    inset: 0;
    border: 0;
    background: rgba(15, 23, 42, 0.45);
    cursor: default;
  }
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(1220px, calc(100vw - 24px));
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
    padding: 15px 18px 12px;
    border-bottom: 1px solid #e2e8f0;
  }
  .head > div:first-child,
  .head-copy {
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
  .dirty {
    margin-left: 8px;
    padding: 2px 6px;
    border-radius: 999px;
    color: #92400e;
    background: #fef3c7;
    font-size: 12px;
    font-weight: 700;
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
  .ghost {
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
  .ghost {
    border: 1px solid transparent;
    color: #64748b;
    background: transparent;
  }
  .ghost:hover:not(:disabled) {
    color: #172033;
    background: #f1f5f9;
  }
  .danger {
    color: #b91c1c;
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
  .summary-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 18px;
    border-bottom: 1px solid #eef2f7;
    background: #fbfdff;
  }
  .summary-bar > div:not(.summary-note) {
    min-width: 58px;
    padding: 5px 8px;
    border: 1px solid #e2e8f0;
    border-radius: 7px;
    background: #fff;
  }
  .summary-bar strong,
  .summary-bar span {
    display: block;
  }
  .summary-bar strong {
    font-size: 13px;
  }
  .summary-bar span {
    color: #94a3b8;
    font-size: 12px;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .summary-bar > div.blocking {
    border-color: #fecaca;
    color: #b91c1c;
    background: #fef2f2;
  }
  .summary-note {
    margin-left: auto;
    color: #64748b;
    font-size: 12px;
  }
  .blocking-badge {
    margin-right: 6px;
    padding: 2px 5px;
    border-radius: 999px;
    color: #991b1b;
    background: #fee2e2;
    font-size: 12px;
    font-weight: 750;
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
  .body {
    display: grid;
    grid-template-columns: 25% 25% 50%;
    flex: 1;
    min-height: 0;
  }
  .inspector,
  .workspace,
  .right {
    min-width: 0;
    min-height: 0;
  }
  .pane-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 12px;
    padding: 10px 14px 8px;
  }
  .pane-head h3 {
    margin: 0;
    font-size: 12px;
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }
  .pane-head h3 span {
    margin-left: 6px;
    color: #94a3b8;
    font-weight: 600;
  }
  .add-step-form {
    padding: 0 0 12px;
    margin-bottom: 12px;
    border-bottom: 1px solid #e2e8f0;
  }
  .form-title {
    margin: 0 0 8px;
    color: #2563eb;
    font-size: 12px;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .add-step-form .field {
    margin-bottom: 8px;
  }
  .action-help {
    margin: 0 0 8px;
    color: #64748b;
    font-size: 12px;
    line-height: 1.35;
  }
  .add-button {
    width: 100%;
  }
  .edit-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 8px;
  }
  .edit-head strong {
    font-size: 13px;
  }
  .edit-head span {
    color: #64748b;
    font-size: 12px;
  }
  .workspace {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .pipeline {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  .pipeline-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 0 8px 8px;
  }
  .step-row {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-bottom: 3px;
    border: 1px solid #e2e8f0;
    border-radius: 7px;
    background: #fff;
  }
  .step-row.active {
    border-color: #93c5fd;
    box-shadow: 0 0 0 2px rgba(37, 99, 235, 0.08);
  }
  .step-row.disabled {
    opacity: 0.62;
  }
  .step-select {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    flex: 1;
    padding: 7px 6px;
    border: 0;
    color: #334155;
    background: transparent;
    text-align: left;
  }
  .step-index {
    color: #94a3b8;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 12px;
  }
  .step-copy {
    min-width: 0;
    flex: 1;
  }
  .step-copy strong,
  .step-copy small {
    display: block;
  }
  .step-copy strong {
    overflow: hidden;
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .step-copy small {
    margin-top: 1px;
    color: #94a3b8;
    font-size: 12px;
  }
  .step-counts {
    display: flex;
    gap: 3px;
    color: #047857;
    font-size: 12px;
  }
  .step-counts .warn-count {
    color: #b45309;
  }
  .step-controls {
    display: flex;
    gap: 1px;
    padding-right: 3px;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 18px;
    height: 20px;
    border: 0;
    border-radius: 4px;
    color: #94a3b8;
    background: transparent;
    font-size: 12px;
  }
  .icon:hover:not(:disabled) {
    color: #172033;
    background: #f1f5f9;
  }
  .icon.danger:hover {
    color: #b91c1c;
    background: #fef2f2;
  }
  .inspector {
    display: flex;
    flex-direction: column;
    border-right: 1px solid #e2e8f0;
    background: #fbfdff;
  }
  .inspector-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 10px 12px 14px;
  }
  .field {
    display: block;
    min-width: 0;
    margin-bottom: 7px;
  }
  .field > span {
    display: block;
    margin-bottom: 3px;
    color: #64748b;
    font-size: 12px;
    font-weight: 750;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .field input,
  .field select,
  .field textarea {
    box-sizing: border-box;
    width: 100%;
    min-width: 0;
    padding: 5px 7px;
    border: 1px solid #dce4ef;
    border-radius: 5px;
    color: #172033;
    background: #fff;
    font-size: 12px;
    font-family: inherit;
  }
  .field textarea {
    resize: vertical;
  }
  .field-pair {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
  .readonly {
    padding: 5px 7px;
    border: 1px solid #eef2f7;
    border-radius: 5px;
    color: #64748b;
    background: #f8fafc;
    font-size: 12px;
  }
  .checks {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-bottom: 7px;
  }
  .check {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: #475569;
    font-size: 12px;
  }
  .check input {
    width: auto;
  }
  .empty {
    padding: 26px 18px;
    border: 1px dashed #cbd5e1;
    border-radius: 8px;
    color: #64748b;
    background: #fbfdff;
    text-align: center;
  }
  .empty.compact {
    padding: 20px;
  }
  .empty strong {
    display: block;
    margin-bottom: 4px;
    color: #172033;
    font-size: 12px;
  }
  .empty p {
    margin: 0;
    font-size: 12px;
    line-height: 1.45;
  }
  .coverage {
    margin: 6px 0;
    padding: 7px 8px;
    border: 1px solid #dbeafe;
    border-radius: 6px;
    background: #f8fbff;
  }
  .coverage-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
  }
  .coverage-head span {
    color: #1d4ed8;
    font-weight: 750;
  }
  .coverage p {
    margin: 4px 0 0;
    color: #64748b;
    font-size: 12px;
    line-height: 1.4;
  }
  .coverage .values {
    color: #92400e;
  }
  .coverage .blocking {
    color: #b91c1c;
    font-weight: 650;
  }
  .bar {
    height: 4px;
    margin-top: 5px;
    overflow: hidden;
    border-radius: 999px;
    background: #dbeafe;
  }
  .bar span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: #2563eb;
  }
  .hint,
  .skipped-note {
    margin: 4px 0;
    color: #b45309;
    font-size: 12px;
  }
  .right {
    display: flex;
    flex-direction: column;
    border-left: 1px solid #e2e8f0;
  }
  .tabs {
    display: flex;
    gap: 1px;
    padding: 0 10px;
    border-bottom: 1px solid #e2e8f0;
  }
  .tabs button {
    padding: 8px 9px;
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
  .right-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 8px 10px 12px;
  }
  .stale-note {
    margin-bottom: 6px;
    padding: 4px 6px;
    border-radius: 4px;
    color: #92400e;
    background: #fffbeb;
    font-size: 12px;
  }
  .trace-controls,
  .table-actions,
  .pager {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    margin-bottom: 6px;
    color: #64748b;
    font-size: 12px;
  }
  .table-scope-note {
    margin: 0 0 6px;
    color: #94a3b8;
    font-size: 12px;
    line-height: 1.35;
  }
  .field-actions {
    display: flex;
    justify-content: flex-end;
    margin: -2px 0 6px;
  }
  .field-link {
    padding: 0;
    color: #1d4ed8;
    font-size: 12px;
  }
  .trace-controls select {
    min-width: 0;
    flex: 1;
    padding: 5px 6px;
    border: 1px solid #dce4ef;
    border-radius: 5px;
    font-size: 12px;
  }
  .trace-controls button,
  .table-actions button,
  .pager button {
    padding: 4px 7px;
    font-size: 12px;
  }
  .stage-strip {
    display: flex;
    gap: 4px;
    overflow-x: auto;
    padding-bottom: 5px;
  }
  .stage-strip span {
    flex: 0 0 auto;
    padding: 4px 6px;
    border: 1px solid #e2e8f0;
    border-radius: 5px;
    color: #475569;
    background: #f8fafc;
    font-size: 12px;
    white-space: nowrap;
  }
  .stage-strip span.final {
    border-color: #bbf7d0;
    color: #047857;
    background: #f0fdf4;
  }
  .stage-strip small {
    display: block;
    color: #94a3b8;
    font-size: 12px;
  }
  .table-wrap {
    overflow: auto;
    border: 1px solid #e2e8f0;
    border-radius: 6px;
    background: #fff;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 12px;
  }
  th {
    position: sticky;
    top: 0;
    z-index: 1;
    padding: 5px 6px;
    border-bottom: 1px solid #e2e8f0;
    color: #475569;
    background: #f8fafc;
    font-size: 12px;
    font-weight: 800;
    text-align: left;
    text-transform: uppercase;
    white-space: nowrap;
  }
  td {
    padding: 4px 6px;
    border-top: 1px solid #eef2f7;
    color: #334155;
    white-space: nowrap;
  }
  .preview-table td {
    white-space: pre;
  }
  th.src,
  td.src {
    color: #1d4ed8;
    background: #f8fbff;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-weight: 700;
  }
  .pager {
    justify-content: flex-end;
    margin-top: 6px;
    margin-bottom: 0;
  }
  .pager.top {
    justify-content: space-between;
  }
  .loading {
    padding: 20px;
    color: #64748b;
    font-size: 12px;
    text-align: center;
  }
  .table-list {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin-bottom: 8px;
  }
  .table-card {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    width: 100%;
    padding: 6px 7px;
    border: 1px solid #e2e8f0;
    border-radius: 5px;
    color: #334155;
    background: #fff;
    text-align: left;
  }
  .table-card.active {
    border-color: #93c5fd;
    background: #f8fbff;
  }
  .table-copy {
    min-width: 0;
  }
  .table-copy strong,
  .table-copy small {
    display: block;
  }
  .table-copy strong {
    font-size: 12px;
  }
  .table-copy small {
    color: #94a3b8;
    font-size: 12px;
  }
  .length {
    padding: 2px 4px;
    border-radius: 4px;
    color: #92400e;
    background: #fef3c7;
    font-size: 12px;
    white-space: nowrap;
  }
  .table-detail {
    padding-top: 4px;
    border-top: 1px solid #eef2f7;
  }
  .table-detail h3 {
    margin: 5px 0 2px;
    font-size: 12px;
  }
  .table-source,
  .table-note {
    margin: 0 0 5px;
    color: #94a3b8;
    font-size: 12px;
    line-height: 1.4;
  }
  .mapping-list {
    max-height: 150px;
    overflow: auto;
    border: 1px solid #eef2f7;
    border-radius: 5px;
  }
  .mapping-row {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 3px 6px;
    border-top: 1px solid #f1f5f9;
    color: #64748b;
    font-size: 12px;
  }
  .mapping-row:first-child {
    border-top: 0;
  }
  .mapping-row code {
    color: #334155;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
  }
  .table-detail-actions {
    display: flex;
    gap: 4px;
    margin-top: 6px;
  }
  .table-detail-actions button {
    padding: 5px 7px;
    font-size: 12px;
  }
  .table-editor {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .editor-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }
  .editor-head h3 {
    margin: 0;
    font-size: 14px;
  }
  .editor-head span {
    color: #94a3b8;
    font-size: 12px;
  }
  .editor-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }
  .table-editor .field {
    margin-bottom: 0;
  }
  .mapping-editor {
    border: 1px solid #eef2f7;
    border-radius: 6px;
    overflow: hidden;
  }
  .mapping-editor-head,
  .mapping-edit-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1fr) 28px;
    gap: 6px;
    align-items: center;
    padding: 4px 6px;
  }
  .mapping-editor-head {
    color: #64748b;
    background: #f8fafc;
    font-size: 12px;
    font-weight: 750;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .mapping-editor-scroll {
    max-height: 260px;
    overflow: auto;
  }
  .mapping-edit-row + .mapping-edit-row {
    border-top: 1px solid #f1f5f9;
  }
  .mapping-edit-row input {
    box-sizing: border-box;
    width: 100%;
    min-width: 0;
    padding: 4px 6px;
    border: 1px solid #dce4ef;
    border-radius: 5px;
    font-size: 12px;
  }
  .m3-sync {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .sync-count {
    color: #64748b;
    font-size: 12px;
  }
  .mapping-editor-head.sync-row,
  .mapping-edit-row.sync-row {
    grid-template-columns: minmax(0, 180px) minmax(0, 1fr);
  }
  .sync-row code {
    color: #172033;
    font-size: 12px;
  }
  @media (max-width: 1000px) {
    .summary-note {
      display: none;
    }
  }
</style>
