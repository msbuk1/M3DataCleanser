"""Optional AI assist via OpenAI-compatible endpoint (default Xiaomi Mimo). Privacy-safe: sends only headers + few truncated samples, never full files."""
import os
import json
import httpx


def _cfg(key: str, default: str = "") -> str:
    v = os.getenv(key, "")
    if v:
        return v
    try:
        from app.core.settings import load as _load
        return str(_load().get(key, default) or default)
    except Exception:
        return default


def _endpoint() -> str:
    return _cfg("M3_AI_BASE_URL", "https://token-plan-ams.xiaomimimo.com/v1").rstrip("/") + "/chat/completions"


def _model() -> str:
    return _cfg("M3_AI_MODEL", "mimo-v2.6-pro")


BASE_URL = os.getenv("M3_AI_BASE_URL", "https://token-plan-ams.xiaomimimo.com/v1").rstrip("/")
ENDPOINT = f"{BASE_URL}/chat/completions"
DEFAULT_MODEL = os.getenv("M3_AI_MODEL", "mimo-v2.6-pro")


def _api_key() -> str:
    return os.getenv("M3_AI_API_KEY", "") or os.getenv("XIAOMI_API_KEY", "") or os.getenv("OPENROUTER_API_KEY", "")


def is_configured() -> bool:
    return bool(_api_key())


def _chat(system: str, user: str, model: str | None = None) -> str:
    key = _api_key()
    if not key:
        raise RuntimeError("Open Setup (⚙) and set AI key first.")
    headers = {
        "Authorization": f"Bearer {key}",
        "Content-Type": "application/json",
    }
    payload = {
        "model": model or _model(),
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ],
        "temperature": 0.1,
    }
    with httpx.Client(timeout=15) as c:
        r = c.post(_endpoint(), headers=headers, json=payload)
        r.raise_for_status()
        data = r.json()
        try:
            return data["choices"][0]["message"]["content"]
        except Exception:
            # some gateways return {output, data, result...} — surface raw for debugging
            return json.dumps(data)[:2000]


def suggest_mapping_ai(legacy_cols: list[str], m3_names: list[str], samples: dict) -> dict:
    """Return {legacy: M3 or ''}. Falls back to heuristic on failure."""
    sys = "You map legacy ERP headers to Infor M3 MI field names. Reply ONLY valid JSON object."
    usr = json.dumps({"legacy_columns": legacy_cols, "m3_fields": m3_names, "samples": samples})[:4000]
    try:
        out = _chat(sys, usr)
        # strip code fences
        out = out.replace("```json", "").replace("```", "").strip()
        m = json.loads(out[out.index("{"):out.rindex("}") + 1])
        return {k: (v if v in m3_names else "") for k, v in m.items()}
    except Exception as e:
        return {"_error": str(e)}


def suggest_recipe_ai(profile_rows: list[dict], samples: dict, top_values: dict | None = None) -> list[dict]:
    """Suggest cleansing recipe steps. Returns list of {op, column, params} using our 8 ops."""
    sys = (
        "You suggest data cleansing steps. Available ops: trim, change_case(case=upper|lower|title), "
        "find_replace(find,replace,regex,whole_cell,case_sensitive), normalize_number(output_type=int|decimal), normalize_date, "
        "map_codes(domain=country|currency|uom), fill_defaults(fill_value), drop_duplicates. "
        "Rules: look at top_values (distinct values + counts) before expanding abbreviations. "
        "CORP usually means Corporate in company names, COMM means Commercial — do NOT rewrite CORP->commercial. "
        "Only use find_replace when the same pattern appears consistently across rows; otherwise prefer trim/change_case. "
        "For find_replace always set whole_cell=true unless the user explicitly wants substring replace. "
        "Reply ONLY a JSON array of {op,column,params}."
    )
    usr = json.dumps({"profile": profile_rows[:20], "samples": samples, "top_values": top_values or {}})[:6000]
    try:
        out = _chat(sys, usr)
        out = out.replace("```json", "").replace("```", "").strip()
        arr = json.loads(out[out.index("["):out.rindex("]") + 1])
        valid = {"trim", "change_case", "find_replace", "normalize_number", "normalize_date", "map_codes", "fill_defaults", "drop_duplicates"}
        return [s for s in arr if s.get("op") in valid]
    except Exception as e:
        return [{"op": "error", "column": None, "params": {"message": str(e)}}]
