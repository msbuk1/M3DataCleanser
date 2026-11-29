<script lang="ts">
  import Icon from "./Icon.svelte";
  import {
    columns,
    coverage,
    overLengthValues,
    referenceKindLabel,
    tableColumn,
    type ConversionTable,
    type Row,
  } from "./data";

  type Props = {
    tables: ConversionTable[];
    activeTableId: string;
    column: string;
    rows: Row[];
    onclose: () => void;
    onselect: (id: string) => void;
  };

  let { tables, activeTableId, column, rows, onclose, onselect }: Props = $props();

  let fallback = $state<"keep" | "blank" | "block">("keep");
  let added = $state<string[]>([]);
  let adding = $state(false);
  let pickedSource = $state("");

  let activeTable = $derived(tables.find((table) => table.id === activeTableId) ?? tables[0]);
  let effectiveColumn = $derived(column || tableColumn(activeTable.id));
  let columnDef = $derived(columns.find((entry) => entry.key === effectiveColumn));
  let cov = $derived(coverage(rows, effectiveColumn, activeTable));
  let longValues = $derived(overLengthValues(activeTable, effectiveColumn, rows));
  let referenceCount = $derived(tables.filter((table) => table.source.kind !== "csv").length);
  let customCount = $derived(tables.length - referenceCount);
  let sharedCount = $derived(tables.filter((table) => table.scope === "shared").length);
  let projectCount = $derived(tables.length - sharedCount);
  let confidenceLabel = $derived(
    activeTable.source.confidence === "metadata"
      ? "Metadata-evidenced"
      : activeTable.source.confidence === "candidate"
        ? "Candidate — confirm"
        : "Custom — not M3",
  );

  function addMapping() {
    const first = cov.unmapped[0];
    if (first && !added.includes(first)) added = [...added, first];
  }

  function chooseSource(kind: string) {
    pickedSource = kind;
    adding = false;
  }
</script>

<button class="pp-backdrop" aria-label="Close conversion tables" onclick={onclose}></button>

