"""One Session: the open file's pipeline plus the migration it belongs to.

The window asks Session to do things and then redraws from its state. Session
never imports Qt. Any change to data, recipe or mapping clears the validation
result, so stale validated frames cannot survive a re-run.

Vocabulary lives in GLOSSARY.md: Session.
"""
from __future__ import annotations

import json
import pathlib
from dataclasses import dataclass, field

import pandas as pd

from app.core.io import load_table
from app.core.issues import Issues
from app.core.mapping import apply_mapping, load_mapping, save_mapping, suggest_mapping
from app.core.migration import MigrationSet
from app.core.profile import profile_df
from app.core.targets import Target
from app.core.transforms import apply_recipe as run_recipe
from app.core.validate import check, prepare


class SessionError(RuntimeError):
    """A step was asked for out of order, or there is nothing to act on."""


@dataclass
class Session:
    migration: MigrationSet = field(default_factory=MigrationSet)
    path: pathlib.Path | None = None
    target: Target | None = None
    raw: pd.DataFrame | None = None
    cleaned: pd.DataFrame | None = None
    mapping: dict[str, str] = field(default_factory=dict)
    recipe: list[dict] = field(default_factory=list)
    mapped: pd.DataFrame | None = None
    clean: pd.DataFrame | None = None
    issues: Issues | None = None

    # --- the current file ------------------------------------------------
    def load(self, path: str | pathlib.Path, target: Target) -> None:
        self.path = pathlib.Path(path)
        self.target = target
        self.raw = load_table(str(self.path))
        self.cleaned = None
        self.mapping = {}
        self.recipe = []
        self._invalidate()
        self.auto_map()

    def profile(self, df: pd.DataFrame | None = None) -> pd.DataFrame:
        frame = df if df is not None else self.raw
        return profile_df(frame) if frame is not None else pd.DataFrame()

    def working_df(self) -> pd.DataFrame | None:
        return self.cleaned if self.cleaned is not None else self.raw

    # --- target and mapping ----------------------------------------------
    def set_target(self, target: Target) -> None:
        if self.target is None or target.name != self.target.name:
            self.target = target
            self._invalidate()

    def auto_map(self) -> dict[str, str]:
        df, target = self.working_df(), self.target
        if df is None or target is None:
            return {}
        fresh = suggest_mapping(list(df.columns), list(target.fields.values()))
        for column in df.columns:
            previous = self.mapping.get(column)
            if previous and previous in target.fields:  # never carry a field the target lacks
                fresh[column] = previous
        self.mapping = fresh
        self._invalidate()
        return fresh

    def set_mapping(self, mapping: dict[str, str]) -> None:
        candidate = {column: field_name for column, field_name in mapping.items()}
        if candidate != self.mapping:
            self.mapping = candidate
            self._invalidate()

    # --- the recipe -------------------------------------------------------
    def add_step(self, step: dict) -> None:
        self.recipe.append(step)
        self._invalidate()

    def update_step(self, index: int, values: dict) -> None:
        step = dict(self.recipe[index])
        step.update(values)
        self.recipe[index] = step
        self._invalidate()

    def remove_step(self, index: int) -> None:
        self.recipe.pop(index)
        self._invalidate()

    def move_step(self, index: int, delta: int) -> int:
        target = index + delta
        if not (0 <= target < len(self.recipe)):
            return index
        self.recipe[index], self.recipe[target] = self.recipe[target], self.recipe[index]
        self._invalidate()
        return target

    def undo_step(self) -> None:
        if self.recipe:
            self.recipe.pop()
            self._invalidate()

    def apply_recipe(self) -> Issues:
        if self.raw is None or self.target is None:
            raise SessionError("load a file first")
        self.cleaned, notes = run_recipe(self.raw, self.recipe, codes=self.target.codes)
        self._invalidate()
        return notes

    # --- validation -------------------------------------------------------
    def validate(self) -> Issues:
        window, target = self.working_df(), self.target
        if window is None or target is None:
            raise SessionError("load a file first")
        mapped = apply_mapping(window, self.mapping)
        if mapped.empty:
            raise SessionError("map at least one column to an M3 field")
        self.mapped = mapped
        self.clean = prepare(mapped, target)
        self.issues = check(self.clean, target)
        return self.issues

    @property
    def validated(self) -> bool:
        return self.clean is not None and self.issues is not None

    def _invalidate(self) -> None:
        self.mapped = None
        self.clean = None
        self.issues = None

    # --- recipe and mapping files ----------------------------------------
    def save_recipe(self, path: str | pathlib.Path) -> pathlib.Path:
        destination = pathlib.Path(path)
        payload = {"version": 1, "steps": self.recipe}
        destination.write_text(json.dumps(payload, indent=2), encoding="utf-8")
        return destination

    def load_recipe(self, path: str | pathlib.Path) -> list[dict]:
        data = json.loads(pathlib.Path(path).read_text(encoding="utf-8"))
        steps = data.get("steps", data) if isinstance(data, dict) else data
        for i, step in enumerate(steps):
            step.setdefault("id", f"s{i + 1:02d}")
            step.setdefault("enabled", True)
        self.recipe = list(steps)
        self._invalidate()
        return self.recipe

    def save_mapping(self, path: str | pathlib.Path) -> pathlib.Path:
        destination = pathlib.Path(path)
        save_mapping(str(destination), self.mapping)
        return destination

    def load_mapping(self, path: str | pathlib.Path) -> dict[str, str]:
        loaded = load_mapping(str(path))
        df = self.working_df()
        if df is not None:
            merged = {column: loaded.get(column, self.mapping.get(column, "")) for column in df.columns}
        else:
            merged = loaded
        self.set_mapping(merged)
        return self.mapping

    # --- output -----------------------------------------------------------
    def export(self, directory: str | pathlib.Path | None = None) -> list[pathlib.Path]:
        if not self.validated or self.path is None:
            raise SessionError("validate before exporting")
        out = pathlib.Path(directory) if directory is not None else self.path.parent
        out.mkdir(parents=True, exist_ok=True)
        written: list[pathlib.Path] = []

        ready = out / f"M3_READY_{self.path.stem}.csv"
        self.clean.to_csv(ready, index=False)
        written.append(ready)

        errors = out / f"ERRORS_{self.path.stem}.xlsx"
        self.issues.frame(legacy=True).to_excel(errors, index=False)
        written.append(errors)

        written.append(self.save_mapping(out / f"MAP_{self.path.stem}.json"))
        written.append(self.save_recipe(out / f"RECIPE_{self.path.stem}.json"))
        return written

    # --- migration ---------------------------------------------------------
    def add_to_migration(self) -> str:
        if not self.validated or self.target is None:
            raise SessionError("validate before adding to migration")
        self.migration.add(self.target, self.clean)
        return self.target.name
