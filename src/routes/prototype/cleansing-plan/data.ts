// Throwaway prototype data and a tiny in-memory cleansing engine.
// The real implementation belongs in Rust; this exists only to make the
// cleansing-plan UI tangible.

export type Row = Record<string, string>;

export type ColumnDef = {
  key: string;
  m3: string;
  label: string;
  type: "text" | "code" | "phone" | "email";
  width: number;
  maxLength?: number;
  mandatory?: boolean;
  file?: string;
  program?: string;
  origin?: string;
  reference?: string;
};

export type ReferenceKind = "csytab" | "csypar" | "table" | "mi" | "curated" | "csv";

export type ReferenceSource = {
  kind: ReferenceKind;
  label: string;
  program?: string;
  table?: string;
  field?: string;
  constant?: string;
  confidence: "metadata" | "candidate" | "custom";
  note?: string;
};

export type StepKind =
  | "trim"
  | "case"
  | "replace"
  | "truncate"
  | "lookup"
  | "pattern"
  | "fill"
  | "dedupe";

export type StepParams = {
  mode?: "both" | "leading" | "trailing";
  collapse?: boolean;
  case?: "upper" | "lower" | "title";
  preserve?: string[];
  find?: string;
  replace?: string;
  wholeCell?: boolean;
  length?: number;
  tableId?: string;
  format?: "e164" | "digits";
  keep?: "first" | "last";
  value?: string;
  fallback?: "keep" | "blank" | "block";
};

export type Step = {
  id: string;
  kind: StepKind;
  label: string;
  column: string;
  params: StepParams;
  enabled: boolean;
  note?: string;
};

export type ConversionTable = {
  id: string;
  name: string;
  file: string;
  keyLabel: string;
  valueLabel: string;
  updated: string;
  source: ReferenceSource;
  scope: "shared" | "project";
  aliasSource?: string;
  rows: { key: string; value: string; note?: string }[];
};

export type Finding = {
  id: string;
  title: string;
  detail: string;
  count: number;
  severity: "high" | "medium" | "low";
  column: string;
  suggested: string;
  suggestedKind?: StepKind;
  stepId?: string;
};

export type Change = {
  src_row: string;
  column: string;
  before: string;
  after: string;
};

export type StepResult = {
  stepId: string;
  changed: number;
  removed: number;
  removedRows: Row[];
  changes: Change[];
  unmapped: string[];
  beforeRows: Row[];
  afterRows: Row[];
};

export type PlanRun = {
  rows: Row[];
  results: Record<string, StepResult>;
  totalChanges: number;
  totalRemoved: number;
};

export type TargetStatus = "approved" | "validated" | "in-progress" | "blocked" | "not-started";

export type CrossCheck = {
  label: string;
  status: "pass" | "warn" | "fail" | "not-run";
  detail: string;
};

export type TargetRun = {
  id: string;
  order: string;
  program: string;
  name: string;
  source: string;
  rows: number;
  columns: number;
  status: TargetStatus;
  findings: number;
  changes: number;
  current?: boolean;
  dependencies: string[];
  checks: CrossCheck[];
  note: string;
};

export const PRESERVE = ["LTD", "AB", "GMBH", "INC"];

export const columns: ColumnDef[] = [
  {
    key: "SUPPLIER_NO", m3: "IDSUNO", label: "Supplier number", type: "text", width: 118,
    maxLength: 10, mandatory: true, file: "CIDMAS", program: "CRS620", origin: "Supplier master",
  },
  {
    key: "NAME", m3: "IDSUNM", label: "Supplier name", type: "text", width: 188,
    maxLength: 36, mandatory: true, file: "CIDMAS", program: "CRS620", origin: "Supplier master",
  },
  {
    key: "COUNTRY", m3: "IDCSCD", label: "Country", type: "code", width: 104,
    maxLength: 3, file: "CIDMAS", program: "CRS620", origin: "Supplier master",
    reference: "CCCSET · CRS045",
  },
  {
    key: "CURRENCY", m3: "IICUCD", label: "Currency", type: "code", width: 92,
    maxLength: 3, file: "CIDVEN", program: "CRS624", origin: "Supplier purchase accounting",
    reference: "CSYTAB 055 · CRS055",
  },
  {
    key: "PAY_TERM", m3: "IITEPY", label: "Payment terms", type: "code", width: 118,
    maxLength: 3, file: "CIDVEN", program: "CRS624", origin: "Supplier purchase accounting",
    reference: "CQLICP · CRS075",
  },
  {
    key: "SUPPLIER_GROUP", m3: "IISUCL", label: "Supplier group", type: "code", width: 132,
    maxLength: 3, file: "CIDVEN", program: "CRS624", origin: "Supplier purchase accounting",
    reference: "CSYTAB 150 · CRS150",
  },
  {
    key: "PHONE", m3: "IDPHNO", label: "Phone", type: "phone", width: 148,
    maxLength: 16, file: "CIDMAS", program: "CRS620", origin: "Supplier master",
  },
  {
    key: "EMAIL", m3: "—", label: "Email", type: "email", width: 186,
    maxLength: 50, file: "—", program: "—", origin: "Not in the MCO-060 supplier extract",
  },
  {
    key: "DESCRIPTION", m3: "—", label: "Description", type: "text", width: 240,
    maxLength: 40, file: "—", program: "—", origin: "Not in the MCO-060 supplier extract",
  },
  {
    key: "STATUS", m3: "IDSTAT", label: "Status", type: "code", width: 96,
    maxLength: 2, file: "CIDMAS", program: "CRS620", origin: "20 active · 10 preliminary",
  },
];

