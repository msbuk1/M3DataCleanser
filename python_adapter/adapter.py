"""PROTOTYPE: narrow Python adapter for the Tauri vertical slice.

Protocol: one UTF-8 JSON request per stdin line, one UTF-8 JSON response per
stdout line. Diagnostics go to stderr. This is intentionally small: it proves
the Rust <-> Python seam, not the final cleansing engine.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import pandas as pd


def unique_columns(columns: list[str]) -> list[str]:
    seen: dict[str, int] = {}
    out: list[str] = []
    for column in columns:
        name = (column or "UNNAMED").strip().upper() or "UNNAMED"
        if name in seen:
            seen[name] += 1
            out.append(f"{name}__{seen[name]}")
        else:
            seen[name] = 0
            out.append(name)
    return out


def read_table(path: str, output_path: str) -> dict:
    source = Path(path)
    if not source.is_file():
        raise FileNotFoundError(f"CSV not found: {source}")
    if source.suffix.lower() != ".csv":
        raise ValueError("This vertical slice accepts CSV files only")

    frame = pd.read_csv(source, dtype=str, keep_default_na=False)
    frame.columns = unique_columns([str(column) for column in frame.columns])
    for column in frame.columns:
        frame[column] = frame[column].astype(str).str.strip()

    frame = frame.loc[:, ~(frame == "").all(axis=0)]
    frame = frame.loc[~(frame == "").all(axis=1)].copy()
    frame.insert(0, "src_row", range(len(frame)))

    destination = Path(output_path)
    destination.parent.mkdir(parents=True, exist_ok=True)
    frame.to_parquet(destination, index=False, engine="pyarrow")
    return {
        "table_path": str(destination),
        "row_count": len(frame),
        "columns": list(frame.columns),
    }


def handle(request: dict) -> dict:
    request_id = str(request.get("id", ""))
    try:
        operation = request.get("op")
        if operation != "read_table":
            raise ValueError(f"unsupported operation: {operation}")
        result = read_table(str(request["path"]), str(request["output_path"]))
        return {"id": request_id, "ok": True, "result": result}
    except Exception as error:
        return {"id": request_id, "ok": False, "error": str(error)}


def main() -> None:
    sys.stdin.reconfigure(encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    for line in sys.stdin:
        if not line.strip():
            continue
        try:
            request = json.loads(line)
        except json.JSONDecodeError as error:
            response = {"id": "", "ok": False, "error": f"invalid JSON: {error}"}
        else:
            response = handle(request)
        print(json.dumps(response, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    main()
