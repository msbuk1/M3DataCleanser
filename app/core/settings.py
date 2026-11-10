"""Local settings: one way in, one way out.

Reads the environment for per-run overrides, then the local file, then defaults.
Writes only the file. Recent files are owned here too, so the window never has
to know the rules.

``.settings.json`` lives at the repo root, is gitignored, and holds the AI key
in plain text — keep it local.
"""
from __future__ import annotations

import json
import os
import pathlib
from typing import Mapping

DEFAULTS = {
    "M3_AI_BASE_URL": "https://token-plan-ams.xiaomimimo.com/v1",
    "M3_AI_MODEL": "mimo-v2.6-pro",
    "M3_AI_API_KEY": "",
    "theme": "system",
    "recent_files": [],
}

MAX_RECENT = 10


def _default_path() -> pathlib.Path:
    # repo root = parents[2] of this file (app/core/settings.py -> Data_Cleanser)
    return pathlib.Path(__file__).resolve().parents[2] / ".settings.json"


class Config:
    """File-backed settings with environment overrides."""

    def __init__(self, path: pathlib.Path | str | None = None, environ: Mapping | None = None):
        self.path = pathlib.Path(path) if path is not None else _default_path()
        self._environ = os.environ if environ is None else environ

    def _file(self) -> dict:
        try:
            if self.path.exists():
                data = json.loads(self.path.read_text(encoding="utf-8"))
                return data if isinstance(data, dict) else {}
        except Exception:
            pass
        return {}

    def get(self, key: str, default=None):
        env_value = self._environ.get(key)
        if env_value:
            return env_value
        file_value = self._file().get(key)
        if file_value not in (None, ""):
            return file_value
        return DEFAULTS.get(key, default)

    def update(self, values: Mapping) -> dict:
        """Merge values into the file. An empty key never erases a saved one."""
        current = self._file()
        merged = dict(current)
        merged.update(values)
        if not merged.get("M3_AI_API_KEY"):
            merged["M3_AI_API_KEY"] = current.get("M3_AI_API_KEY", "")
        merged["recent_files"] = [
            p for p in (merged.get("recent_files") or []) if isinstance(p, str)
        ][:MAX_RECENT]
        self.path.write_text(json.dumps(merged, indent=2), encoding="utf-8")
        return merged

    def recent_files(self) -> list[str]:
        """Newest first, at most MAX_RECENT, only paths that still exist."""
        return [p for p in self._raw_recent() if pathlib.Path(p).exists()][:MAX_RECENT]

    def push_recent(self, path: str) -> list[str]:
        recorded = [str(path)] + [p for p in self._raw_recent() if p != str(path)]
        self.update({"recent_files": recorded[:MAX_RECENT]})
        return self.recent_files()

    def _raw_recent(self) -> list[str]:
        values = self._file().get("recent_files") or []
        return [p for p in values if isinstance(p, str)]


# Default instance used by the app.
CONFIG = Config()