export const rawRows: Row[] = [
  {
    src_row: "1",
    SUPPLIER_NO: " 1001 ",
    NAME: "ACME  INDUSTRIAL  LTD",
    COUNTRY: "USA",
    CURRENCY: "$",
    PAY_TERM: "N30",
    SUPPLIER_GROUP: "A01",
    PHONE: "+1 (555) 010-2000",
    EMAIL: "SALES@ACME.COM ",
    DESCRIPTION: "Global industrial supplier of fasteners and fittings",
    STATUS: "Active",
  },
  {
    src_row: "2",
    SUPPLIER_NO: "1002",
    NAME: "acme industrial ltd",
    COUNTRY: "U.S.",
    CURRENCY: "USD",
    PAY_TERM: "NET 30",
    SUPPLIER_GROUP: "A1",
    PHONE: "555.010.2001",
    EMAIL: "sales@acme.com",
    DESCRIPTION: "Industrial fasteners",
    STATUS: "ACTIVE",
  },
  {
    src_row: "3",
    SUPPLIER_NO: "1003",
    NAME: "Acme Industrial Ltd.",
    COUNTRY: "United States",
    CURRENCY: "US$",
    PAY_TERM: "30 DAYS",
    SUPPLIER_GROUP: "GROUP A01",
    PHONE: "555 010 2002",
    EMAIL: "Sales@Acme.com",
    DESCRIPTION: "Fasteners and fittings",
    STATUS: "A",
  },
  {
    src_row: "4",
    SUPPLIER_NO: "1004",
    NAME: "BOREAL  TRADING AB",
    COUNTRY: "Sweden",
    CURRENCY: "SEK",
    PAY_TERM: "N60",
    SUPPLIER_GROUP: "B02",
    PHONE: "+46 8 555 010 30",
    EMAIL: "info@boreal.se",
    DESCRIPTION: "Nordic trading partner for industrial components",
    STATUS: "Active",
  },
  {
    src_row: "5",
    SUPPLIER_NO: "1005",
    NAME: "Boreal Trading AB",
    COUNTRY: "SE",
    CURRENCY: "KR",
    PAY_TERM: "N 60",
    SUPPLIER_GROUP: "B2",
    PHONE: "+46 (8) 555-010-31",
    EMAIL: "INFO@BOREAL.SE ",
    DESCRIPTION: "Nordic trading",
    STATUS: "ACTIVE",
  },
  {
    src_row: "6",
    SUPPLIER_NO: "1006",
    NAME: "  Cobalt  Supplies  GmbH ",
    COUNTRY: "Germany",
    CURRENCY: "EUR",
    PAY_TERM: "NET60",
    SUPPLIER_GROUP: "C03",
    PHONE: "+49 30 555 010 40",
    EMAIL: "einkauf@cobalt.de",
    DESCRIPTION: "German supplier of precision machined parts and assemblies",
    STATUS: "Active",
  },
  {
    src_row: "7",
    SUPPLIER_NO: "1001",
    NAME: "ACME INDUSTRIAL LTD",
    COUNTRY: "USA",
    CURRENCY: "USD",
    PAY_TERM: "N30",
    SUPPLIER_GROUP: "A01",
    PHONE: "+1 555 010 2000",
    EMAIL: "sales@acme.com",
    DESCRIPTION: "Duplicate supplier record",
    STATUS: "Active",
  },
  {
    src_row: "8",
    SUPPLIER_NO: "1007",
    NAME: "",
    COUNTRY: "France",
    CURRENCY: "€",
    PAY_TERM: "NET 30",
    SUPPLIER_GROUP: "A01",
    PHONE: "+33 1 55 010 50",
    EMAIL: "contact@unknown.fr",
    DESCRIPTION: "Missing supplier name",
    STATUS: "Active",
  },
  {
    src_row: "9",
    SUPPLIER_NO: "1008",
    NAME: "DELTA  LOGISTICS",
    COUNTRY: "Netherlands",
    CURRENCY: "EURO",
    PAY_TERM: "30DAYS",
    SUPPLIER_GROUP: "D04",
    PHONE: "+31 20 555 010 60",
    EMAIL: "info@delta.nl",
    DESCRIPTION: "Logistics and distribution services across the Benelux region",
    STATUS: "Inactive",
  },
  {
    src_row: "10",
    SUPPLIER_NO: "1009",
    NAME: "Echo  Components  Inc",
    COUNTRY: "Canada",
    CURRENCY: "USD",
    PAY_TERM: "N90",
    SUPPLIER_GROUP: "E05",
    PHONE: "+1 (416) 555-010-70",
    EMAIL: "sales@echo.ca ",
    DESCRIPTION: "Components",
    STATUS: "PENDING",
  },
  {
    src_row: "11",
    SUPPLIER_NO: "1010",
    NAME: "Foxtrot  Systems",
    COUNTRY: "USA",
    CURRENCY: "USD",
    PAY_TERM: "2/10 NET 30",
    SUPPLIER_GROUP: "Z99",
    PHONE: "+1 (555) 010-2080",
    EMAIL: "ap@foxtrot.com",
    DESCRIPTION: "Systems integrator for distribution and warehouse automation",
    STATUS: "Active",
  },
];

