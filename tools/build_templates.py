"""Rebuild full M3 templates from the *.md API docs (all fields, not just mandatory)."""
import re, json, pathlib

ROOT = pathlib.Path(__file__).resolve().parents[1]
OUT = ROOT / "templates"
DOCS = ROOT / "docs"

# lowercase context params to skip (ION plumbing, not M3 fields)
SKIP = {"cono","divi","lanc","locale","timezone","maxrecs","dateformat",
        "excludeempty","righttrim","returncols","format","extendedresult","positionkey"}

def parse_md(path: pathlib.Path):
    lines = [l.strip() for l in path.read_text(encoding="utf-8").splitlines()]
    fields = []
    i = 0
    while i < len(lines):
        line = lines[i]
        # start of query block
        if line == "Query Parameters":
            i += 4  # skip Name/Type/Required/Description headers
            continue
        # stop at Headers / RESPONSES
        if line in ("Headers", "RESPONSES"):
            # skip to next REQUEST block or end (PDS001 has one block, others one)
            # break only if we've collected fields and hit Headers after context params
            # continue scanning in case of multiple transactions (not in these files)
            i += 1
            continue
        # field name line: e.g. "FACI required" or "CONO" or "WHLO required"
        m = re.match(r"^([A-Za-z0-9]+)(\s+required)?$", line)
        if m and i + 3 < len(lines):
            name = m.group(1)
            typ = lines[i+1].lower()
            req = lines[i+2]
            desc = lines[i+3]
            if typ in ("string", "number") and req in ("Yes", "No") and desc and desc not in ("Yes","No"):
                if name not in SKIP and name.upper() == name and re.match(r"^[A-Z0-9]+$", name):
                    required = (m.group(2) is not None) or (req == "Yes")
                    # length from trailing (N) in desc
                    lm = re.search(r"\((\d+)\)\s*$", desc)
                    flen = int(lm.group(1)) if lm else None
                    fields.append({
                        "name": name,
                        "desc": re.sub(r"\(\d+\)\s*$", "", desc).strip(),
                        "len": flen,
                        "type": typ,
                        "required": required,
                    })
                    i += 4
                    continue
        i += 1
    # de-dupe preserve order
    seen, uniq = set(), []
    for f in fields:
        if f["name"] not in seen:
            seen.add(f["name"])
            uniq.append(f)
    return uniq

JOBS = [
    ("MMS200MI — API Reference.md", "MMS200_Basic.json", "ItemBasic", "MMS200MI", "AddItmBasic", ["CONO","ITNO"]),
    ("MMS200MI — Item Facility.md", "MMS200_Fac.json", "ItemFacility", "MMS200MI", "AddItmFac", ["CONO","FACI","ITNO"]),
    ("MMS200MI — Item Warehouse.md", "MMS200_Whs.json", "ItemWarehouse", "MMS200MI", "AddItmWhs", ["CONO","FACI","WHLO","ITNO"]),
    ("CRS610MI — API Reference.md", "CRS610.json", "Customer", "CRS610MI", "Add", ["CONO","CUNO"]),
    ("CRS620MI — API Reference.md", "CRS620.json", "Supplier", "CRS620MI", "AddSupplier", ["CONO","SUNO"]),
    ("PDS001MI — API Reference.md", "PDS001_Header.json", "ProductStructureHead", "PDS001MI", "Add", ["CONO","FACI","PRNO"]),
]

codes = json.loads((OUT / "code_tables.json").read_text(encoding="utf-8"))

for src, dst, entity, mi, txn, keys in JOBS:
    flds = parse_md(DOCS / src)
    print(f"{src}: {len(flds)} fields, {sum(1 for f in flds if f['required'])} required")
    tpl_path = OUT / dst
    prev = json.loads(tpl_path.read_text(encoding="utf-8")) if tpl_path.exists() else {}
    tpl = {
        "entity": entity,
        "mi_program": mi,
        "transaction": txn,
        "keys": keys,
        "source_doc": src,
        "field_count": len(flds),
        "fields": flds,
    }
    # preserve app-specific extras that the doc parser cannot know about
    for k in ("autonumber", "legacy_map", "cross_checks", "note", "defaults_key", "order", "code_tables", "reads"):
        if k in prev:
            tpl[k] = prev[k]
    # re-add cross-checks / notes lost in first pass
    if entity == "ItemFacility":
        tpl.setdefault("cross_checks", ["parent_exists:MMS200_Basic.ITNO"])
    if entity == "ItemWarehouse":
        tpl.setdefault("cross_checks", ["parent_exists:MMS200_Fac.FACI+ITNO"])
    if entity == "Customer":
        tpl.setdefault("autonumber", True)
        tpl.setdefault("legacy_map", {"legacy_CUNO": "YREF", "ALCU": "YREF[:10]"})
    if entity == "ProductStructureHead":
        tpl.setdefault("cross_checks", ["parent_exists:MMS200_Basic.ITNO=PRNO"])
        tpl.setdefault("note", "Need AddMatl doc for component lines (MTNO, MFSEQ, QTY)")
    tpl_path.write_text(json.dumps(tpl, indent=2), encoding="utf-8")
    print(f"  wrote {dst}")

print("code_tables unchanged:", list(codes.keys()))
