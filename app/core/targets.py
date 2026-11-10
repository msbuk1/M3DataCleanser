"""The M3 target catalogue: one interface for template metadata and tenant codes.

A ``Target`` composes what used to be read from disk in five places: the field
specs, the required names, the per-target defaults, and the code tables that
apply to this target. ``Targets`` caches the directory for the session; call
``reload()`` after editing templates or code_tables.json.

Vocabulary lives in GLOSSARY.md: Target, Target catalogue.
"""
from __future__ import annotations

import json
import pathlib
from dataclasses import dataclass, field

from app.core.codes import Codes

TPL_DIR = pathlib.Path(__file__).resolve().parents[2] / "templates"
CODES_FILE = "code_tables.json"


@dataclass(frozen=True)
class Target:
    """One M3 MI target. Constructed through ``from_template``."""

    name: str
    entity: str = ""
    mi_program: str = ""
    transaction: str = ""
    keys: tuple[str, ...] = ()
    order: int = 999
    fields: dict[str, dict] = field(default_factory=dict)
    required: tuple[str, ...] = ()
    defaults: dict = field(default_factory=dict)
    code_columns: tuple[tuple[str, tuple[str, ...]], ...] = ()
    cross_checks: tuple[dict, ...] = ()
    codes: Codes = field(default_factory=Codes)

    @classmethod
    def from_template(cls, name: str, data: dict, tables: dict, codes: Codes | None = None) -> "Target":
        fields = {str(spec["name"]).upper(): spec for spec in data.get("fields", [])}
        defaults = tables.get(data.get("defaults_key") or "", {}) or {}
        code_columns = []
        for table in data.get("code_tables", []):
            allowed = tables.get(table)
            if isinstance(allowed, list):  # scalar keys like CONO are configuration, not lists
                code_columns.append((str(table).upper(), tuple(allowed)))
        return cls(
            name=name,
            entity=data.get("entity", ""),
            mi_program=data.get("mi_program", ""),
            transaction=data.get("transaction", ""),
            keys=tuple(data.get("keys", [])),
            order=int(data.get("order", 999)),
            fields=fields,
            required=tuple(n for n, spec in fields.items() if spec.get("required")),
            defaults=dict(defaults),
            code_columns=tuple(code_columns),
            cross_checks=tuple(data.get("cross_checks", [])),
            codes=codes or Codes.from_tables(tables),
        )


class Targets:
    """Catalogue over a templates directory, cached for the session."""

    def __init__(self, directory: pathlib.Path | str = TPL_DIR):
        self._directory = pathlib.Path(directory)
        self._targets: dict[str, Target] | None = None
        self._codes: Codes | None = None

    def reload(self) -> None:
        self._targets = None
        self._codes = None

    @property
    def codes(self) -> Codes:
        self._ensure()
        return self._codes

    def _ensure(self) -> dict[str, Target]:
        if self._targets is None:
            tables = self._read(self._directory / CODES_FILE)
            codes = Codes.from_tables(tables)
            targets: dict[str, Target] = {}
            for path in sorted(self._directory.glob("*.json")):
                if path.name == CODES_FILE:
                    continue
                data = self._read(path)
                if "fields" not in data:
                    continue
                targets[path.name] = Target.from_template(path.name, data, tables, codes=codes)
            self._targets = targets
            self._codes = codes
        return self._targets

    @staticmethod
    def _read(path: pathlib.Path) -> dict:
        return json.loads(path.read_text(encoding="utf-8"))

    def list(self) -> list[str]:
        """Target names in load order."""
        return [name for name, _ in sorted(self._ensure().items(), key=lambda kv: (kv[1].order, kv[0]))]

    def get(self, name: str) -> Target:
        targets = self._ensure()
        if name not in targets:
            known = ", ".join(self.list())
            raise KeyError(f"unknown target {name!r}; known targets: {known}")
        return targets[name]


# Default catalogue. Lazy: nothing is read until the first get() or list().
TARGETS = Targets()