export const conversionTables: ConversionTable[] = [
  {
    id: "countries",
    name: "Country codes",
    file: "CCCSET · C1CSCD",
    keyLabel: "Source value",
    valueLabel: "M3 code",
    updated: "metadata snapshot 16.0.0",
    source: {
      kind: "table",
      label: "CCCSET · Country",
      table: "CCCSET",
      field: "C1CSCD",
      program: "CRS045",
      confidence: "metadata",
      note: "Country master. Aliases come from the curated code table; values resolve against CCCSET.",
    },
    scope: "shared",
    aliasSource: "templates/code_tables.json · country aliases",
    rows: [
      { key: "USA", value: "US" },
      { key: "U.S.", value: "US" },
      { key: "UNITED STATES", value: "US" },
      { key: "US", value: "US" },
      { key: "SWEDEN", value: "SE" },
      { key: "SVERIGE", value: "SE" },
      { key: "SE", value: "SE" },
      { key: "GERMANY", value: "DE" },
      { key: "DEUTSCHLAND", value: "DE" },
      { key: "DE", value: "DE" },
      { key: "FRANCE", value: "FR" },
      { key: "FR", value: "FR" },
      { key: "NETHERLANDS", value: "NL" },
      { key: "HOLLAND", value: "NL" },
      { key: "NL", value: "NL" },
      { key: "CANADA", value: "CA" },
      { key: "CA", value: "CA" },
    ],
  },
  {
    id: "payment-terms",
    name: "Payment terms",
    file: "CQLICP · C2TEPY",
    keyLabel: "Source value",
    valueLabel: "M3 code",
    updated: "metadata snapshot 16.0.0",
    source: {
      kind: "table",
      label: "CQLICP · Payment terms detail",
      table: "CQLICP",
      field: "C2TEPY",
      program: "CRS075",
      confidence: "metadata",
      note: "The code is three characters. “Net 30” is the description, not the code; keep it in the description column.",
    },
    scope: "shared",
    aliasSource: "templates/code_tables.json · payment aliases",
    rows: [
      { key: "N30", value: "N30", note: "Net 30 days" },
      { key: "NET 30", value: "N30", note: "Net 30 days" },
      { key: "30 DAYS", value: "N30", note: "Net 30 days" },
      { key: "30DAYS", value: "N30", note: "Net 30 days" },
      { key: "N60", value: "N60", note: "Net 60 days" },
      { key: "N 60", value: "N60", note: "Net 60 days" },
      { key: "NET60", value: "N60", note: "Net 60 days" },
      { key: "N90", value: "N90", note: "Net 90 days" },
      { key: "N15", value: "N15", note: "Net 15 days" },
    ],
  },
  {
    id: "supplier-groups",
    name: "Supplier groups",
    file: "CSYTAB 150 · CTSTKY",
    keyLabel: "Source value",
    valueLabel: "M3 code",
    updated: "candidate reference",
    source: {
      kind: "csytab",
      label: "CSYTAB · Supplier group",
      table: "CSYTAB",
      constant: "150",
      field: "CTSTKY",
      program: "CRS150",
      confidence: "candidate",
      note: "The workbook points to CRS150. Confirm that STCO 150 is the actual code table in this tenant. IISUCL allows 3 characters.",
    },
    scope: "project",
    aliasSource: "Draft supplier-group aliases · confirm against CRS150",
    rows: [
      { key: "A01", value: "NAT01", note: "National accounts · 5 characters" },
      { key: "A1", value: "NAT01", note: "National accounts · 5 characters" },
      { key: "GROUP A01", value: "NAT01", note: "National accounts · 5 characters" },
      { key: "B02", value: "NAT02", note: "Regional accounts · 5 characters" },
      { key: "B2", value: "NAT02", note: "Regional accounts · 5 characters" },
      { key: "C03", value: "NAT03", note: "Key accounts · 5 characters" },
      { key: "D04", value: "NAT04", note: "Distribution · 5 characters" },
      { key: "E05", value: "NAT05", note: "Export · 5 characters" },
    ],
  },
  {
    id: "currencies",
    name: "Currency codes",
    file: "CSYTAB 055 · CTSTKY",
    keyLabel: "Source value",
    valueLabel: "M3 code",
    updated: "candidate reference",
    source: {
      kind: "csytab",
      label: "CSYTAB · Currency",
      table: "CSYTAB",
      constant: "055",
      field: "CTSTKY",
      program: "CRS055",
      confidence: "candidate",
      note: "Currency codes are a code table; exchange rates live in CCURRA. Confirm STCO 055 in this tenant.",
    },
    scope: "shared",
    aliasSource: "templates/code_tables.json · currency aliases",
    rows: [
      { key: "$", value: "USD" },
      { key: "US$", value: "USD" },
      { key: "USD", value: "USD" },
      { key: "€", value: "EUR" },
      { key: "EURO", value: "EUR" },
      { key: "EUR", value: "EUR" },
      { key: "SEK", value: "SEK" },
      { key: "KR", value: "SEK" },
      { key: "GBP", value: "GBP" },
      { key: "£", value: "GBP" },
    ],
  },
  {
    id: "status",
    name: "Supplier status",
    file: "supplier-status.csv",
    keyLabel: "Source value",
    valueLabel: "M3 code",
    updated: "custom table",
    source: {
      kind: "csv",
      label: "Custom CSV · supplier-status.csv",
      confidence: "custom",
      note: "MCO-060 evidences 10 (preliminary) and 20 (active). 90 is not evidenced here; confirm it with the tenant before using this table.",
    },
    scope: "project",
    aliasSource: "Supplier status CSV · not M3 reference data",
    rows: [
      { key: "ACTIVE", value: "20", note: "Active · evidenced" },
      { key: "A", value: "20", note: "Active · evidenced" },
      { key: "INACTIVE", value: "90", note: "Inactive · confirm code" },
      { key: "I", value: "90", note: "Inactive · confirm code" },
      { key: "PENDING", value: "10", note: "Preliminary · evidenced" },
      { key: "P", value: "10", note: "Preliminary · evidenced" },
    ],
  },
];

