<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";

  import ApprovalPanel from "$lib/ApprovalPanel.svelte";
  import M3Records from "$lib/M3Records.svelte";
  import MappingPanel from "$lib/MappingPanel.svelte";
  import MigrationSet from "$lib/MigrationSet.svelte";
  import PlanPanel from "$lib/PlanPanel.svelte";
  import SettingsPanel from "$lib/SettingsPanel.svelte";
  import SourcePanel from "$lib/SourcePanel.svelte";
  import type {
    MigrationSetSnapshot,
    ProjectSnapshot,
    RecentProject,
    SourceLinkResult,
    SourceStatus,
    SourceStatusCheck,
    TargetContractView,
    TargetRun,
    TargetSummary,
  } from "$lib/workbench-types";

  type Surface = "project" | "reference" | "settings";
  type WorkspaceKind = "source" | "plan" | "mapping" | "approval";
  type ActiveWorkspace = { kind: WorkspaceKind; run: TargetRun };

  const ZOOM_KEY = "m3mw.uiZoom";

  const referenceCards = [
    {
      code: "MI",
      title: "MI contracts",
      body: "Program and transaction input fields, required flags, lengths, and descriptions.",
      slice: "Slice 6",
    },
    {
      code: "TBL",
      title: "M3 tables",
      body: "Advisory physical table and column context from MDP.",
      slice: "Slice 6",
    },
    {
      code: "CNV",
      title: "Conversion tables",
      body: "Shared reference values, project aliases, coverage, and confidence.",
      slice: "Slices 3 and 6",
    },
    {
      code: "REC",
      title: "M3 records",
      body: "Target-scoped Lst/Get lookup for existing or loaded records.",
      slice: "Slice 7",
    },
  ];

  let page = $state<Surface>("project");
  let project = $state<ProjectSnapshot | null>(null);
  let targets = $state<TargetSummary[]>([]);
  let recent = $state<RecentProject[]>([]);
  let projectName = $state("Nordic rollout");
  let selectedTarget = $state("");
  let busy = $state(false);
  let error = $state("");
  let notice = $state("");
  let tauri = $state(false);
  let selectedRunId = $state("");
  let selectedPlanRunId = $state("");
  let selectedMappingRunId = $state("");
  let selectedApprovalRunId = $state("");
  let uiZoom = $state("1.25");
  let referenceTab = $state<"contracts" | "records">("contracts");
  let referenceTargetId = $state("");
  let referenceField = $state("");
  let referenceView = $state<TargetContractView | null>(null);
  let referenceQuery = $state("");
  let referenceLoading = $state(false);
  let sourceStatuses = $state<Record<string, SourceStatus>>({});
  let migrationSet = $state<MigrationSetSnapshot | null>(null);
  let checkingSet = $state(false);

  let runs = $derived([...(project?.manifest.target_runs ?? [])].sort((a, b) => a.order - b.order));
  let availableTargets = $derived(
    targets.filter((target) => !runs.some((run) => run.target_id === target.id)),
  );
  let selectedRun = $derived(runs.find((run) => run.id === selectedRunId) ?? null);
  let selectedPlanRun = $derived(runs.find((run) => run.id === selectedPlanRunId) ?? null);
  let selectedMappingRun = $derived(runs.find((run) => run.id === selectedMappingRunId) ?? null);
  let selectedApprovalRun = $derived(runs.find((run) => run.id === selectedApprovalRunId) ?? null);
  let activePanel = $derived<ActiveWorkspace | null>(
    selectedRun
      ? { kind: "source", run: selectedRun }
      : selectedPlanRun
        ? { kind: "plan", run: selectedPlanRun }
        : selectedMappingRun
          ? { kind: "mapping", run: selectedMappingRun }
          : selectedApprovalRun
            ? { kind: "approval", run: selectedApprovalRun }
            : null,
  );
  let referenceFields = $derived(
    (referenceView?.contract.fields ?? []).filter((field) => {
      const needle = referenceQuery.trim().toLowerCase();
      if (!needle) return true;
      return `${field.name} ${field.desc}`.toLowerCase().includes(needle);
    }),
  );

  $effect(() => {
    if (page === "reference" && referenceTargetId) {
      void project?.manifest.updated_at;
      void loadReference(referenceTargetId);
    }
  });

  async function loadReference(targetId: string) {
    referenceLoading = true;
    try {
      const run = runs.find((entry) => entry.target_id === targetId);
      referenceView = await invoke<TargetContractView>("target_contract", {
        targetId,
        targetRunId: run?.id ?? null,
      });
    } catch (reason) {
      error = String(reason);
    } finally {
      referenceLoading = false;
    }
  }

  function referenceCodeValues(fieldName: string): string {
    return (
      referenceView?.contract.code_columns
        .find((column) => column.field === fieldName)
        ?.allowed.join(", ") ?? "—"
    );
  }

  function snapshotAge(view: TargetContractView | null): string {
    const seconds = view?.snapshot?.age_seconds;
    if (seconds === undefined || seconds === null) return "";
    if (seconds < 60) return "just now";
    if (seconds < 3600) return `${Math.floor(seconds / 60)}m ago`;
    if (seconds < 86400) return `${Math.floor(seconds / 3600)}h ago`;
    return `${Math.floor(seconds / 86400)}d ago`;
  }

  $effect(() => {
    if (!availableTargets.some((target) => target.id === selectedTarget)) {
      selectedTarget = availableTargets[0]?.id ?? "";
    }
  });

  onMount(() => {
    const saved = localStorage.getItem(ZOOM_KEY);
    if (saved && ["1", "1.15", "1.25", "1.5", "1.75"].includes(saved)) {
      uiZoom = saved;
    }
    tauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
    if (!tauri) {
      error = "This workbench shell runs inside Tauri. Start it with npm run tauri dev.";
      return;
    }
    void applyZoom();
    void load();
  });

  async function applyZoom() {
    try {
      await invoke("ui_set_zoom", { scale: Number(uiZoom) });
      localStorage.setItem(ZOOM_KEY, uiZoom);
    } catch (reason) {
      error = String(reason);
    }
  }

  async function load() {
    try {
      targets = await invoke<TargetSummary[]>("target_list");
    } catch (reason) {
      error = String(reason);
    }
    try {
      recent = await invoke<RecentProject[]>("recent_projects");
    } catch {
      // Recent projects are optional for the shell to open.
    }
    try {
      project = await invoke<ProjectSnapshot | null>("project_current");
    } catch {
      // No current project is a valid starting state.
    }
    if (!referenceTargetId) {
      referenceTargetId =
        project?.manifest.target_runs[0]?.target_id ?? targets[0]?.id ?? "";
    }
    if (project) {
      await checkSources();
      await loadMigrationSet();
    }
  }

  async function loadMigrationSet() {
    if (!project) {
      migrationSet = null;
      return;
    }
    try {
      migrationSet = await invoke<MigrationSetSnapshot>("migration_set_get");
    } catch (reason) {
      migrationSet = null;
      error = String(reason);
    }
  }

  async function chooseFolder(title: string): Promise<string | null> {
    const selected = await open({ directory: true, multiple: false, title });
    return typeof selected === "string" ? selected : null;
  }

  async function createProject() {
    if (!projectName.trim()) {
      error = "Enter a project name.";
      return;
    }
    const folder = await chooseFolder("Choose an empty project folder");
    if (!folder) return;
    await run(async () => {
      project = await invoke<ProjectSnapshot>("project_create", {
        folder,
        name: projectName.trim(),
      });
      page = "project";
      selectedRunId = "";
      selectedPlanRunId = "";
      selectedMappingRunId = "";
      selectedApprovalRunId = "";
      sourceStatuses = {};
      migrationSet = null;
      await refreshRecent();
      notice = "Project created.";
    });
  }

  async function openProject(folder?: string) {
    const selected = folder ?? (await chooseFolder("Choose a project folder"));
    if (!selected) return;
    await run(async () => {
      project = await invoke<ProjectSnapshot>("project_open", { folder: selected });
      page = "project";
      selectedRunId = "";
      selectedPlanRunId = "";
      selectedMappingRunId = "";
      selectedApprovalRunId = "";
      sourceStatuses = {};
      migrationSet = null;
      await refreshRecent();
      await checkSources();
      await loadMigrationSet();
      notice = "Project opened.";
    });
  }

  async function saveProject() {
    await run(async () => {
      project = await invoke<ProjectSnapshot>("project_save");
      await refreshRecent();
      notice = "Project saved.";
    });
  }

  async function closeProject() {
    await invoke("project_close");
    project = null;
    selectedRunId = "";
    selectedPlanRunId = "";
    selectedMappingRunId = "";
    selectedApprovalRunId = "";
    sourceStatuses = {};
    migrationSet = null;
    notice = "Project closed.";
  }

  async function addTarget() {
    if (!selectedTarget) return;
    await run(async () => {
      project = await invoke<ProjectSnapshot>("project_add_target", {
        targetId: selectedTarget,
      });
      await refreshRecent();
      await loadMigrationSet();
      notice = "Target added to the project.";
    });
  }

  async function refreshRecent() {
    try {
      recent = await invoke<RecentProject[]>("recent_projects");
    } catch {
      // Keep the current list if the recent-projects file cannot be read.
    }
  }

  async function checkSources() {
    if (!project) {
      sourceStatuses = {};
      return;
    }
    try {
      const result = await invoke<SourceStatusCheck>("project_source_check");
      project = result.project;
      sourceStatuses = Object.fromEntries(
        result.statuses.map((status) => [status.target_run_id, status]),
      );
    } catch {
      // Source status is advisory; opening or linking a source still reports its own error.
    }
  }

  async function chooseSourceFile(): Promise<string | null> {
    const selected = await open({
      multiple: false,
      title: "Choose a CSV or XLSX source",
      filters: [
        { name: "Source files", extensions: ["csv", "xlsx", "xlsm"] },
        { name: "CSV", extensions: ["csv"] },
        { name: "Excel", extensions: ["xlsx", "xlsm"] },
      ],
    });
    return typeof selected === "string" ? selected : null;
  }

  async function addSource(targetRun: TargetRun) {
    const selected = await chooseSourceFile();
    if (!selected) return;
    await run(async () => {
      const result = await invoke<SourceLinkResult>("source_link", {
        targetRunId: targetRun.id,
        path: selected,
      });
      project = result.project;
      selectedRunId = targetRun.id;
      await checkSources();
      await loadMigrationSet();
      notice = "Source linked and profiled.";
    });
  }

  function openSource(targetRun: TargetRun) {
    selectedPlanRunId = "";
    selectedMappingRunId = "";
    selectedApprovalRunId = "";
    selectedRunId = targetRun.id;
  }

  function openPlan(targetRun: TargetRun) {
    selectedRunId = "";
    selectedMappingRunId = "";
    selectedApprovalRunId = "";
    selectedPlanRunId = targetRun.id;
  }

  function openMapping(targetRun: TargetRun) {
    selectedRunId = "";
    selectedPlanRunId = "";
    selectedApprovalRunId = "";
    selectedMappingRunId = targetRun.id;
  }

  function openApproval(targetRun: TargetRun) {
    selectedRunId = "";
    selectedPlanRunId = "";
    selectedMappingRunId = "";
    selectedApprovalRunId = targetRun.id;
  }

  function openFromSet(targetRun: TargetRun) {
    if (targetRun.source) {
      openMapping(targetRun);
    } else {
      openSource(targetRun);
    }
  }

  function clearWorkspace() {
    selectedRunId = "";
    selectedPlanRunId = "";
    selectedMappingRunId = "";
    selectedApprovalRunId = "";
  }

  function showSurface(surface: Surface) {
    clearWorkspace();
    page = surface;
  }

  function closeWorkspace() {
    clearWorkspace();
    page = "project";
  }

  function workspaceLabel(panel: ActiveWorkspace): string {
    const labels: Record<WorkspaceKind, string> = {
      source: "Source",
      plan: "Plan",
      mapping: "Map & validate",
      approval: "Approve & upload",
    };
    return labels[panel.kind];
  }

  async function checkMigrationSet() {
    checkingSet = true;
    error = "";
    notice = "";
    try {
      const result = await invoke<MigrationSetSnapshot>("migration_set_check");
      migrationSet = result;
      const failed = result.reports.filter((report) => report.status === "failed").length;
      const warned = result.reports.filter(
        (report) => report.status === "warned" || report.status === "missing-parent",
      ).length;
      const pending = result.reports.filter((report) => report.status === "pending").length;
      notice = failed
        ? `Cross-checks finished: ${failed} failing dependency(ies). Fix the orphan rows before approval.`
        : `Cross-checks finished: ${result.reports.length - warned - pending} passed, ${warned} with warnings, ${pending} pending.`;
    } catch (reason) {
      error = String(reason);
    } finally {
      checkingSet = false;
    }
  }

  async function removeTargetRun(targetRun: TargetRun) {
    await run(async () => {
      project = await invoke<ProjectSnapshot>("project_remove_target", {
        targetRunId: targetRun.id,
      });
      if (selectedRunId === targetRun.id) selectedRunId = "";
      if (selectedPlanRunId === targetRun.id) selectedPlanRunId = "";
      if (selectedMappingRunId === targetRun.id) selectedMappingRunId = "";
      if (selectedApprovalRunId === targetRun.id) selectedApprovalRunId = "";
      await checkSources();
      await loadMigrationSet();
      notice = `${targetRun.label} removed from the project.`;
    });
  }

  function sourceState(targetRun: TargetRun): SourceStatus | null {
    return sourceStatuses[targetRun.id] ?? null;
  }

  function sourceLabel(targetRun: TargetRun): string {
    if (!targetRun.source) return "None";
    const state = sourceStatuses[targetRun.id]?.state;
    if (!state || state === "ok") return "Linked";
    if (state === "stale") return "Changed";
    if (state === "missing") return "Missing";
    return "Unreadable";
  }

  async function run(operation: () => Promise<void>) {
    busy = true;
    error = "";
    notice = "";
    try {
      await operation();
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = false;
    }
  }

  function formatTimestamp(seconds: number): string {
    if (!seconds) return "—";
    return new Date(seconds * 1000).toLocaleString(undefined, {
      year: "numeric",
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function statusLabel(status: string): string {
    const labels: Record<string, string> = {
      "not-started": "Not started",
      "in-progress": "In progress",
      validated: "Validated",
      approved: "Approved",
      uploaded: "Uploaded",
      blocked: "Blocked",
      stale: "Source changed",
    };
    return labels[status] ?? status;
  }

  function targetFor(run: TargetRun): TargetSummary | undefined {
    return targets.find((target) => target.id === run.target_id);
  }
</script>

<svelte:head>
  <title>M3 Migration Workbench</title>
</svelte:head>

<div class="shell">
  <header class="topbar">
    <div class="brand">
      <span class="mark">M3</span>
      <div>
        <strong>Migration Workbench</strong>
        <small>Release 1 · Windows</small>
      </div>
    </div>

    <nav class="nav" aria-label="Workbench sections">
      <button class:active={page === "project" && !activePanel} onclick={() => showSurface("project")}>Project</button>
      <button class:active={page === "reference" && !activePanel} onclick={() => showSurface("reference")}>Reference</button>
      <button class:active={page === "settings" && !activePanel} onclick={() => showSurface("settings")}>Settings</button>
      {#if activePanel}
        <span class="nav-workspace" title={`${workspaceLabel(activePanel)} · ${activePanel.run.label}`}>
          <span class="nav-workspace-label">{workspaceLabel(activePanel)}</span>
          <span class="nav-workspace-run">{activePanel.run.label}</span>
          <button class="nav-workspace-close" aria-label="Close workspace" onclick={closeWorkspace}>×</button>
        </span>
      {/if}
    </nav>

    <div class="context">
      <label class="zoom-control" title="Text size">
        <span>Text</span>
        <select bind:value={uiZoom} onchange={applyZoom} disabled={busy} aria-label="Text size">
          <option value="1">100%</option>
          <option value="1.15">115%</option>
          <option value="1.25">125%</option>
          <option value="1.5">150%</option>
          <option value="1.75">175%</option>
        </select>
      </label>
      {#if project}
        <span class="context-item"><small>Project</small><strong>{project.manifest.name}</strong></span>
        <span class="context-item"><small>Tenant</small><strong>{project.manifest.tenant ? project.manifest.tenant.tenant : "Not connected"}</strong></span>
        <button class="secondary" onclick={saveProject} disabled={busy}>Save</button>
        <button class="ghost" onclick={closeProject} disabled={busy}>Close</button>
      {:else}
        <span class="status-pill">No project open</span>
      {/if}
    </div>
  </header>

  {#if error}
    <div class="banner error"><strong>Something went wrong</strong><span>{error}</span></div>
  {/if}
  {#if notice}
    <div class="banner notice">{notice}</div>
  {/if}

  <main class="body" class:workspace={activePanel !== null}>
    {#if activePanel}
      {#if activePanel.kind === "source"}
        <SourcePanel
          run={activePanel.run}
          target={targetFor(activePanel.run)}
          status={sourceState(activePanel.run)}
          mode="page"
          onclose={closeWorkspace}
          onproject={(snapshot) => {
            project = snapshot;
            void checkSources();
            void loadMigrationSet();
          }}
          onnotice={(message) => (notice = message)}
        />
      {:else if activePanel.kind === "plan"}
        <PlanPanel
          run={activePanel.run}
          target={targetFor(activePanel.run)}
          sourceStatus={sourceState(activePanel.run)}
          mode="page"
          onclose={closeWorkspace}
          onproject={(snapshot) => {
            project = snapshot;
            void loadMigrationSet();
          }}
          onnotice={(message) => (notice = message)}
        />
      {:else if activePanel.kind === "mapping"}
        <MappingPanel
          run={activePanel.run}
          target={targetFor(activePanel.run)}
          company={project?.manifest.company ?? ""}
          boundCompany={project?.manifest.tenant?.company ?? null}
          sourceStatus={sourceState(activePanel.run)}
          mode="page"
          onclose={closeWorkspace}
          onproject={(snapshot) => {
            project = snapshot;
            void loadMigrationSet();
          }}
          onnotice={(message) => (notice = message)}
          onreference={(targetId, field) => {
            clearWorkspace();
            referenceTargetId = targetId;
            referenceField = field;
            referenceTab = "contracts";
            page = "reference";
          }}
        />
      {:else if activePanel.kind === "approval"}
        <ApprovalPanel
          run={activePanel.run}
          mode="page"
          onclose={closeWorkspace}
          onproject={(snapshot) => {
            project = snapshot;
            void loadMigrationSet();
          }}
          onnotice={(message) => (notice = message)}
        />
      {/if}
    {:else if page === "project"}
      {#if project}
        <section class="project-head">
          <div class="project-title">
            <p class="eyebrow">PROJECT</p>
            <h1>{project.manifest.name}</h1>
            <p class="path" title={project.folder}>{project.folder}</p>
          </div>
          <div class="project-stats">
            <div><strong>{runs.length}</strong><span>targets</span></div>
            <div><strong>{migrationSet?.ready_targets ?? 0}</strong><span>validated</span></div>
            <div><strong>{project.manifest.company ?? "Unset"}</strong><span>company</span></div>
            <div><strong>{project.manifest.tenant ? "Bound" : "Unbound"}</strong><span>tenant</span></div>
          </div>
        </section>

        <div class="meta-grid">
          <div><span>Manifest</span><code>{project.manifest_path}</code></div>
          <div><span>Evidence folder</span><code>{project.evidence_dir}</code></div>
          <div><span>Created</span><strong>{formatTimestamp(project.manifest.created_at)}</strong></div>
          <div><span>Updated</span><strong>{formatTimestamp(project.manifest.updated_at)}</strong></div>
        </div>

        <section class="section">
          <div class="section-head">
            <div>
              <h2>Target runs</h2>
              <p>One source per target. Add a CSV or XLSX, review the raw profile, and page the values before cleansing.</p>
            </div>
            <div class="add-target">
              <select bind:value={selectedTarget} disabled={availableTargets.length === 0 || busy}>
                {#if availableTargets.length === 0}
                  <option value="">All six targets added</option>
                {/if}
                {#each availableTargets as target}
                  <option value={target.id}>{target.label}</option>
                {/each}
              </select>
              <button class="primary" onclick={addTarget} disabled={!selectedTarget || busy}>
                Add target
              </button>
            </div>
          </div>

          {#if runs.length === 0}
            <div class="empty">
              <strong>No targets yet.</strong>
              <p>Add the first curated target above. The project manifest and evidence folder are already created.</p>
            </div>
          {:else}
            <div class="target-grid">
              {#each runs as run, index}
                {@const summary = targetFor(run)}
                <article class="target-card">
                  <header>
                    <span class="order">{String(index + 1).padStart(2, "0")}</span>
                    <span class="status {run.status}">{statusLabel(run.status)}</span>
                  </header>
                  <h3>{run.label}</h3>
                  <p>{summary?.entity ?? run.target_id}</p>
                  <div class="target-meta">
                    <span>{summary?.mi_program ?? "—"}</span>
                    <span>{summary?.transaction ?? "—"}</span>
                  </div>
                  <div class="target-facts">
                    <span>{summary?.field_count ?? 0} fields</span>
                    <span>{summary?.required_count ?? 0} required</span>
                  </div>
                  <div class="target-foot">
                    <span>Division: {run.division ?? "Unassigned"}</span>
                    <span class:source-warn={sourceState(run) && sourceState(run)?.state !== "ok"}>
                      Source: {sourceLabel(run)}
                    </span>
                  </div>
                  {#if run.source}
                    <div class="target-actions">
                      <button class="target-open action" title="Open the raw source" onclick={() => openSource(run)} disabled={busy}>
                        {sourceState(run)?.state === "ok" || !sourceState(run) ? "Source" : "Review"}
                      </button>
                      <button class="target-open plan" title="Open the cleansing plan" onclick={() => openPlan(run)} disabled={busy}>
                        Plan
                      </button>
                      <button class="target-open map" title="Map fields and validate" onclick={() => openMapping(run)} disabled={busy}>
                        Map &amp; validate
                      </button>
                      <button class="target-open approve" title="Generate, approve, upload, and hand off this run" onclick={() => openApproval(run)} disabled={busy}>
                        Approve &amp; upload
                      </button>
                    </div>
                  {:else}
                    <button class="target-open action" onclick={() => addSource(run)} disabled={busy}>Add source</button>
                  {/if}
                </article>
              {/each}
            </div>
          {/if}
        </section>

        <MigrationSet
          snapshot={migrationSet}
          {runs}
          busy={busy}
          checking={checkingSet}
          oncheck={checkMigrationSet}
          onopen={openFromSet}
          onremove={removeTargetRun}
        />
      {:else}
        <section class="welcome">
          <div class="welcome-copy">
            <p class="eyebrow">MIGRATION PROJECT</p>
            <h1>Build a governed M3 migration package.</h1>
            <p>Create a project, add the curated targets, and keep the source, mapping, validation, approval, and upload evidence together.</p>
            <div class="welcome-points">
              <span>Project manifest</span>
              <span>Target runs</span>
              <span>Evidence folder</span>
            </div>
          </div>
          <div class="create-card">
            <label for="project-name">Project name</label>
            <input id="project-name" bind:value={projectName} placeholder="Nordic rollout" />
            <div class="create-actions">
              <button class="primary" onclick={createProject} disabled={busy || !tauri}>Create project</button>
              <button class="secondary" onclick={() => openProject()} disabled={busy || !tauri}>Open existing</button>
            </div>
            <p>Source files stay where they are. The project stores references, hashes, plans, and evidence.</p>
          </div>
        </section>

        {#if recent.length > 0}
          <section class="section">
            <div class="section-head">
              <div><h2>Recent projects</h2></div>
              <span class="count">{recent.length}</span>
            </div>
            <div class="recent-list">
              {#each recent as entry}
                <button class="recent-row" onclick={() => openProject(entry.folder)} disabled={busy}>
                  <span class="recent-icon">M3</span>
                  <span class="recent-copy">
                    <strong>{entry.name}</strong>
                    <small>{entry.folder}</small>
                  </span>
                  <span class="recent-time">{formatTimestamp(entry.opened_at)}</span>
                  <span class="chevron">→</span>
                </button>
              {/each}
            </div>
          </section>
        {/if}
      {/if}
    {:else if page === "reference"}
      <section class="surface-head">
        <p class="eyebrow">REFERENCE</p>
        {#if referenceTab === "contracts"}
          <h1>MI target contracts</h1>
          <p>Read-only MI input metadata. A bound project uses its cached live snapshot; otherwise the curated offline template is shown. Neither approves or uploads.</p>
        {:else}
          <h1>M3 records</h1>
          <p>Read-only, target-scoped record lookup. Only the declared <code>Get</code> and <code>Lst</code> transactions can run; results stay in this session and nothing is written to M3.</p>
        {/if}
      </section>

      <div class="reference-tabs" role="tablist" aria-label="Reference view">
        <button
          role="tab"
          aria-selected={referenceTab === "contracts"}
          class:active={referenceTab === "contracts"}
          onclick={() => (referenceTab = "contracts")}
        >
          MI contracts
        </button>
        <button
          role="tab"
          aria-selected={referenceTab === "records"}
          class:active={referenceTab === "records"}
          onclick={() => (referenceTab = "records")}
        >
          M3 records
        </button>
      </div>

      {#if referenceTab === "contracts"}
      <div class="reference-toolbar">
        <select bind:value={referenceTargetId} aria-label="Reference target">
          {#each targets as target}
            <option value={target.id}>{target.label}</option>
          {/each}
        </select>
        <input bind:value={referenceQuery} placeholder="Filter fields…" aria-label="Filter reference fields" />
        {#if referenceView}
          <span class="reference-meta">
            {referenceView.contract.mi_program} / {referenceView.contract.transaction}
            <span class="dot">·</span>{referenceView.contract.entity}
            <span class="dot">·</span>{referenceView.contract.fields.length} fields
          </span>
          <span class="source-chip" class:live={referenceView.contract.metadata_source === "mi"}>
            {referenceView.contract.metadata_source === "mi" ? "Live MI input" : "Curated template"}
          </span>
          {#if referenceView.snapshot}
            <span class="snapshot-meta">
              Snapshot {referenceView.snapshot.id.slice(0, 10)}… · {snapshotAge(referenceView)} · {referenceView.snapshot.quality}
            </span>
          {/if}
        {/if}
      </div>

      {#if referenceView?.metadata_error}
        <div class="banner warn">
          <strong>Metadata snapshot unavailable</strong>
          <span>{referenceView.metadata_error} Refresh or clear the cache in Settings.</span>
        </div>
      {/if}

      {#if referenceLoading}
        <div class="empty"><strong>Loading contract…</strong></div>
      {:else if referenceView}
        {#if referenceView.drift.length > 0}
          <details class="drift">
            <summary>{referenceView.drift.length} advisory template difference(s)</summary>
            <ul>
              {#each referenceView.drift as drift}
                <li>
                  <strong>{drift.field}</strong>
                  <span>{drift.kind.replaceAll("_", " ")}</span>
                  {#if drift.template_value !== null}<code>template {drift.template_value}</code>{/if}
                  {#if drift.live_value !== null}<code>live {drift.live_value}</code>{/if}
                </li>
              {/each}
            </ul>
          </details>
        {/if}
        <div class="reference-table-wrap">
          <table class="reference-table">
            <thead>
              <tr>
                <th>Field</th>
                <th>Description</th>
                <th>Type</th>
                <th class="num">Len</th>
                <th class="num">Dec</th>
                <th>Table</th>
                <th>Req</th>
                <th>Key</th>
                <th>Default</th>
                <th>Code table</th>
              </tr>
            </thead>
            <tbody>
              {#each referenceFields as field}
                <tr
                  class:highlight={referenceField === field.name}
                  onclick={() => (referenceField = field.name)}
                >
                  <td><strong>{field.name}</strong></td>
                  <td>{field.desc || "—"}</td>
                  <td>{field.type}</td>
                  <td class="num">{field.len ?? "—"}</td>
                  <td class="num">{field.decimals ?? "—"}</td>
                  <td>{field.table ?? "—"}{field.length_in_table !== null ? ` · ${field.length_in_table}` : ""}</td>
                  <td>{field.required ? "Yes" : "No"}</td>
                  <td>{referenceView.contract.keys.includes(field.name) ? "Yes" : "No"}</td>
                  <td>{referenceView.contract.defaults[field.name] ?? "—"}</td>
                  <td class="codes">{referenceCodeValues(field.name)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {:else}
        <div class="empty"><strong>Select a target.</strong></div>
      {/if}

      <div class="surface-grid reference-surfaces">
        {#each referenceCards as card}
          <article class="surface-card">
            <div class="surface-card-head">
              <span class="surface-icon">{card.code}</span>
              <span class="planned">{card.slice}</span>
            </div>
            <h2>{card.title}</h2>
            <p>{card.body}</p>
            {#if card.code === "REC"}
              <button class="card-link" onclick={() => (referenceTab = "records")}>
                Open M3 records →
              </button>
            {/if}
          </article>
        {/each}
      </div>
      {:else}
        <M3Records {targets} {project} onsettings={() => (page = "settings")} />
      {/if}
    {:else}
      <section class="surface-head">
        <p class="eyebrow">SETTINGS</p>
        <h1>Workbench settings</h1>
        <p>The tenant connection is app-level configuration, not a migration step. A project binds to one ION host, tenant, and company; divisions stay per target run.</p>
      </section>
      <SettingsPanel
        {project}
        onproject={(snapshot) => {
          project = snapshot;
          void checkSources();
          void loadMigrationSet();
        }}
        onnotice={(message) => (notice = message)}
        onerror={(message) => (error = message)}
      />
      {#if import.meta.env.DEV}
        <p class="dev-link"><a class="text-link" href="/prototype/connection">Open the development-only SSO prototype →</a></p>
      {/if}
    {/if}
  </main>
</div>

<style>
  :global(body) {
    margin: 0;
    background: #f3f6fb;
    color: #172033;
    font-family: Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    font-synthesis: none;
    text-rendering: optimizeLegibility;
  }
  * {
    box-sizing: border-box;
  }
  button,
  input,
  select {
    font: inherit;
  }
  button {
    cursor: pointer;
  }
  button:disabled {
    cursor: default;
    opacity: 0.55;
  }
  .shell {
    display: flex;
    flex-direction: column;
    min-height: 100vh;
    overflow-x: hidden;
    background: #f3f6fb;
  }
  .topbar {
    display: flex;
    flex-wrap: wrap;
    align-content: center;
    align-items: center;
    gap: 6px 26px;
    min-height: 64px;
    padding: 6px 26px;
    border-bottom: 1px solid #dce4ef;
    background: #fff;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 210px;
  }
  .mark {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 9px;
    color: #fff;
    background: linear-gradient(135deg, #2563eb, #1e40af);
    box-shadow: 0 4px 10px rgba(37, 99, 235, 0.24);
    font-size: 11px;
    font-weight: 850;
  }
  .brand strong,
  .brand small {
    display: block;
  }
  .brand strong {
    font-size: 13px;
    letter-spacing: -0.01em;
  }
  .brand small {
    margin-top: 2px;
    color: #64748b;
    font-size: 9px;
  }
  .nav {
    display: flex;
    flex-wrap: wrap;
    align-self: stretch;
    gap: 2px;
  }
  .nav button {
    padding: 0 13px;
    border: 0;
    border-bottom: 2px solid transparent;
    color: #64748b;
    background: transparent;
    font-size: 11px;
    font-weight: 650;
  }
  .nav button:hover {
    color: #172033;
    background: #f8fafc;
  }
  .nav button.active {
    border-bottom-color: #2563eb;
    color: #1d4ed8;
  }
  .nav-workspace {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    overflow: hidden;
    max-width: min(360px, 42vw);
    padding: 0 10px;
    border-bottom: 2px solid #2563eb;
    color: #1d4ed8;
    background: #eff6ff;
    font-size: 11px;
    font-weight: 700;
  }
  .nav-workspace-label {
    flex: 0 0 auto;
    white-space: nowrap;
  }
  .nav-workspace-run {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    max-width: 190px;
    color: #64748b;
    font-size: 9px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .nav-workspace-close {
    flex: 0 0 auto;
    padding: 0 2px !important;
    border: 0;
    color: #1d4ed8;
    background: transparent;
    font-size: 15px;
    line-height: 1;
  }
  .context {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-left: auto;
  }
  .context-item small,
  .context-item strong {
    display: block;
  }
  .context-item small {
    color: #94a3b8;
    font-size: 8px;
    font-weight: 750;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .context-item strong {
    max-width: 180px;
    overflow: hidden;
    margin-top: 1px;
    font-size: 10px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .zoom-control {
    display: flex;
    align-items: center;
    gap: 5px;
    color: #64748b;
    font-size: 9px;
    font-weight: 700;
    text-transform: uppercase;
  }
  .zoom-control select {
    padding: 4px 6px;
    border: 1px solid #cbd5e1;
    border-radius: 6px;
    color: #0f172a;
    background: #fff;
    font-size: 10px;
    font-weight: 600;
  }
  .status-pill,
  .planned {
    display: inline-flex;
    align-items: center;
    padding: 4px 7px;
    border-radius: 999px;
    color: #64748b;
    background: #f1f5f9;
    font-size: 8.5px;
    font-weight: 650;
    white-space: nowrap;
  }
  .secondary,
  .ghost,
  .primary {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 8px;
    padding: 8px 12px;
    font-size: 11px;
    font-weight: 650;
    line-height: 1;
    white-space: nowrap;
  }
  .primary {
    border: 1px solid #2563eb;
    color: #fff;
    background: #2563eb;
    box-shadow: 0 5px 14px rgba(37, 99, 235, 0.18);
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
  .banner {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    max-width: 1268px;
    margin: 16px auto 0;
    padding: 10px 13px;
    border-radius: 9px;
    font-size: 11px;
    line-height: 1.45;
  }
  .banner.error {
    border: 1px solid #fecaca;
    color: #991b1b;
    background: #fef2f2;
  }
  .banner.error span {
    white-space: pre-wrap;
  }
  .banner.notice {
    border: 1px solid #a7f3d0;
    color: #065f46;
    background: #ecfdf5;
  }
  .banner.warn {
    border: 1px solid #fde68a;
    color: #92400e;
    background: #fffbeb;
  }
  .body {
    width: 100%;
    max-width: 1240px;
    margin: 0 auto;
    padding: 28px 32px 60px;
  }
  .body.workspace {
    flex: 1;
    min-height: 0;
    max-width: none;
    padding: 0;
  }
  .eyebrow {
    margin: 0 0 6px;
    color: #2563eb;
    font-size: 9px;
    font-weight: 850;
    letter-spacing: 0.13em;
    text-transform: uppercase;
  }
  h1,
  h2,
  h3,
  p {
    margin-top: 0;
  }
  h1 {
    margin-bottom: 6px;
    font-size: 28px;
    letter-spacing: -0.035em;
  }
  h2 {
    margin-bottom: 4px;
    font-size: 17px;
    letter-spacing: -0.02em;
  }
  h3 {
    margin-bottom: 5px;
    font-size: 14px;
    letter-spacing: -0.015em;
  }
  .welcome {
    display: grid;
    grid-template-columns: minmax(0, 1.1fr) minmax(320px, 0.9fr);
    gap: 28px;
    align-items: center;
    padding: 36px;
    border: 1px solid #dce4ef;
    border-radius: 16px;
    background: #fff;
    box-shadow: 0 10px 30px rgba(15, 23, 42, 0.04);
  }
  .welcome-copy > p:last-of-type {
    max-width: 610px;
    margin-bottom: 18px;
    color: #64748b;
    font-size: 13px;
    line-height: 1.65;
  }
  .welcome-points {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .welcome-points span {
    padding: 4px 7px;
    border-radius: 999px;
    color: #475569;
    background: #f1f5f9;
    font-size: 9px;
    font-weight: 650;
  }
  .create-card {
    padding: 20px;
    border: 1px solid #dbeafe;
    border-radius: 12px;
    background: linear-gradient(135deg, #f8fbff, #fff 70%);
  }
  .create-card label {
    display: block;
    margin-bottom: 5px;
    color: #64748b;
    font-size: 8.5px;
    font-weight: 800;
    letter-spacing: 0.09em;
    text-transform: uppercase;
  }
  .create-card input,
  .add-target select {
    width: 100%;
    padding: 9px 10px;
    border: 1px solid #cbd5e1;
    border-radius: 8px;
    color: #172033;
    background: #fff;
    font-size: 12px;
  }
  .create-card input:focus,
  .add-target select:focus {
    outline: 3px solid rgba(37, 99, 235, 0.12);
    border-color: #93c5fd;
  }
  .create-actions {
    display: flex;
    gap: 7px;
    margin-top: 10px;
  }
  .create-card > p:last-child {
    margin: 12px 0 0;
    color: #94a3b8;
    font-size: 9px;
    line-height: 1.5;
  }
  .section {
    margin-top: 24px;
  }
  .section-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 18px;
    margin-bottom: 12px;
  }
  .section-head p {
    margin: 0;
    color: #64748b;
    font-size: 10px;
  }
  .count {
    color: #94a3b8;
    font-size: 10px;
  }
  .recent-list {
    overflow: hidden;
    border: 1px solid #dce4ef;
    border-radius: 11px;
    background: #fff;
  }
  .recent-row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 11px 13px;
    border: 0;
    border-top: 1px solid #eaf0f7;
    color: #172033;
    background: #fff;
    text-align: left;
  }
  .recent-row:first-child {
    border-top: 0;
  }
  .recent-row:hover:not(:disabled) {
    background: #f8fbff;
  }
  .recent-icon {
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    width: 28px;
    height: 28px;
    border-radius: 7px;
    color: #1d4ed8;
    background: #e8f0ff;
    font-size: 8px;
    font-weight: 850;
  }
  .recent-copy {
    min-width: 0;
    flex: 1;
  }
  .recent-copy strong,
  .recent-copy small {
    display: block;
  }
  .recent-copy strong {
    font-size: 10.5px;
    font-weight: 700;
  }
  .recent-copy small {
    overflow: hidden;
    margin-top: 2px;
    color: #94a3b8;
    font-size: 8.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .recent-time {
    color: #94a3b8;
    font-size: 8.5px;
    white-space: nowrap;
  }
  .chevron {
    color: #cbd5e1;
    font-size: 12px;
  }
  .project-head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 18px 24px;
    padding-bottom: 18px;
    border-bottom: 1px solid #dce4ef;
  }
  .path {
    max-width: 660px;
    overflow: hidden;
    margin: 0;
    color: #94a3b8;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 9.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .project-stats {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .project-stats div {
    min-width: 72px;
    padding: 8px 10px;
    border: 1px solid #dce4ef;
    border-radius: 9px;
    background: #fff;
  }
  .project-stats strong,
  .project-stats span {
    display: block;
  }
  .project-stats strong {
    font-size: 16px;
    letter-spacing: -0.02em;
  }
  .project-stats span {
    margin-top: 2px;
    color: #94a3b8;
    font-size: 8px;
    letter-spacing: 0.05em;
    text-transform: uppercase;
  }
  .meta-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
    margin-top: 12px;
  }
  .meta-grid > div {
    min-width: 0;
    padding: 9px 11px;
    border: 1px solid #e2e8f0;
    border-radius: 8px;
    background: #fff;
  }
  .meta-grid span,
  .meta-grid strong,
  .meta-grid code {
    display: block;
  }
  .meta-grid span {
    margin-bottom: 3px;
    color: #94a3b8;
    font-size: 8px;
    font-weight: 800;
    letter-spacing: 0.07em;
    text-transform: uppercase;
  }
  .meta-grid strong {
    font-size: 10px;
  }
  .meta-grid code {
    overflow: hidden;
    color: #475569;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 9px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .add-target {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .add-target select {
    min-width: 190px;
    padding: 7px 9px;
    font-size: 10px;
  }
  .target-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }
  .target-card {
    display: flex;
    flex-direction: column;
    min-height: 190px;
    padding: 13px;
    border: 1px solid #dce4ef;
    border-radius: 11px;
    background: #fff;
    box-shadow: 0 3px 10px rgba(15, 23, 42, 0.03);
  }
  .target-card header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .order {
    color: #94a3b8;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 8px;
  }
  .status {
    padding: 3px 6px;
    border-radius: 999px;
    color: #64748b;
    background: #f1f5f9;
    font-size: 7.5px;
    font-weight: 700;
    white-space: nowrap;
  }
  .status.approved {
    color: #047857;
    background: #d1fae5;
  }
  .status.uploaded {
    color: #0f766e;
    background: #ccfbf1;
  }
  .status.validated {
    color: #1d4ed8;
    background: #dbeafe;
  }
  .status.in-progress {
    color: #92400e;
    background: #fef3c7;
  }
  .status.blocked,
  .status.stale {
    color: #991b1b;
    background: #fee2e2;
  }
  .target-card h3 {
    margin-top: 11px;
  }
  .target-card > p {
    margin: 0;
    color: #64748b;
    font-size: 9px;
  }
  .target-meta {
    display: flex;
    gap: 5px;
    margin-top: 9px;
  }
  .target-meta span {
    padding: 3px 5px;
    border-radius: 4px;
    color: #475569;
    background: #f8fafc;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 8px;
  }
  .target-facts {
    display: flex;
    gap: 9px;
    margin-top: 8px;
    color: #94a3b8;
    font-size: 8px;
  }
  .target-foot {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: auto;
    padding-top: 10px;
    color: #94a3b8;
    font-size: 8px;
  }
  .target-open {
    width: 100%;
    margin-top: 9px;
    padding: 6px;
    border: 1px dashed #cbd5e1;
    border-radius: 6px;
    color: #94a3b8;
    background: #fbfdff;
    font-size: 8.5px;
    font-weight: 650;
  }
  .target-open.action {
    border-style: solid;
    border-color: #bfdbfe;
    color: #1d4ed8;
    background: #f8fbff;
  }
  .target-open.action:hover:not(:disabled) {
    border-color: #60a5fa;
    background: #eff6ff;
  }
  .target-actions {
    display: grid;
    grid-template-columns: 0.8fr 0.8fr 1.2fr 0.9fr;
    gap: 4px;
    margin-top: 9px;
  }
  .target-actions .target-open {
    margin-top: 0;
  }
  .target-open.plan {
    border-style: solid;
    border-color: #2563eb;
    color: #fff;
    background: #2563eb;
  }
  .target-open.plan:hover:not(:disabled) {
    background: #1d4ed8;
  }
  .target-open.map {
    border-style: solid;
    border-color: #bfdbfe;
    color: #1d4ed8;
    background: #eff6ff;
  }
  .target-open.map:hover:not(:disabled) {
    border-color: #60a5fa;
    background: #dbeafe;
  }
  .target-open.approve {
    border-style: solid;
    border-color: #a7f3d0;
    color: #047857;
    background: #ecfdf5;
  }
  .target-open.approve:hover:not(:disabled) {
    border-color: #34d399;
    background: #d1fae5;
  }
  .source-warn {
    color: #b45309;
    font-weight: 700;
  }
  .empty {
    padding: 30px;
    border: 1px dashed #cbd5e1;
    border-radius: 11px;
    color: #64748b;
    background: #fbfdff;
    text-align: center;
  }
  .empty strong {
    display: block;
    margin-bottom: 4px;
    color: #172033;
    font-size: 12px;
  }
  .empty p {
    margin: 0;
    font-size: 10px;
  }
  .surface-head {
    padding-bottom: 18px;
    border-bottom: 1px solid #dce4ef;
  }
  .surface-head > p:last-child {
    max-width: 720px;
    margin: 0;
    color: #64748b;
    font-size: 12px;
    line-height: 1.6;
  }
  .reference-tabs {
    display: flex;
    gap: 4px;
    margin-top: 14px;
    padding-bottom: 1px;
    border-bottom: 1px solid #dce4ef;
  }
  .reference-tabs button {
    padding: 8px 14px;
    border: 0;
    border-bottom: 2px solid transparent;
    color: #64748b;
    background: transparent;
    font-size: 10px;
    font-weight: 700;
  }
  .reference-tabs button:hover {
    color: #172033;
    background: #f8fafc;
  }
  .reference-tabs button.active {
    border-bottom-color: #2563eb;
    color: #1d4ed8;
  }
  .reference-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: 14px;
  }
  .reference-toolbar select,
  .reference-toolbar input {
    padding: 7px 9px;
    border: 1px solid #dce4ef;
    border-radius: 7px;
    font-size: 10px;
  }
  .reference-toolbar select {
    min-width: 190px;
  }
  .reference-toolbar input {
    min-width: 180px;
  }
  .reference-meta {
    color: #64748b;
    font-size: 9px;
  }
  .source-chip {
    padding: 3px 7px;
    border: 1px solid #fde68a;
    border-radius: 999px;
    color: #92400e;
    background: #fffbeb;
    font-size: 8px;
    font-weight: 800;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .source-chip.live {
    border-color: #a7f3d0;
    color: #065f46;
    background: #ecfdf5;
  }
  .snapshot-meta {
    color: #64748b;
    font-size: 8px;
  }
  .drift {
    margin-top: 10px;
    padding: 8px 10px;
    border: 1px solid #fde68a;
    border-radius: 8px;
    color: #92400e;
    background: #fffbeb;
    font-size: 9px;
  }
  .drift summary {
    cursor: pointer;
    font-weight: 800;
  }
  .drift ul {
    display: grid;
    gap: 3px;
    margin: 7px 0 0;
    padding: 0;
    list-style: none;
  }
  .drift li {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .drift code {
    color: #78350f;
    font-size: 8px;
  }
  .reference-table-wrap {
    max-height: 390px;
    margin-top: 10px;
    overflow: auto;
    border: 1px solid #dce4ef;
    border-radius: 9px;
    background: #fff;
  }
  .reference-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 9px;
  }
  .reference-table th {
    position: sticky;
    top: 0;
    z-index: 1;
    padding: 6px 8px;
    border-bottom: 1px solid #e2e8f0;
    color: #64748b;
    background: #f8fafc;
    font-size: 7px;
    font-weight: 800;
    letter-spacing: 0.05em;
    text-align: left;
    text-transform: uppercase;
    white-space: nowrap;
  }
  .reference-table td {
    padding: 5px 8px;
    border-top: 1px solid #eef2f7;
    color: #475569;
    vertical-align: top;
  }
  .reference-table tr {
    cursor: pointer;
  }
  .reference-table tr:hover td {
    background: #fbfdff;
  }
  .reference-table tr.highlight td {
    background: #f0f7ff;
  }
  .reference-table strong {
    color: #172033;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 9px;
  }
  .reference-table td.codes {
    max-width: 220px;
    overflow: hidden;
    color: #3730a3;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 8px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .reference-surfaces {
    margin-top: 16px;
  }
  .surface-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
    margin-top: 18px;
  }
  .surface-card {
    padding: 18px;
    border: 1px solid #dce4ef;
    border-radius: 12px;
    background: #fff;
    box-shadow: 0 4px 14px rgba(15, 23, 42, 0.03);
  }
  .surface-card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 14px;
  }
  .surface-icon {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    color: #1d4ed8;
    background: #e8f0ff;
    font-size: 8px;
    font-weight: 850;
  }
  .surface-card p {
    margin: 0;
    color: #64748b;
    font-size: 10px;
    line-height: 1.55;
  }
  .card-link {
    margin-top: 8px;
    padding: 0;
    border: 0;
    color: #1d4ed8;
    background: transparent;
    font-size: 9px;
    font-weight: 750;
  }
  .dev-link {
    margin-top: 10px;
  }
  .text-link {
    display: inline-block;
    margin-top: 10px;
    color: #2563eb;
    font-size: 9px;
    font-weight: 650;
    text-decoration: none;
  }
  .text-link:hover {
    text-decoration: underline;
  }
  @media (max-width: 1400px) {
    .context-item {
      display: none;
    }
  }
  @media (max-width: 1200px) {
    .topbar {
      gap: 6px 12px;
      padding: 6px 14px;
    }
    .brand {
      min-width: auto;
    }
    .brand > div {
      display: none;
    }
    .nav button {
      padding: 0 9px;
    }
    .zoom-control > span {
      display: none;
    }
    .context {
      gap: 8px;
    }
  }
  @media (max-width: 1050px) {
    .topbar {
      gap: 6px 14px;
      padding: 6px 18px;
    }
    .brand {
      min-width: 160px;
    }
    .body {
      padding: 22px 20px 50px;
    }
    .welcome {
      grid-template-columns: 1fr;
      padding: 26px;
    }
  }
  @media (max-width: 900px) {
    .target-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .context {
      flex-basis: 100%;
      justify-content: flex-end;
    }
  }
  @media (max-width: 760px) {
    .nav button {
      padding: 0 8px;
    }
    .surface-grid,
    .meta-grid {
      grid-template-columns: 1fr;
    }
    .project-head {
      align-items: flex-start;
      flex-direction: column;
    }
    .section-head {
      flex-direction: column;
    }
    .add-target {
      width: 100%;
    }
    .add-target select {
      flex: 1;
    }
  }
  @media (max-width: 620px) {
    .target-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
