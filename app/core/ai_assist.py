"""Optional AI assist via an OpenAI-compatible endpoint.

Privacy-safe: sends only headers and a few truncated samples, never full files.

Settings arrive as a value (``AiSettings``), built from ``Config`` for normal
runs or from the setup dialog's fields for a test. Nothing here reads globals.
"""
from __future__ import annotations

import json
import os
from dataclasses import dataclass

import httpx

from app.core.settings import CONFIG, Config

DEFAULT_BASE_URL = "https://token-plan-ams.xiaomimimo.com/v1"
DEFAULT_MODEL = "mimo-v2.6-pro"
KEY_ENV_FALLBACKS = ("XIAOMI_API_KEY", "OPENROUTER_API_KEY")


@dataclass(frozen=True)
class AiSettings:
    base_url: str
    model: str
    api_key: str

    @property
    def endpoint(self) -> str:
        return self.base_url.rstrip("/") + "/chat/completions"


def ai_settings(config: Config | None = None) -> AiSettings:
    cfg = config or CONFIG
    key = str(cfg.get("M3_AI_API_KEY", "") or "")
    if not key:
        for name in KEY_ENV_FALLBACKS:
            key = os.environ.get(name, "")
            if key:
                break
    return AiSettings(
        base_url=str(cfg.get("M3_AI_BASE_URL", DEFAULT_BASE_URL) or DEFAULT_BASE_URL),
        model=str(cfg.get("M3_AI_MODEL", DEFAULT_MODEL) or DEFAULT_MODEL),
        api_key=key,
    )


def is_configured(config: Config | None = None) -> bool:
    return bool(ai_settings(config).api_key)


def chat(system: str, user: str, settings: AiSettings | None = None) -> str:
    settings = settings or ai_settings()
    if not settings.api_key:
        raise RuntimeError("Open Setup (⚙) and set AI key first.")
    headers = {
        "Authorization": f"Bearer {settings.api_key}",
        "Content-Type": "application/json",
    }
    payload = {
        "model": settings.model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ],
        "temperature": 0.1,
    }
    with httpx.Client(timeout=15) as client:
        response = client.post(settings.endpoint, headers=headers, json=payload)
        response.raise_for_status()
        data = response.json()
    try:
        return data["choices"][0]["message"]["content"]
    except Exception:
        # some gateways return {output, data, result...} — surface raw for debugging
        return json.dumps(data)[:2000]


def test_connection(settings: AiSettings) -> str:
    """One call with the values as typed, before anything is saved."""
    return chat("Reply with one word: ok", "hello", settings)


def suggest_mapping_ai(legacy_cols: list[str], m3_names: list[str], samples: dict, config: Config | None = None) -> dict:
    """Return {legacy: M3 or ''}. Falls back to heuristic on failure."""
    settings = ai_settings(config)
    system = "You map legacy ERP headers to Infor M3 MI field names. Reply ONLY valid JSON object."
    user = json.dumps({"legacy_columns": legacy_cols, "m3_fields": m3_names, "samples": samples})[:4000]
    try:
        out = chat(system, user, settings)
        out = out.replace("```json", "").replace("```", "").strip()
        parsed = json.loads(out[out.index("{") : out.rindex("}") + 1])
        return {k: (v if v in m3_names else "") for k, v in parsed.items()}
    except Exception as e:
        return {"_error": str(e)}


def suggest_recipe_ai(
    profile_rows: list[dict], samples: dict, top_values: dict | None = None, config: Config | None = None
) -> list[dict]:
    """Suggest cleansing recipe steps. Returns list of {op, column, params} using our 8 ops."""
    settings = ai_settings(config)
    system = (
        "You suggest data cleansing steps. Available ops: trim, change_case(case=upper|lower|title), "
        "find_replace(find,replace,regex,whole_cell,case_sensitive), normalize_number(output_type=int|decimal), "
        "normalize_date, map_codes(domain=country|currency|uom), fill_defaults(fill_value), drop_duplicates. "
        "Rules: look at top_values (distinct values + counts) before expanding abbreviations. "
        "CORP usually means Corporate in company names, COMM means Commercial — do NOT rewrite CORP->commercial. "
        "Only use find_replace when the same pattern appears consistently across rows; otherwise prefer trim/change_case. "
        "For find_replace always set whole_cell=true unless the user explicitly wants substring replace. "
        "Reply ONLY a JSON array of {op,column,params}."
    )
    user = json.dumps({"profile": profile_rows[:20], "samples": samples, "top_values": top_values or {}})[:6000]
    try:
        out = chat(system, user, settings)
        out = out.replace("```json", "").replace("```", "").strip()
        parsed = json.loads(out[out.index("[") : out.rindex("]") + 1])
        valid = {
            "trim",
            "change_case",
            "find_replace",
            "normalize_number",
            "normalize_date",
            "map_codes",
            "fill_defaults",
            "drop_duplicates",
        }
        return [step for step in parsed if step.get("op") in valid]
    except Exception as e:
        return [{"op": "error", "column": None, "params": {"message": str(e)}}]