export const DEFAULT_TABLE: Record<string, string> = {
  COUNTRY: "countries",
  CURRENCY: "currencies",
  PAY_TERM: "payment-terms",
  SUPPLIER_GROUP: "supplier-groups",
  STATUS: "status",
};

export const initialPlan: Step[] = [
  { id: "s01", kind: "trim", label: "Trim supplier number", column: "SUPPLIER_NO", params: { mode: "both" }, enabled: true },
  { id: "s02", kind: "trim", label: "Collapse name spacing", column: "NAME", params: { mode: "both", collapse: true }, enabled: true },
  { id: "s03", kind: "case", label: "Proper case name", column: "NAME", params: { case: "title", preserve: PRESERVE }, enabled: true },
  { id: "s04", kind: "replace", label: "Remove trailing punctuation", column: "NAME", params: { find: ".", replace: "", wholeCell: false }, enabled: true },
  { id: "s05", kind: "lookup", label: "Map country codes", column: "COUNTRY", params: { tableId: "countries", fallback: "keep" }, enabled: true },
  { id: "s06", kind: "lookup", label: "Convert payment terms", column: "PAY_TERM", params: { tableId: "payment-terms", fallback: "keep" }, enabled: true },
  { id: "s07", kind: "lookup", label: "Convert supplier groups", column: "SUPPLIER_GROUP", params: { tableId: "supplier-groups", fallback: "keep" }, enabled: true },
  { id: "s08", kind: "pattern", label: "Standardize phone pattern", column: "PHONE", params: { format: "e164" }, enabled: true },
  { id: "s09", kind: "truncate", label: "Truncate description", column: "DESCRIPTION", params: { length: 40 }, enabled: true },
  { id: "s10", kind: "dedupe", label: "Drop duplicate suppliers", column: "SUPPLIER_NO", params: { keep: "first" }, enabled: true },
];

