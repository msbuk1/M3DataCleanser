"""Local settings (non-secret + optional key). Stored in Data_Cleanser/.settings.json (gitignored)."""
import json
import os
import pathlib

DEFAULTS = {
    "M3_AI_BASE_URL": "https://token-plan-ams.xiaomimimo.com/v1",
    "M3_AI_MODEL": "mimo-v2.6-pro",
    "M3_AI_API_KEY": "",
    "theme": "system",  # light | dark | system
    "recent_files": [],
}

def _path() -> pathlib.Path:
    # repo root = parents[2] of this file (app/core/settings.py -> Data_Cleanser)
    return pathlib.Path(__file__).resolve().parents[2] / ".settings.json"

def load() -> dict:
    cfg = dict(DEFAULTS)
    # env wins
    for k in DEFAULTS:
        if os.getenv(k):
            cfg[k] = os.getenv(k)
    try:
        p = _path()
        if p.exists():
            file_cfg = json.loads(p.read_text(encoding="utf-8"))
            for k in DEFAULTS:
                if k not in os.environ and file_cfg.get(k) not in (None, ""):
                    cfg[k] = file_cfg[k]
            if file_cfg.get("recent_files"):
                cfg["recent_files"] = file_cfg["recent_files"][:10]
    except Exception:
        pass
    return cfg

def save(cfg: dict) -> None:
    p = _path()
    # never write empty key over a saved one unless explicitly set
    prev = {}
    try:
        if p.exists():
            prev = json.loads(p.read_text(encoding="utf-8"))
    except Exception:
        prev = {}
    out = {k: cfg.get(k, prev.get(k, DEFAULTS[k])) for k in DEFAULTS}
    if not out.get("M3_AI_API_KEY"):
        out["M3_AI_API_KEY"] = prev.get("M3_AI_API_KEY", "")
    out["recent_files"] = cfg.get("recent_files", prev.get("recent_files", []))[:10]
    p.write_text(json.dumps(out, indent=2), encoding="utf-8")
    # also push to live env for this session
    for k, v in out.items():
        if v:
            os.environ[k] = str(v)
