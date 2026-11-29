<script lang="ts">
  import Icon from "./Icon.svelte";
  import type { TargetRun, TargetStatus } from "./data";

  type Props = {
    targets: TargetRun[];
    onopenPipeline: (id: string) => void;
  };

  let { targets, onopenPipeline }: Props = $props();

  const NODE_W = 196;
  const NODE_H = 162;
  const GAP = 42;
  const START_X = 44;
  const NODE_Y = 150;

  let selectedId = $state("");
  let zoom = $state(0.8);
  let notice = $state("");

  let selected = $derived(
    targets.find((target) => target.id === selectedId)
      ?? targets.find((target) => target.current)
      ?? targets[0],
  );
  let approved = $derived(targets.filter((target) => target.status === "approved").length);
  let validated = $derived(targets.filter((target) => target.status === "validated").length);
  let inProgress = $derived(targets.filter((target) => target.status === "in-progress").length);
  let blocked = $derived(targets.filter((target) => target.status === "blocked").length);
  let notStarted = $derived(targets.filter((target) => target.status === "not-started").length);
  let failedChecks = $derived(selected?.checks.filter((check) => check.status === "fail").length ?? 0);

  function nodeX(index: number) {
    return START_X + index * (NODE_W + GAP);
  }

  function worldWidth() {
    return nodeX(Math.max(0, targets.length - 1)) + NODE_W + 64;
  }

  function statusLabel(status: TargetStatus): string {
    const labels: Record<TargetStatus, string> = {
      approved: "Approved",
      validated: "Validated",
      "in-progress": "In progress",
      blocked: "Blocked",
      "not-started": "Not started",
    };
    return labels[status];
  }

  function dependencyName(id: string): string {
    return targets.find((target) => target.id === id)?.name ?? id;
  }

  function openPipeline() {
    if (!selected) return;
    if (selected.current) onopenPipeline(selected.id);
    else notice = "Only the CRS620 supplier plan is loaded in this prototype.";
  }

  function zoomBy(delta: number) {
    zoom = Math.min(1.1, Math.max(0.45, Math.round((zoom + delta) * 100) / 100));
  }

  let edges = $derived(
    targets.slice(0, -1).map((target, index) => ({
      from: nodeX(index) + NODE_W,
      to: nodeX(index + 1),
      y: NODE_Y + NODE_H / 2,
      kind: index < 2 ? "order" : "dependency",
    })),
  );
</script>