export const targetRuns: TargetRun[] = [
  {
    id: "crs610",
    order: "01",
    program: "CRS610",
    name: "Customer",
    source: "customers_raw.xlsx",
    rows: 2450,
    columns: 12,
    status: "validated",
    findings: 6,
    changes: 214,
    dependencies: [],
    checks: [
      { label: "Country codes resolve", status: "pass", detail: "2,450 / 2,450 values mapped to CCCSET" },
      { label: "Customer group mapped", status: "warn", detail: "3 values use the draft CSYTAB 145 table" },
    ],
    note: "Independent master data. Can run before or after the supplier target.",
  },
  {
    id: "crs620",
    order: "02",
    program: "CRS620",
    name: "Supplier",
    source: "suppliers_raw.xlsx",
    rows: 11,
    columns: 10,
    status: "in-progress",
    findings: 11,
    changes: 53,
    current: true,
    dependencies: [],
    checks: [
      { label: "Payment terms covered", status: "warn", detail: "10 / 11 values; 2/10 NET 30 has no mapping" },
      { label: "Supplier group length", status: "fail", detail: "NAT01–NAT05 exceed IISUCL (3 characters)" },
      { label: "Duplicate supplier keys", status: "warn", detail: "1 duplicate will be removed before load" },
    ],
    note: "Current sample plan. Approval is blocked by the group-length failure.",
  },
  {
    id: "mms200-basic",
    order: "03",
    program: "MMS200",
    name: "Item master",
    source: "items_raw.xlsx",
    rows: 8420,
    columns: 18,
    status: "approved",
    findings: 4,
    changes: 1200,
    dependencies: [],
    checks: [
      { label: "Item group codes", status: "pass", detail: "8,420 / 8,420 values mapped" },
      { label: "Unit of measure codes", status: "pass", detail: "8,420 / 8,420 values mapped" },
    ],
    note: "Approved run. Source hash and metadata snapshot are recorded.",
  },
  {
    id: "mms200-whs",
    order: "04",
    program: "MMS200",
    name: "Item warehouse",
    source: "item_warehouse.xlsx",
    rows: 9100,
    columns: 6,
    status: "blocked",
    findings: 3,
    changes: 0,
    dependencies: ["mms200-basic"],
    checks: [
      { label: "Every item exists in Item master", status: "fail", detail: "18 item numbers are missing from the approved item run" },
      { label: "Warehouse codes resolve", status: "pass", detail: "9,100 / 9,100 values mapped to MITWHL" },
    ],
    note: "Blocked by the item-key cross-check. Fix the 18 missing items before approval.",
  },
  {
    id: "mms200-fac",
    order: "05",
    program: "MMS200",
    name: "Item facility",
    source: "item_facility.xlsx",
    rows: 7800,
    columns: 6,
    status: "not-started",
    findings: 0,
    changes: 0,
    dependencies: ["mms200-basic", "mms200-whs"],
    checks: [
      { label: "Facility codes resolve", status: "warn", detail: "2 facility codes are not in the cached CRS008 snapshot" },
    ],
    note: "Waiting on the warehouse run.",
  },
  {
    id: "pds001",
    order: "06",
    program: "PDS001",
    name: "Product structure",
    source: "product_structures.xlsx",
    rows: 320,
    columns: 8,
    status: "not-started",
    findings: 0,
    changes: 0,
    dependencies: ["mms200-basic", "mms200-fac"],
    checks: [
      { label: "Components exist in Item master", status: "not-run", detail: "Run after the item and facility targets" },
    ],
    note: "Last in the suggested load order.",
  },
];

export type ActionMeta = {
  kind: StepKind;
  name: string;
  group: "Clean" | "Convert" | "Shape";
  description: string;
  defaultColumn: string;
  defaultLabel: string;
  params: StepParams;
};

export const ACTIONS: ActionMeta[] = [
  {
    kind: "trim",
    name: "Trim whitespace",
    group: "Clean",
    description: "Remove leading/trailing spaces; optionally collapse inner runs.",
    defaultColumn: "NAME",
    defaultLabel: "Trim whitespace",
    params: { mode: "both", collapse: true },
  },
  {
    kind: "case",
    name: "Change case",
    group: "Clean",
    description: "UPPER, lower, or Proper Case while keeping known abbreviations.",
    defaultColumn: "NAME",
    defaultLabel: "Proper case",
    params: { case: "title", preserve: PRESERVE },
  },
  {
    kind: "replace",
    name: "Remove characters",
    group: "Clean",
    description: "Delete or replace a substring, with optional whole-cell matching.",
    defaultColumn: "NAME",
    defaultLabel: "Remove characters",
    params: { find: ".", replace: "", wholeCell: false },
  },
  {
    kind: "truncate",
    name: "Truncate",
    group: "Clean",
    description: "Cap the value at the M3 field length.",
    defaultColumn: "DESCRIPTION",
    defaultLabel: "Truncate",
    params: { length: 40 },
  },
  {
    kind: "lookup",
    name: "Conversion table",
    group: "Convert",
    description: "Map source values to M3 codes using a reusable lookup table.",
    defaultColumn: "COUNTRY",
    defaultLabel: "Map values",
    params: { tableId: "countries", fallback: "keep" },
  },
  {
    kind: "pattern",
    name: "Identify patterns",
    group: "Convert",
    description: "Group values by shape and normalize them to one chosen pattern.",
    defaultColumn: "PHONE",
    defaultLabel: "Standardize pattern",
    params: { format: "e164" },
  },
  {
    kind: "fill",
    name: "Fill blanks",
    group: "Shape",
    description: "Replace empty cells with a default value.",
    defaultColumn: "NAME",
    defaultLabel: "Fill blanks",
    params: { value: "UNKNOWN" },
  },
  {
    kind: "dedupe",
    name: "Deduplicate",
    group: "Shape",
    description: "Keep the first or last row for a key column.",
    defaultColumn: "SUPPLIER_NO",
    defaultLabel: "Deduplicate",
    params: { keep: "first" },
  },
];

export function normalizeKey(value: string): string {
  return value.trim().toUpperCase().replace(/\s+/g, " ");
}

export function lookupValue(table: ConversionTable, value: string): string | undefined {
  const key = normalizeKey(value);
  const hit = table.rows.find((row) => normalizeKey(row.key) === key);
  return hit?.value;
}

function smartTitle(value: string, preserve: string[]): string {
  return value.replace(/\S+/g, (word) => {
    const bare = word.toUpperCase().replace(/[^A-Z0-9]/g, "");
    if (preserve.includes(bare)) return word.toUpperCase();
    const lower = word.toLocaleLowerCase();
    const first = lower.search(/\p{L}/u);
    if (first < 0) return lower;
    return lower.slice(0, first) + lower.charAt(first).toLocaleUpperCase() + lower.slice(first + 1);
  });
}