<div class="td" role="dialog" aria-modal="true" aria-label="Conversion tables">
  <header class="td-head">
    <div>
      <p class="pp-eyebrow">REFERENCE DATA</p>
      <h2>Conversion tables</h2>
      <p>Prefer M3 reference data. Use a custom CSV only where M3 has no usable source.</p>
    </div>
    <button class="pp-btn-icon" onclick={onclose} aria-label="Close conversion tables">
      <Icon name="close" size={15} />
    </button>
  </header>

  <div class="td-body">
    <nav class="td-nav pp-scroll">
      {#each tables as table}
        <button class:active={table.id === activeTable.id} onclick={() => onselect(table.id)}>
          <span class="td-nav-icon"><Icon name="table" size={15} /></span>
          <span>
            <strong>{table.name}</strong>
            <small>{table.rows.length} mappings · {referenceKindLabel(table.source.kind)}</small>
          </span>
        </button>
      {/each}

      <button class="td-load" onclick={() => (adding = !adding)}>
        <Icon name="plus" size={15} />
        <span>
          <strong>Add reference table</strong>
          <small>CSYTAB, CSYPAR, M3 table or MI</small>
        </span>
      </button>

      {#if adding}
        <div class="td-source-picker">
          <button onclick={() => chooseSource("CSYTAB code table")}>
            <strong>CSYTAB code table</strong>
            <small>Country, currency, groups, language</small>
          </button>
          <button onclick={() => chooseSource("CSYPAR parameter")}>
            <strong>CSYPAR parameter</strong>
            <small>Company or division defaults</small>
          </button>
          <button onclick={() => chooseSource("Dedicated M3 table")}>
            <strong>Dedicated M3 table</strong>
            <small>CCCSET, CQLICP, MITWHL, CFACIL</small>
          </button>
          <button onclick={() => chooseSource("MI API")}>
            <strong>MI API</strong>
            <small>CRS620, CRS610, MMS005</small>
          </button>
          <button class="fallback" onclick={() => chooseSource("Custom CSV fallback")}>
            <strong>Custom CSV fallback</strong>
            <small>Only when M3 has no source</small>
          </button>
        </div>
      {/if}

      {#if pickedSource}
        <p class="td-picked"><Icon name="check" size={11} /> {pickedSource} queued</p>
      {/if}

      <p class="td-nav-note">Reference values are shared per tenant and cached with the metadata snapshot. Aliases, draft mappings, and custom CSVs live with the project and are recorded on the approval evidence chain.</p>
    </nav>

    <section class="td-detail pp-scroll">
      <div class="td-title">
        <div>
          <h3>{activeTable.name}</h3>
          <p><Icon name="file" size={13} /> {activeTable.file} · {activeTable.updated}</p>
        </div>
        <button class="pp-btn" onclick={() => (adding = !adding)}>
          {activeTable.source.kind === "csv" ? "Replace file" : "Sync from M3"}
        </button>
      </div>

      <div class="td-source">
        <div class="td-source-head">
          <div class="td-source-tags">
            <span class="td-kind {activeTable.source.kind}">{referenceKindLabel(activeTable.source.kind)}</span>
            <span class="td-scope {activeTable.scope}">{activeTable.scope === "shared" ? "Shared reference" : "Project table"}</span>
          </div>
          <span class="td-confidence {activeTable.source.confidence}">{confidenceLabel}</span>
        </div>
        <strong>{activeTable.source.label}</strong>
        <p>
          {#if activeTable.source.program}{activeTable.source.program}{/if}
          {#if activeTable.source.table} · {activeTable.source.table}{/if}
          {#if activeTable.source.field} · {activeTable.source.field}{/if}
          {#if activeTable.source.constant} · STCO {activeTable.source.constant}{/if}
        </p>
        {#if activeTable.source.note}<p class="td-source-note">{activeTable.source.note}</p>{/if}
        {#if activeTable.aliasSource}
          <p class="td-source-note"><strong>Aliases:</strong> {activeTable.aliasSource}</p>
        {/if}
      </div>

      {#if columnDef}
        <div class="td-field">
          <div>
            <span>Target field</span>
            <strong>{columnDef.m3} · {columnDef.label}</strong>
          </div>
          <p>{columnDef.origin}</p>
          <p>
            {columnDef.file} · {columnDef.program}
            {#if columnDef.maxLength} · length {columnDef.maxLength}{/if}
            {#if columnDef.mandatory} · required{/if}
          </p>
        </div>
      {/if}

      <div class="td-coverage">
        <div class="td-coverage-head">
          <span>Coverage in <code>{effectiveColumn}</code></span>
          <strong>{cov.mapped} / {cov.total} values · {cov.percent}%</strong>
        </div>
        <div class="td-bar"><span style={`width:${cov.percent}%`} class:partial={cov.percent < 100}></span></div>
        {#if cov.unmapped.length > 0}
          <p class="td-warn">
            <Icon name="warning" size={13} />
            {cov.unmapped.length} value{cov.unmapped.length === 1 ? "" : "s"} not covered:
            {#each cov.unmapped as value}<code>{value}</code>{/each}
          </p>
        {:else}
          <p class="td-ok"><Icon name="check" size={13} /> Every source value in this column is covered.</p>
        {/if}
      </div>

      {#if longValues.length > 0 && columnDef}
        <div class="td-length">
          <Icon name="warning" size={14} />
          <div>
            <strong>Block approval: {longValues.length} mapped value{longValues.length === 1 ? "" : "s"} exceed the target length</strong>
            <p>{longValues.join(", ")} · {columnDef.m3} allows {columnDef.maxLength} characters. Choose a shorter code or map to a different target field; approval stays blocked until this is resolved.</p>
          </div>
        </div>
      {/if}

      <div class="td-table-wrap pp-scroll">
        <table>
          <thead>
            <tr><th>{activeTable.keyLabel}</th><th></th><th>{activeTable.valueLabel}</th><th>Note</th></tr>
          </thead>
          <tbody>
            {#each activeTable.rows as row}
              <tr class:over-length={columnDef?.maxLength && row.value.length > columnDef.maxLength}>
                <td><code>{row.key}</code></td>
                <td class="td-arrow">→</td>
                <td><code class="td-value">{row.value}</code></td>
                <td>{row.note ?? "—"}</td>
              </tr>
            {/each}
            {#each added as key}
              <tr class="td-added">
                <td><code>{key}</code></td>
                <td class="td-arrow">→</td>
                <td><code class="td-value">NEW</code></td>
                <td>Queued until you save the table</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>

      {#if cov.unmapped.length > 0}
        <div class="td-add">
          <p class="td-label">Add a mapping</p>
          <div class="td-add-row">
            <select class="pp-select">
              {#each cov.unmapped as value}<option>{value}</option>{/each}
            </select>
            <span>→</span>
            <input class="pp-input" placeholder="M3 code" value={added.length > 0 ? "NEW" : ""} />
            <button class="pp-btn pp-btn-primary" onclick={addMapping}>Add mapping</button>
          </div>
          <p>Unmapped values never disappear silently. The step shows the gap and the fallback policy decides what happens at validation.</p>
        </div>
      {/if}

      <div class="td-fallback">
        <p class="td-label">When no mapping matches</p>
        <div class="pp-seg">
          <button class:on={fallback === "keep"} onclick={() => (fallback = "keep")}>Keep original</button>
          <button class:on={fallback === "blank"} onclick={() => (fallback = "blank")}>Set blank</button>
          <button class:on={fallback === "block"} onclick={() => (fallback = "block")}>Block validation</button>
        </div>
        <p>The fallback is recorded in the plan so the same table behaves the same way on every run.</p>
      </div>
    </section>
  </div>

  <footer class="td-foot">
    <span>{sharedCount} shared references · {projectCount} project tables · {referenceCount} reference-backed · {customCount} custom · snapshot 16.0.0</span>
    <button class="pp-btn pp-btn-primary" onclick={onclose}>Done</button>
  </footer>
</div>

<style>
  .td {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: 70;
    display: flex;
    flex-direction: column;
    width: min(800px, 95vw);
    background: #fff;
    box-shadow: -18px 0 50px rgba(15, 23, 42, 0.18);
  }
  .td-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 20px;
    padding: 20px 22px 16px;
    border-bottom: 1px solid var(--pp-line-soft);
  }
  .td-head h2 {
    margin: 4px 0 5px;
    font-size: 21px;
    letter-spacing: -0.025em;
  }
  .td-head p:last-child {
    margin: 0;
    color: var(--pp-muted);
    font-size: 12px;
  }
  .td-body {
    display: grid;
    grid-template-columns: 206px minmax(0, 1fr);
    min-height: 0;
    flex: 1;
  }
  .td-nav {
    display: flex;
    flex-direction: column;
    gap: 3px;
    overflow: auto;
    padding: 14px 10px;
    border-right: 1px solid var(--pp-line-soft);
    background: #fbfdff;
  }
  .td-nav > button {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 9px 8px;
    border: 1px solid transparent;
    border-radius: 8px;
    color: var(--pp-ink);
    background: transparent;
    text-align: left;
  }
  .td-nav > button:hover {
    background: #f1f5f9;
  }
  .td-nav > button.active {
    border-color: #bfdbfe;
    background: var(--pp-brand-soft);
  }
  .td-nav-icon {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 7px;
    color: var(--pp-brand);
    background: #e0edff;
  }
  .td-nav strong {
    display: block;
    font-size: 11px;
    font-weight: 700;
  }
  .td-nav small {
    display: block;
    margin-top: 1px;
    color: var(--pp-faint);
    font-size: 9px;
  }
  .td-nav .td-load {
    margin-top: 10px;
    border: 1px dashed #c7d2e1;
    color: var(--pp-muted);
  }
  .td-source-picker {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin: 5px 0 0;
    padding: 5px;
    border: 1px solid #e2e8f0;
    border-radius: 8px;
    background: #fff;
    box-shadow: 0 8px 18px rgba(15, 23, 42, 0.08);
  }
  .td-source-picker button {
    padding: 6px 7px;
    border: 0;
    border-radius: 6px;
    color: var(--pp-ink);
    background: transparent;
    text-align: left;
  }
  .td-source-picker button:hover {
    background: #f1f5f9;
  }
  .td-source-picker strong,
  .td-source-picker small {
    display: block;
  }
  .td-source-picker strong {
    font-size: 9.5px;
    font-weight: 700;
  }
  .td-source-picker small {
    margin-top: 1px;
    color: var(--pp-faint);
    font-size: 8.5px;
  }
  .td-source-picker .fallback strong {
    color: #b45309;
  }
  .td-picked {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 7px 2px;
    color: var(--pp-green);
    font-size: 8.5px;
    line-height: 1.4;
  }
  .td-nav-note {
    margin: 10px 4px;
    color: var(--pp-faint);
    font-size: 9px;
    line-height: 1.5;
  }
  .td-detail {
    overflow: auto;
    padding: 18px 20px 28px;
  }
  .td-title {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
  }
  .td-title h3 {
    margin: 0 0 4px;
    font-size: 16px;
  }
  .td-title p {
    display: flex;
    align-items: center;
    gap: 5px;
    margin: 0;
    color: var(--pp-muted);
    font-size: 10px;
  }
  .td-source {
    margin-top: 14px;
    padding: 11px 12px;
    border: 1px solid #dbeafe;
    border-radius: 10px;
    background: linear-gradient(135deg, #f8fbff, #fff 70%);
  }
  .td-source-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 6px;
  }
  .td-source-tags {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .td-scope {
    padding: 2px 6px;
    border-radius: 999px;
    color: #1d4ed8;
    background: #e0edff;
    font-size: 8px;
    font-weight: 700;
  }
  .td-scope.project {
    color: #6d28d9;
    background: #f1eafe;
  }
  .td-kind {
    display: inline-flex;
    align-items: center;
    padding: 2px 6px;
    border-radius: 999px;
    color: #1d4ed8;
    background: #e0edff;
    font-size: 8px;
    font-weight: 800;
    letter-spacing: 0.07em;
    text-transform: uppercase;
  }
  .td-kind.csytab {
    color: #6d28d9;
    background: #f1eafe;
  }
  .td-kind.csv {
    color: #b45309;
    background: #fef3c7;
  }
  .td-kind.mi {
    color: #047857;
    background: #d1fae5;
  }
  .td-confidence {
    font-size: 8px;
    font-weight: 700;
  }
  .td-confidence.metadata {
    color: var(--pp-green);
  }
  .td-confidence.candidate {
    color: var(--pp-amber);
  }
  .td-confidence.custom {
    color: #b45309;
  }
  .td-source strong {
    display: block;
    font-size: 11px;
    font-weight: 750;
  }
  .td-source p {
    margin: 3px 0 0;
    color: var(--pp-muted);
    font-size: 9.5px;
    line-height: 1.45;
  }
  .td-source .td-source-note {
    color: var(--pp-faint);
    font-size: 9px;
  }
  .td-source .td-source-note strong {
    color: var(--pp-muted);
    font-weight: 750;
  }
  .td-field {
    margin-top: 10px;
    padding: 9px 11px;
    border: 1px solid var(--pp-line-soft);
    border-radius: 9px;
    background: #fbfdff;
  }
  .td-field > div {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
  }
  .td-field span {
    color: var(--pp-muted);
    font-size: 8px;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .td-field strong {
    color: var(--pp-ink);
    font-size: 10px;
  }
  .td-field p {
    margin: 3px 0 0;
    color: var(--pp-faint);
    font-size: 8.5px;
    line-height: 1.4;
  }
  .td-coverage {
    margin-top: 12px;
    padding: 10px 11px;
    border: 1px solid var(--pp-line);
    border-radius: 10px;
    background: #fbfdff;
  }
  .td-coverage-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    color: var(--pp-muted);
    font-size: 9.5px;
  }
  .td-coverage-head strong {
    color: var(--pp-ink);
    font-size: 9.5px;
  }
  .td-coverage-head code {
    color: var(--pp-brand-dark);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 9px;
  }
  .td-bar {
    height: 6px;
    margin-top: 8px;
    overflow: hidden;
    border-radius: 99px;
    background: #e6edf7;
  }
  .td-bar span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: #10b981;
    transition: width 0.2s ease;
  }
  .td-bar span.partial {
    background: #f59e0b;
  }
  .td-warn,
  .td-ok {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
    margin: 9px 0 0;
    font-size: 9.5px;
    line-height: 1.5;
  }
  .td-warn {
    color: var(--pp-amber);
  }
  .td-ok {
    color: var(--pp-green);
  }
  .td-warn code {
    padding: 1px 4px;
    border-radius: 4px;
    background: #fef3c7;
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 8.5px;
  }
  .td-length {
    display: flex;
    align-items: flex-start;
    gap: 7px;
    margin-top: 10px;
    padding: 9px 11px;
    border: 1px solid #fecaca;
    border-radius: 9px;
    color: #991b1b;
    background: #fff7f7;
    font-size: 9.5px;
    line-height: 1.45;
  }
  .td-length strong {
    display: block;
    font-size: 9.5px;
  }
  .td-length p {
    margin: 3px 0 0;
    color: #b91c1c;
  }
  .td-table-wrap {
    max-height: 290px;
    margin-top: 12px;
    overflow: auto;
    border: 1px solid var(--pp-line);
    border-radius: 9px;
  }
  .td-table-wrap table {
    width: 100%;
    border-collapse: collapse;
    font-size: 10.5px;
  }
  .td-table-wrap th {
    position: sticky;
    top: 0;
    z-index: 1;
    padding: 7px 9px;
    color: var(--pp-muted);
    background: #f8fafc;
    font-size: 8.5px;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-align: left;
    text-transform: uppercase;
  }
  .td-table-wrap td {
    padding: 6px 9px;
    border-top: 1px solid var(--pp-line-soft);
    color: var(--pp-muted);
  }
  .td-table-wrap td code {
    color: var(--pp-ink);
    font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
    font-size: 9.5px;
  }
  .td-table-wrap tr.over-length td {
    background: #fff7f7;
  }
  .td-table-wrap tr.over-length td:last-child {
    color: #b91c1c;
  }
  .td-arrow {
    width: 22px;
    color: #b6c3d3 !important;
    text-align: center;
  }
  .td-value {
    color: var(--pp-brand-dark) !important;
    font-weight: 700;
  }
  .td-added td {
    background: #fffbeb;
  }
  .td-add {
    margin-top: 12px;
    padding: 11px;
    border: 1px solid #fde68a;
    border-radius: 10px;
    background: #fffbeb;
  }
  .td-add > .td-label {
    display: block;
    margin: 0 0 7px;
    color: var(--pp-amber);
    font-size: 8.5px;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .td-add-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 16px minmax(0, 1fr) auto;
    align-items: center;
    gap: 7px;
  }
  .td-add-row > span {
    color: var(--pp-faint);
    text-align: center;
  }
  .td-add p,
  .td-fallback p {
    margin: 8px 0 0;
    color: #92722a;
    font-size: 8.5px;
    line-height: 1.5;
  }
  .td-fallback {
    margin-top: 14px;
    padding-top: 12px;
    border-top: 1px solid var(--pp-line-soft);
  }
  .td-fallback > .td-label {
    display: block;
    margin: 0 0 8px;
    color: var(--pp-muted);
    font-size: 8.5px;
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .td-fallback p {
    color: var(--pp-faint);
  }
  .td-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 12px 22px;
    border-top: 1px solid var(--pp-line-soft);
    color: var(--pp-faint);
    font-size: 9.5px;
  }
  @media (max-width: 720px) {
    .td-body {
      grid-template-columns: 1fr;
    }
    .td-nav {
      display: none;
    }
  }
</style>