<div class="ms">
  <div class="ms-summary">
    <div class="ms-summary-copy">
      <p class="pp-eyebrow">MIGRATION SET</p>
      <h2>Nordic rollout · {targets.length} target runs</h2>
    </div>
    <div class="ms-summary-stats">
      <span class="ms-sum approved"><b>{approved}</b> approved</span>
      <span class="ms-sum validated"><b>{validated}</b> validated</span>
      <span class="ms-sum progress"><b>{inProgress}</b> in progress</span>
      <span class="ms-sum blocked"><b>{blocked}</b> blocked</span>
      <span class="ms-sum idle"><b>{notStarted}</b> not started</span>
    </div>
    <div class="ms-legend">
      <span><i class="solid"></i> suggested load order</span>
      <span><i class="dashed"></i> cross-target dependency</span>
    </div>
  </div>

  <div class="ms-main">
    <div class="ms-stage pp-scroll">
      <div class="ms-canvas" style={`width:${worldWidth() * zoom}px;height:${500 * zoom}px;`}>
        <div class="ms-world" style={`width:${worldWidth()}px;height:500px;transform:scale(${zoom});`}>
          <svg class="ms-edges" width={worldWidth()} height="500" viewBox={`0 0 ${worldWidth()} 500`} aria-hidden="true">
            <defs>
              <marker id="ms-arrow" markerWidth="7" markerHeight="7" refX="6" refY="3.5" orient="auto">
                <path d="M0 0 7 3.5 0 7z" fill="#a9b8cb" />
              </marker>
            </defs>
            {#each edges as edge}
              <path
                class={edge.kind}
                d={`M ${edge.from} ${edge.y} C ${edge.from + 22} ${edge.y}, ${edge.to - 22} ${edge.y}, ${edge.to} ${edge.y}`}
                marker-end="url(#ms-arrow)"
              />
            {/each}
          </svg>

          {#each targets as target, index}
            <div
              class="ms-node {target.status}"
              class:selected={target.id === selected?.id}
              class:current={target.current}
              style={`left:${nodeX(index)}px;top:${NODE_Y}px;width:${NODE_W}px;height:${NODE_H}px;`}
              role="button"
              tabindex="0"
              onclick={() => {
                selectedId = target.id;
                notice = "";
              }}
              onkeydown={(event) => {
                if (event.key === "Enter" || event.key === " ") {
                  event.preventDefault();
                  selectedId = target.id;
                  notice = "";
                }
              }}
            >
              <div class="ms-node-head">
                <span class="ms-order">{target.order}</span>
                <span class="ms-program">{target.program}</span>
                <span class="ms-status {target.status}">{statusLabel(target.status)}</span>
              </div>
              <strong>{target.name}</strong>
              <small><Icon name="file" size={11} /> {target.source}</small>
              <div class="ms-node-stats">
                <span>{target.rows.toLocaleString()} rows</span>
                <span>{target.columns} cols</span>
              </div>
              <div class="ms-node-foot">
                <span>{target.findings} findings</span>
                <span>{target.changes} changes</span>
              </div>
              {#if target.current}<span class="ms-current">CURRENT PLAN</span>{/if}
            </div>
          {/each}

          <div class="ms-future" style={`left:${START_X}px;top:370px;width:${NODE_W}px;height:96px;`}>
            <span>FUTURE TARGET</span>
            <strong>OIS005 · Customer items</strong>
            <p>Depends on Customer and Item. Not in the release-1 curated target set.</p>
          </div>
        </div>
      </div>
    </div>

    <div class="ms-zoom">
      <button onclick={() => zoomBy(-0.1)} aria-label="Zoom out">−</button>
      <span>{Math.round(zoom * 100)}%</span>
      <button onclick={() => zoomBy(0.1)} aria-label="Zoom in">+</button>
      <button class="ms-fit" onclick={() => (zoom = 0.58)}>Fit</button>
    </div>

    {#if selected}
      <aside class="ms-inspector">
        <header class="ms-inspector-head">
          <div>
            <p class="pp-eyebrow">TARGET RUN</p>
            <h3>{selected.program} · {selected.name}</h3>
            <span class="ms-status {selected.status}">{statusLabel(selected.status)}</span>
          </div>
          <span class="ms-order-badge">{selected.order}</span>
        </header>

        <div class="ms-inspector-body pp-scroll">
          <div class="ms-source">
            <Icon name="file" size={13} />
            <div>
              <strong>{selected.source}</strong>
              <small>{selected.rows.toLocaleString()} rows · {selected.columns} columns</small>
            </div>
          </div>

          <div class="ms-section">
            <h4>Dependencies</h4>
            {#if selected.dependencies.length === 0}
              <p class="ms-none">No upstream target. This run can start independently.</p>
            {:else}
              {#each selected.dependencies as dependency}
                <span class="ms-dependency"><Icon name="layers" size={11} /> {dependencyName(dependency)}</span>
              {/each}
            {/if}
          </div>

          <div class="ms-section">
            <h4>Cross-target checks</h4>
            {#each selected.checks as check}
              <div class="ms-check {check.status}">
                <span class="ms-check-icon">
                  {#if check.status === "pass"}<Icon name="check" size={11} />
                  {:else if check.status === "warn"}<Icon name="warning" size={11} />
                  {:else if check.status === "fail"}<Icon name="close" size={11} />
                  {:else}<Icon name="dots" size={11} />{/if}
                </span>
                <div>
                  <strong>{check.label}</strong>
                  <p>{check.detail}</p>
                </div>
              </div>
            {/each}
          </div>

          <div class="ms-gate {selected.status}">
            {#if selected.status === "approved"}
              <strong>Approved</strong>
              <p>Evidence chain complete; source hash and upload receipt recorded.</p>
            {:else if selected.status === "validated"}
              <strong>Ready for approval</strong>
              <p>No blocking cross-target check. Approval is still required before upload.</p>
            {:else if selected.status === "in-progress"}
              <strong>Approval blocked</strong>
              <p>{failedChecks} failed cross-target check{failedChecks === 1 ? "" : "s"}. Fix the mapping or the source before approval.</p>
            {:else if selected.status === "blocked"}
              <strong>Blocked by dependency</strong>
              <p>{failedChecks} failed cross-target check{failedChecks === 1 ? "" : "s"}. The target cannot be approved.</p>
            {:else}
              <strong>Not started</strong>
              <p>Add a source and build the cleansing plan before validation.</p>
            {/if}
          </div>

        </div>

        <div class="ms-inspector-foot">
          {#if selected.current}
            <button class="pp-btn pp-btn-primary ms-open" onclick={openPipeline}>
              Open cleansing pipeline
            </button>
          {:else}
            <button class="pp-btn ms-open" disabled>Preview only in this prototype</button>
          {/if}
          {#if notice}<p class="ms-notice">{notice}</p>{/if}
        </div>
      </aside>
    {/if}
  </div>
</div>

<style>
  .ms {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: #f8fafc;
  }
  .ms-summary {
    display: flex;
    align-items: center;
    gap: 18px;
    min-height: 58px;
    padding: 8px 16px;
    border-bottom: 1px solid var(--pp-line);
    background: #fff;
  }
  .ms-summary-copy h2 {
    margin: 2px 0 0;
    font-size: 14px;
    letter-spacing: -0.02em;
  }
  .ms-summary-stats {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin-left: auto;
  }
  .ms-sum {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 4px 7px;
    border-radius: 999px;
    color: var(--pp-muted);
    background: #f1f5f9;
    font-size: 8.5px;
    white-space: nowrap;
  }
  .ms-sum b {
    color: var(--pp-ink);
  }
  .ms-sum.approved {
    color: #047857;
    background: #ecfdf5;
  }
  .ms-sum.validated {
    color: #1d4ed8;
    background: #eff6ff;
  }
  .ms-sum.progress {
    color: #92400e;
    background: #fffbeb;
  }
  .ms-sum.blocked {
    color: #991b1b;
    background: #fef2f2;
  }
  .ms-sum.idle {
    color: #64748b;
    background: #f1f5f9;
  }
  .ms-legend {
    display: flex;
    gap: 10px;
    color: var(--pp-faint);
    font-size: 8px;
    white-space: nowrap;
  }
  .ms-legend span {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .ms-legend i {
    display: inline-block;
    width: 18px;
    height: 0;
    border-top: 1.4px solid #a9b8cb;
  }
  .ms-legend i.dashed {
    border-top-style: dashed;
  }
  .ms-main {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  .ms-stage {
    position: absolute;
    inset: 0;
    overflow: auto;
  }
  .ms-canvas {
    position: relative;
    min-width: 100%;
    min-height: 100%;
    background-color: #f8fafc;
    background-image: radial-gradient(#cbd5e1 0.7px, transparent 0.7px);
    background-size: 18px 18px;
  }
  .ms-world {
    position: absolute;
    top: 0;
    left: 0;
    transform-origin: top left;
  }
  .ms-edges {
    position: absolute;
    top: 0;
    left: 0;
    overflow: visible;
    pointer-events: none;
  }
  .ms-edges path {
    fill: none;
    stroke: #b4c3d6;
    stroke-width: 1.4;
  }
  .ms-edges path.dependency {
    stroke: #c4b5fd;
    stroke-dasharray: 4 4;
  }
  .ms-node {
    position: absolute;
    display: flex;
    flex-direction: column;
    padding: 10px 11px;
    border: 1px solid var(--pp-line);
    border-radius: 12px;
    background: #fff;
    box-shadow: 0 5px 14px rgba(15, 23, 42, 0.07);
    cursor: pointer;
    text-align: left;
    transition: 0.14s ease;
  }
  .ms-node:hover {
    border-color: #b9c7d8;
    box-shadow: 0 8px 20px rgba(15, 23, 42, 0.11);
  }
  .ms-node.selected {
    border-color: #60a5fa;
    box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.14), 0 8px 20px rgba(15, 23, 42, 0.1);
  }
  .ms-node.current {
    border-color: #93c5fd;
    background: linear-gradient(135deg, #f8fbff, #fff 60%);
  }
  .ms-node.approved {
    border-left: 3px solid #10b981;
  }
  .ms-node.validated {
    border-left: 3px solid #3b82f6;
  }
  .ms-node.in-progress {
    border-left: 3px solid #f59e0b;
  }
  .ms-node.blocked {
    border-left: 3px solid #ef4444;
  }
  .ms-node.not-started {
    border-left: 3px solid #cbd5e1;
    opacity: 0.82;
  }
  .ms-node-head {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .ms-order {
    color: var(--pp-faint);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 8px;
  }
  .ms-program {
    color: var(--pp-brand-dark);
    font-size: 8.5px;
    font-weight: 750;
    letter-spacing: 0.03em;
  }
  .ms-status {
    display: inline-flex;
    align-items: center;
    padding: 2px 5px;
    border-radius: 999px;
    color: #475569;
    background: #f1f5f9;
    font-size: 7.5px;
    font-weight: 700;
    white-space: nowrap;
  }
  .ms-node-head .ms-status {
    margin-left: auto;
  }
  .ms-status.approved {
    color: #047857;
    background: #d1fae5;
  }
  .ms-status.validated {
    color: #1d4ed8;
    background: #dbeafe;
  }
  .ms-status.in-progress {
    color: #92400e;
    background: #fef3c7;
  }
  .ms-status.blocked {
    color: #991b1b;
    background: #fee2e2;
  }
  .ms-status.not-started {
    color: #64748b;
    background: #f1f5f9;
  }
  .ms-node > strong {
    display: block;
    margin-top: 9px;
    font-size: 13px;
    font-weight: 750;
    letter-spacing: -0.02em;
  }
  .ms-node > small {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 3px;
    overflow: hidden;
    color: var(--pp-muted);
    font-size: 8.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ms-node-stats {
    display: flex;
    gap: 5px;
    margin-top: 8px;
    color: var(--pp-ink);
    font-size: 8.5px;
  }
  .ms-node-stats span {
    padding: 2px 5px;
    border-radius: 4px;
    background: #f8fafc;
  }
  .ms-node-foot {
    display: flex;
    gap: 8px;
    margin-top: auto;
    padding-top: 7px;
    color: var(--pp-faint);
    font-size: 8px;
  }
  .ms-current {
    position: absolute;
    top: -9px;
    left: 10px;
    padding: 2px 6px;
    border-radius: 999px;
    color: #1d4ed8;
    background: #dbeafe;
    font-size: 6.5px;
    font-weight: 850;
    letter-spacing: 0.08em;
  }
  .ms-future {
    position: absolute;
    padding: 9px 10px;
    border: 1px dashed #cbd5e1;
    border-radius: 10px;
    background: #fbfdff;
    color: var(--pp-muted);
  }
  .ms-future > span {
    color: var(--pp-faint);
    font-size: 7px;
    font-weight: 800;
    letter-spacing: 0.1em;
  }
  .ms-future strong {
    display: block;
    margin-top: 4px;
    color: var(--pp-ink);
    font-size: 10px;
  }
  .ms-future p {
    margin: 4px 0 0;
    font-size: 8px;
    line-height: 1.4;
  }
  .ms-zoom {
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
  .ms-zoom button {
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
  .ms-zoom button:hover {
    background: #f1f5f9;
  }
  .ms-zoom span {
    min-width: 34px;
    color: var(--pp-ink);
    font-size: 9px;
    text-align: center;
  }
  .ms-zoom .ms-fit {
    font-size: 8.5px;
  }
  .ms-inspector {
    position: absolute;
    top: 14px;
    right: 14px;
    bottom: 14px;
    z-index: 4;
    display: flex;
    flex-direction: column;
    width: 312px;
    overflow: hidden;
    border: 1px solid var(--pp-line);
    border-radius: 12px;
    background: #fff;
    box-shadow: 0 16px 40px rgba(15, 23, 42, 0.16);
  }
  .ms-inspector-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
    padding: 12px 14px;
    border-bottom: 1px solid var(--pp-line-soft);
  }
  .ms-inspector-head h3 {
    margin: 2px 0 5px;
    font-size: 15px;
    letter-spacing: -0.02em;
  }
  .ms-order-badge {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    color: var(--pp-brand-dark);
    background: #eff6ff;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 10px;
    font-weight: 750;
  }
  .ms-inspector-body {
    flex: 1;
    overflow: auto;
    padding: 13px 14px 18px;
  }
  .ms-source {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 9px;
    border: 1px solid var(--pp-line-soft);
    border-radius: 8px;
    background: #fbfdff;
  }
  .ms-source > div {
    min-width: 0;
  }
  .ms-source strong,
  .ms-source small {
    display: block;
  }
  .ms-source strong {
    overflow: hidden;
    font-size: 9.5px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ms-source small {
    margin-top: 2px;
    color: var(--pp-faint);
    font-size: 8px;
  }
  .ms-section {
    margin-top: 13px;
  }
  .ms-section h4 {
    margin: 0 0 6px;
    color: var(--pp-muted);
    font-size: 8px;
    font-weight: 850;
    letter-spacing: 0.09em;
    text-transform: uppercase;
  }
  .ms-none {
    margin: 0;
    color: var(--pp-faint);
    font-size: 8.5px;
    line-height: 1.45;
  }
  .ms-dependency {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin: 0 4px 4px 0;
    padding: 3px 6px;
    border-radius: 999px;
    color: var(--pp-muted);
    background: #f1f5f9;
    font-size: 8px;
  }
  .ms-check {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 6px 0;
    border-bottom: 1px solid var(--pp-line-soft);
  }
  .ms-check-icon {
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    color: #64748b;
    background: #f1f5f9;
  }
  .ms-check.pass .ms-check-icon {
    color: #047857;
    background: #d1fae5;
  }
  .ms-check.warn .ms-check-icon {
    color: #b45309;
    background: #fef3c7;
  }
  .ms-check.fail .ms-check-icon {
    color: #b91c1c;
    background: #fee2e2;
  }
  .ms-check strong {
    display: block;
    font-size: 8.5px;
    font-weight: 700;
  }
  .ms-check p {
    margin: 2px 0 0;
    color: var(--pp-muted);
    font-size: 8px;
    line-height: 1.4;
  }
  .ms-gate {
    margin-top: 13px;
    padding: 9px 10px;
    border: 1px solid var(--pp-line);
    border-radius: 8px;
    background: #fbfdff;
  }
  .ms-gate strong {
    display: block;
    font-size: 9px;
  }
  .ms-gate p {
    margin: 3px 0 0;
    color: var(--pp-muted);
    font-size: 8px;
    line-height: 1.45;
  }
  .ms-gate.approved {
    border-color: #a7f3d0;
    background: #f0fdf7;
  }
  .ms-gate.approved strong {
    color: #047857;
  }
  .ms-gate.validated {
    border-color: #bfdbfe;
    background: #f8fbff;
  }
  .ms-gate.validated strong {
    color: #1d4ed8;
  }
  .ms-gate.in-progress,
  .ms-gate.blocked {
    border-color: #fecaca;
    background: #fff7f7;
  }
  .ms-gate.in-progress strong,
  .ms-gate.blocked strong {
    color: #b91c1c;
  }
  .ms-inspector-foot {
    flex: 0 0 auto;
    padding: 10px 14px;
    border-top: 1px solid var(--pp-line-soft);
    background: #fff;
  }
  .ms-open {
    width: 100%;
    justify-content: center;
    margin-top: 0;
    padding: 8px 10px;
    font-size: 9.5px;
  }
  .ms-notice {
    margin: 6px 0 0;
    color: var(--pp-faint);
    font-size: 8px;
    line-height: 1.4;
    text-align: center;
  }
  @media (max-width: 1100px) {
    .ms-summary {
      gap: 10px;
    }
    .ms-legend {
      display: none;
    }
    .ms-inspector {
      width: 286px;
    }
  }
</style>