function phoneE164(value: string): string {
  const trimmed = value.trim();
  if (!trimmed) return "";
  const plus = trimmed.startsWith("+");
  const digits = trimmed.replace(/\D/g, "");
  if (!digits) return trimmed;
  if (plus) return `+${digits}`;
  if (digits.length === 10) return `+1${digits}`;
  return `+${digits}`;
}

function phoneShape(value: string): string {
  return value.trim().replace(/\d/g, "9").replace(/[a-zA-Z]/g, "A");
}

export function applyValue(step: Step, value: string, tables: ConversionTable[]): string {
  switch (step.kind) {
    case "trim": {
      let next = value;
      if (step.params.mode !== "trailing") next = next.trimStart();
      if (step.params.mode !== "leading") next = next.trimEnd();
      if (step.params.collapse) next = next.replace(/\s+/g, " ");
      return next;
    }
    case "case": {
      if (step.params.case === "upper") return value.toLocaleUpperCase();
      if (step.params.case === "lower") return value.toLocaleLowerCase();
      if (step.params.case === "title") return smartTitle(value, step.params.preserve ?? PRESERVE);
      return value;
    }
    case "replace": {
      const find = step.params.find ?? "";
      if (!find) return value;
      if (step.params.wholeCell) return value === find ? step.params.replace ?? "" : value;
      return value.split(find).join(step.params.replace ?? "");
    }
    case "truncate": {
      const limit = step.params.length ?? 40;
      return value.slice(0, limit);
    }
    case "lookup": {
      const table = tables.find((entry) => entry.id === step.params.tableId);
      if (!table) return value;
      const hit = lookupValue(table, value);
      if (hit !== undefined) return hit;
      return step.params.fallback === "blank" ? "" : value;
    }
    case "pattern": {
      if (step.params.format === "digits") return value.replace(/\D/g, "");
      return phoneE164(value);
    }
    case "fill":
      return value.trim() === "" ? step.params.value ?? "" : value;
    case "dedupe":
      return value;
    default:
      return value;
  }
}

function applyStep(
  rows: Row[],
  step: Step,
  tables: ConversionTable[],
): { rows: Row[]; changes: Change[]; removed: Row[]; unmapped: string[] } {
  if (step.kind === "dedupe") {
    const kept: Row[] = [];
    const removed: Row[] = [];
    if (step.params.keep === "last") {
      const last = new Map<string, number>();
      rows.forEach((row, index) => last.set(normalizeKey(row[step.column] ?? ""), index));
      rows.forEach((row, index) => {
        if (last.get(normalizeKey(row[step.column] ?? "")) === index) kept.push(row);
        else removed.push(row);
      });
    } else {
      const seen = new Set<string>();
      for (const row of rows) {
        const key = normalizeKey(row[step.column] ?? "");
        if (seen.has(key)) removed.push(row);
        else {
          seen.add(key);
          kept.push(row);
        }
      }
    }
    return { rows: kept, changes: [], removed, unmapped: [] };
  }

  const changes: Change[] = [];
  const unmapped = new Set<string>();
  const table = step.kind === "lookup"
    ? tables.find((entry) => entry.id === step.params.tableId)
    : undefined;

  const next = rows.map((row) => {
    const before = row[step.column] ?? "";
    if (table && before.trim() && lookupValue(table, before) === undefined) {
      unmapped.add(before);
    }
    const after = applyValue(step, before, tables);
    if (after === before) return row;
    changes.push({ src_row: row.src_row, column: step.column, before, after });
    return { ...row, [step.column]: after };
  });

  return { rows: next, changes, removed: [], unmapped: [...unmapped] };
}

export function runPlan(rows: Row[], steps: Step[], tables: ConversionTable[]): PlanRun {
  let current = rows.map((row) => ({ ...row }));
  const results: Record<string, StepResult> = {};
  let totalChanges = 0;
  let totalRemoved = 0;

  for (const step of steps) {
    const beforeRows = current.map((row) => ({ ...row }));
    if (!step.enabled) {
      results[step.id] = {
        stepId: step.id,
        changed: 0,
        removed: 0,
        removedRows: [],
        changes: [],
        unmapped: [],
        beforeRows,
        afterRows: beforeRows.map((row) => ({ ...row })),
      };
      continue;
    }
    const outcome = applyStep(current, step, tables);
    const changed = step.kind === "dedupe" ? 0 : outcome.changes.length;
    results[step.id] = {
      stepId: step.id,
      changed,
      removed: outcome.removed.length,
      removedRows: outcome.removed,
      changes: outcome.changes,
      unmapped: outcome.unmapped,
      beforeRows,
      afterRows: outcome.rows.map((row) => ({ ...row })),
    };
    totalChanges += changed;
    totalRemoved += outcome.removed.length;
    current = outcome.rows;
  }

  return { rows: current, results, totalChanges, totalRemoved };
}

