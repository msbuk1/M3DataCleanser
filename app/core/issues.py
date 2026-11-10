"""One record shape for every problem and every change the pipeline reports.

Producers (checks, recipes, cross-target checks) add to an ``Issues`` collector;
consumers (score, export, UI) read the same records. The severity of a kind is
decided here, once, so a reviewer never has to infer it from a column position.

Vocabulary lives in GLOSSARY.md: Issue, kind, severity, stage, source row.
"""
from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum
from typing import Iterable

import pandas as pd


class Severity(str, Enum):
    """How loudly an issue should be treated."""

    ERROR = "error"  # blocks a clean M3 load
    WARN = "warn"  # needs review before loading
    NOTE = "note"  # audit trail: something was changed


class Kind(str, Enum):
    """What happened. One kind per rule, so tests can assert on it."""

    MISSING_COLUMN = "missing_column"
    MANDATORY_BLANK = "mandatory_blank"
    TOO_LONG = "too_long"
    BAD_FORMAT = "bad_format"
    DUPLICATE_KEY = "duplicate_key"
    BAD_CODE = "bad_code"
    ORPHAN = "orphan"
    SKIPPED = "skipped"
    CHANGED = "changed"
    DEDUPED = "deduped"


DEFAULT_SEVERITY: dict[Kind, Severity] = {
    Kind.MISSING_COLUMN: Severity.ERROR,
    Kind.MANDATORY_BLANK: Severity.ERROR,
    Kind.TOO_LONG: Severity.ERROR,
    Kind.BAD_FORMAT: Severity.ERROR,
    Kind.DUPLICATE_KEY: Severity.ERROR,
    Kind.BAD_CODE: Severity.ERROR,
    Kind.ORPHAN: Severity.ERROR,
    Kind.SKIPPED: Severity.WARN,
    Kind.CHANGED: Severity.NOTE,
    Kind.DEDUPED: Severity.NOTE,
}

LEGACY_COLUMNS = ["row", "field", "issue", "value", "stage", "severity", "target"]
FULL_COLUMNS = ["stage", "target", "severity", "kind", "row", "field", "before", "after", "message"]


@dataclass(frozen=True)
class Issue:
    """A single finding, bound to the source row it came from."""

    kind: Kind
    field: str = ""
    row: int | None = None
    target: str = ""
    stage: str = "check"
    severity: Severity | None = None
    before: str | None = None
    after: str | None = None
    message: str = ""

    def __post_init__(self) -> None:
        if not isinstance(self.kind, Kind):
            object.__setattr__(self, "kind", Kind(self.kind))
        if self.severity is None:
            object.__setattr__(self, "severity", DEFAULT_SEVERITY[self.kind])
        elif not isinstance(self.severity, Severity):
            object.__setattr__(self, "severity", Severity(self.severity))

    @property
    def value(self) -> str:
        """The offending value, or the fixed one when the record is a change."""
        if self.before is not None:
            return self.before
        return self.after or ""

    def as_dict(self) -> dict:
        return {
            "stage": self.stage,
            "target": self.target,
            "severity": self.severity.value,
            "kind": self.kind.value,
            "row": self.row,
            "field": self.field,
            "before": self.before,
            "after": self.after,
            "message": self.message,
        }

    def legacy(self) -> dict:
        """Project onto the ERRORS sheet: four stable columns, then the context."""
        return {
            "row": "" if self.row is None else self.row,
            "field": self.field,
            "issue": self.message or self.kind.value,
            "value": self.value,
            "stage": self.stage,
            "severity": self.severity.value,
            "target": self.target,
        }


@dataclass
class Issues:
    """Collector for issues from several stages."""

    _items: list[Issue] = field(default_factory=list)

    def add(
        self,
        kind: Kind | str,
        *,
        field: str = "",
        row: int | None = None,
        target: str = "",
        stage: str = "check",
        severity: Severity | str | None = None,
        before: str | None = None,
        after: str | None = None,
        message: str = "",
    ) -> Issue:
        issue = Issue(
            kind=kind,
            field=field,
            row=row,
            target=target,
            stage=stage,
            severity=severity,
            before=before,
            after=after,
            message=message,
        )
        self._items.append(issue)
        return issue

    def extend(self, other: "Issues | Iterable[Issue]") -> "Issues":
        self._items.extend(other._items if isinstance(other, Issues) else other)
        return self

    def count(
        self,
        *,
        severity: Severity | None = None,
        kind: Kind | None = None,
        stage: str | None = None,
    ) -> int:
        return sum(
            1
            for it in self._items
            if (severity is None or it.severity is severity)
            and (kind is None or it.kind is kind)
            and (stage is None or it.stage == stage)
        )

    def error_cells(self) -> set[tuple[int, str]]:
        """Distinct (source row, field) pairs that failed. Column-level records excluded."""
        return {
            (it.row, it.field)
            for it in self._items
            if it.severity is Severity.ERROR and it.row is not None and it.field
        }

    def summary(self) -> dict[str, int]:
        out = {s.value: 0 for s in Severity}
        for it in self._items:
            out[it.severity.value] += 1
        out["total"] = len(self._items)
        return out

    def frame(self, legacy: bool = False) -> pd.DataFrame:
        if legacy:
            return pd.DataFrame([it.legacy() for it in self._items], columns=LEGACY_COLUMNS)
        return pd.DataFrame([it.as_dict() for it in self._items], columns=FULL_COLUMNS)

    def __len__(self) -> int:
        return len(self._items)

    def __iter__(self):
        return iter(self._items)

    def __getitem__(self, i):
        return self._items[i]

    def __bool__(self) -> bool:
        return bool(self._items)
