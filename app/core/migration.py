"""The set of targets in one migration, and the checks that span them.

Members hold prepared frames keyed by target name. ``check()`` re-runs the
per-target checks and then the relationships declared in each template's
``cross_checks``; nothing is cached, so the frames are the truth.
"""
from __future__ import annotations

import pathlib
from dataclasses import dataclass, field

import pandas as pd

from app.core.issues import Issues, Kind
from app.core.targets import Target
from app.core.validate import check as check_frame
from app.core.validate import prepare


def _keys(frame: pd.DataFrame, columns: list[str]) -> pd.Series:
    values = frame[columns[0]].astype(str).str.upper().str.strip()
    for column in columns[1:]:
        values = values + "|" + frame[column].astype(str).str.upper().str.strip()
    return values


@dataclass
class MigrationSet:
    """Targets loaded together, in load order."""

    _frames: dict[str, pd.DataFrame] = field(default_factory=dict)
    _targets: dict[str, Target] = field(default_factory=dict)

    def add(self, target: Target, frame: pd.DataFrame) -> None:
        """Add or replace a member. The frame may be mapped or already prepared."""
        self._targets[target.name] = target
        self._frames[target.name] = prepare(frame, target)

    def remove(self, name: str) -> None:
        self._targets.pop(name, None)
        self._frames.pop(name, None)

    def clear(self) -> None:
        self._targets.clear()
        self._frames.clear()

    def frame(self, name: str) -> pd.DataFrame:
        return self._frames[name]

    def target(self, name: str) -> Target:
        return self._targets[name]

    def load_order(self) -> list[str]:
        return [name for name, _ in sorted(self._targets.items(), key=lambda kv: (kv[1].order, kv[0]))]

    def members(self) -> list[str]:
        return self.load_order()

    def check(self) -> Issues:
        """Per-target checks plus every cross-check whose parent is present."""
        issues = Issues()
        for name in self.load_order():
            issues.extend(check_frame(self._frames[name], self._targets[name]))
        issues.extend(self._cross_issues())
        return issues

    def _cross_issues(self) -> Issues:
        issues = Issues()
        for child_name in self.load_order():
            for spec in self._targets[child_name].cross_checks:
                parent_name = str(spec.get("parent", ""))
                parent_keys = [str(k).upper() for k in spec.get("parent_keys", [])]
                child_keys = [str(k).upper() for k in spec.get("child_keys", [])]
                field = "+".join(child_keys)

                if parent_name not in self._frames:
                    issues.add(
                        Kind.SKIPPED,
                        target=child_name,
                        stage="cross",
                        field=field,
                        message=f"parent {parent_name} not in migration set",
                    )
                    continue

                parent, child = self._frames[parent_name], self._frames[child_name]
                missing = [c for c in parent_keys if c not in parent.columns]
                missing += [c for c in child_keys if c not in child.columns]
                if not parent_keys or not child_keys or missing:
                    detail = ", ".join(sorted(set(missing))) or "key not declared"
                    issues.add(
                        Kind.SKIPPED,
                        target=child_name,
                        stage="cross",
                        field=field,
                        message=f"cannot check: {detail} missing",
                    )
                    continue

                parents = set(_keys(parent, parent_keys))
                child_series = _keys(child, child_keys)
                for i in child.index[~child_series.isin(parents)]:
                    before = "|".join(str(child.at[i, c]) for c in child_keys)
                    issues.add(
                        Kind.ORPHAN,
                        target=child_name,
                        stage="cross",
                        field=field,
                        row=i,
                        before=before,
                        message=f"orphan - no parent in {parent_name}",
                    )
        return issues

    def export(self, directory: str | pathlib.Path) -> list[pathlib.Path]:
        """Write one M3_READY CSV per member and one combined ERRORS sheet."""
        out = pathlib.Path(directory)
        out.mkdir(parents=True, exist_ok=True)
        written: list[pathlib.Path] = []
        for name in self.load_order():
            path = out / f"M3_READY_{pathlib.Path(name).stem}.csv"
            self._frames[name].to_csv(path, index=False)
            written.append(path)
        errors = out / "ERRORS_MIGRATION.xlsx"
        self.check().frame(legacy=True).to_excel(errors, index=False)
        written.append(errors)
        return written

    def __len__(self) -> int:
        return len(self._frames)

    def __contains__(self, name: str) -> bool:
        return name in self._frames

    def __bool__(self) -> bool:
        return bool(self._frames)