export function coverage(rows: Row[], column: string, table: ConversionTable) {
  const values = [...new Set(rows.map((row) => (row[column] ?? "").trim()).filter(Boolean))];
  const unmapped = values.filter((value) => lookupValue(table, value) === undefined);
  const mapped = values.length - unmapped.length;
  return {
    total: values.length,
    mapped,
    unmapped,
    percent: values.length === 0 ? 100 : Math.round((mapped / values.length) * 100),
  };
}

export function overLengthValues(table: ConversionTable, column: string, rows: Row[]): string[] {
  const definition = columns.find((entry) => entry.key === column);
  const limit = definition?.maxLength;
  if (!limit) return [];
  const mapped = rows
    .map((row) => lookupValue(table, row[column] ?? ""))
    .filter((value): value is string => value !== undefined);
  return [...new Set(mapped)].filter((value) => value.length > limit);
}

export function displayValue(value: string): string {
  if (value === "") return "—";
  const leading = value.length - value.trimStart().length;
  const trailing = value.length - value.trimEnd().length;
  if (leading === 0 && trailing === 0) return value;
  return `${"·".repeat(leading)}${value.trim()}${"·".repeat(trailing)}`;
}

export function referenceKindLabel(kind: ReferenceKind): string {
  const labels: Record<ReferenceKind, string> = {
    csytab: "CSYTAB",
    csypar: "CSYPAR",
    table: "M3 table",
    mi: "MI API",
    curated: "Curated table",
    csv: "Custom CSV",
  };
  return labels[kind];
}

export function columnStats(rows: Row[], column: string) {
  const values = rows.map((row) => row[column] ?? "");
  const populated = values.filter((value) => value.trim() !== "");
  return {
    distinct: new Set(populated.map(normalizeKey)).size,
    blanks: values.length - populated.length,
    maxLength: Math.max(0, ...values.map((value) => value.length)),
  };
}

export function buildFindings(rows: Row[], plan: Step[]): Finding[] {
  const stepFor = (kind: StepKind, column: string) =>
    plan.find((step) => step.kind === kind && step.column === column)?.id;

  const distinct = (column: string) =>
    [...new Set(rows.map((row) => (row[column] ?? "").trim()).filter(Boolean))];

  const supplierKeys = rows.map((row) => normalizeKey(row.SUPPLIER_NO ?? ""));
  const duplicateRows = supplierKeys.length - new Set(supplierKeys).size;
  const blankNames = rows.filter((row) => !(row.NAME ?? "").trim()).length;
  const whitespaceCells = rows.reduce((total, row) => {
    return total + columns.filter((column) => {
      const value = row[column.key] ?? "";
      return value !== value.trim() || /\s{2,}/.test(value);
    }).length;
  }, 0);
  const nameCases = rows.filter((row) => {
    const value = (row.NAME ?? "").trim();
    return value !== "" && smartTitle(value, PRESERVE) !== value;
  }).length;

  const countries = distinct("COUNTRY");
  const countryTable = conversionTables.find((table) => table.id === "countries")!;
  const countryCodes = new Set(countries.map((value) => lookupValue(countryTable, value)).filter(Boolean));

  const payTerms = distinct("PAY_TERM");
  const payTable = conversionTables.find((table) => table.id === "payment-terms")!;
  const payUnmapped = payTerms.filter((value) => lookupValue(payTable, value) === undefined);

  const groups = distinct("SUPPLIER_GROUP");
  const groupTable = conversionTables.find((table) => table.id === "supplier-groups")!;
  const groupUnmapped = groups.filter((value) => lookupValue(groupTable, value) === undefined);
  const groupTargets = [...new Set(groups.map((value) => lookupValue(groupTable, value)).filter(Boolean))] as string[];
  const groupOverLength = groupTargets.filter((value) => value.length > 3);

  const phoneShapes = new Set(rows.map((row) => phoneShape(row.PHONE ?? "")).filter(Boolean)).size;
  const longDescriptions = rows.filter((row) => (row.DESCRIPTION ?? "").length > 40).length;
  const statuses = distinct("STATUS");

  const findings: Finding[] = [
    {
      id: "duplicates",
      title: "Duplicate supplier keys",
      detail: `${duplicateRows} extra row${duplicateRows === 1 ? "" : "s"} share a supplier number after trimming.`,
      count: duplicateRows,
      severity: "high",
      column: "SUPPLIER_NO",
      suggested: "Deduplicate on SUPPLIER_NO",
      suggestedKind: "dedupe",
      stepId: stepFor("dedupe", "SUPPLIER_NO"),
    },
    {
      id: "blank-name",
      title: "Missing supplier name",
      detail: `${blankNames} row has no supplier name; the target field is mandatory.`,
      count: blankNames,
      severity: "high",
      column: "NAME",
      suggested: "Fill or reject blank names",
      suggestedKind: "fill",
      stepId: stepFor("fill", "NAME"),
    },
    {
      id: "pay-unmapped",
      title: "Payment term not covered",
      detail: `${payUnmapped.join(", ")} ${payUnmapped.length === 1 ? "has" : "have"} no entry in the payment-terms table.`,
      count: payUnmapped.length,
      severity: "high",
      column: "PAY_TERM",
      suggested: "Add the missing payment-term mapping",
      suggestedKind: "lookup",
      stepId: stepFor("lookup", "PAY_TERM"),
    },
    {
      id: "group-unmapped",
      title: "Supplier group not covered",
      detail: `${groupUnmapped.join(", ")} ${groupUnmapped.length === 1 ? "has" : "have"} no entry in the supplier-groups table.`,
      count: groupUnmapped.length,
      severity: "high",
      column: "SUPPLIER_GROUP",
      suggested: "Add the missing supplier-group mapping",
      suggestedKind: "lookup",
      stepId: stepFor("lookup", "SUPPLIER_GROUP"),
    },
    {
      id: "group-length",
      title: "Group codes exceed target length",
      detail: `IISUCL allows 3 characters; ${groupOverLength.join(", ")} are 5. Choose shorter codes or map to a longer custom field.`,
      count: groupOverLength.length,
      severity: "high",
      column: "SUPPLIER_GROUP",
      suggested: "Choose 3-character supplier-group codes",
      suggestedKind: "lookup",
      stepId: stepFor("lookup", "SUPPLIER_GROUP"),
    },
    {
      id: "whitespace",
      title: "Whitespace inconsistencies",
      detail: `${whitespaceCells} cells have leading, trailing, or repeated spaces.`,
      count: whitespaceCells,
      severity: "medium",
      column: "NAME",
      suggested: "Trim and collapse whitespace",
      suggestedKind: "trim",
      stepId: stepFor("trim", "NAME") ?? stepFor("trim", "SUPPLIER_NO"),
    },
    {
      id: "name-case",
      title: "Name case drift",
      detail: `${nameCases} supplier names are not in proper case.`,
      count: nameCases,
      severity: "medium",
      column: "NAME",
      suggested: "Proper-case names",
      suggestedKind: "case",
      stepId: stepFor("case", "NAME"),
    },
    {
      id: "country-aliases",
      title: "Country aliases",
      detail: `${countries.length} spellings collapse to ${countryCodes.size} M3 country codes.`,
      count: countries.length,
      severity: "medium",
      column: "COUNTRY",
      suggested: "Map country spellings to codes",
      suggestedKind: "lookup",
      stepId: stepFor("lookup", "COUNTRY"),
    },
    {
      id: "phone-patterns",
      title: "Phone number shapes",
      detail: `${phoneShapes} distinct formats appear in the phone column.`,
      count: phoneShapes,
      severity: "medium",
      column: "PHONE",
      suggested: "Normalize phone formats",
      suggestedKind: "pattern",
      stepId: stepFor("pattern", "PHONE"),
    },
    {
      id: "long-description",
      title: "Description over length",
      detail: `${longDescriptions} descriptions exceed the 40-character target length.`,
      count: longDescriptions,
      severity: "medium",
      column: "DESCRIPTION",
      suggested: "Truncate to 40 characters",
      suggestedKind: "truncate",
      stepId: stepFor("truncate", "DESCRIPTION"),
    },
    {
      id: "status-variants",
      title: "Status variants",
      detail: `${statuses.length} status spellings need one M3 status code.`,
      count: statuses.length,
      severity: "low",
      column: "STATUS",
      suggested: "Map status values",
      suggestedKind: "lookup",
      stepId: stepFor("lookup", "STATUS"),
    },
  ];

  const rank = { high: 0, medium: 1, low: 2 };
  return findings.sort((a, b) => rank[a.severity] - rank[b.severity]);
}

export function stepSummary(step: Step, tables: ConversionTable[]): string {
  switch (step.kind) {
    case "trim": {
      const where = step.params.mode === "leading" ? "leading" : step.params.mode === "trailing" ? "trailing" : "both ends";
      return step.params.collapse ? `${where} · collapse spaces` : where;
    }
    case "case":
      return step.params.case === "title" ? "Proper Case" : step.params.case === "upper" ? "UPPER" : "lower";
    case "replace":
      return step.params.find ? `remove "${step.params.find}"` : "nothing to remove";
    case "truncate":
      return `max ${step.params.length ?? 40} chars`;
    case "lookup": {
      const table = tables.find((entry) => entry.id === step.params.tableId);
      return table ? table.name : "No table selected";
    }
    case "pattern":
      return step.params.format === "digits" ? "digits only" : "E.164 phone";
    case "dedupe":
      return `keep ${step.params.keep ?? "first"} · ${step.column}`;
    case "fill":
      return `blank → "${step.params.value ?? ""}"`;
    default:
      return "";
  }
}

export function kindLabel(kind: StepKind): string {
  const labels: Record<StepKind, string> = {
    trim: "Whitespace",
    case: "Letter case",
    replace: "Find and replace",
    truncate: "Truncate",
    lookup: "Conversion table",
    pattern: "Pattern",
    fill: "Fill blanks",
    dedupe: "Deduplicate",
  };
  return labels[kind];
}

export function tableColumn(tableId: string): string {
  if (tableId === "payment-terms") return "PAY_TERM";
  if (tableId === "supplier-groups") return "SUPPLIER_GROUP";
  if (tableId === "currencies") return "CURRENCY";
  if (tableId === "status") return "STATUS";
  return "COUNTRY";
}
