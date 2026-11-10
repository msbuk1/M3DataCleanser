"""4-step flow: Profile -> Cleanse -> Map -> Validate/Export."""
from PySide6.QtWidgets import (
    QMainWindow, QWidget, QVBoxLayout, QHBoxLayout, QPushButton,
    QFileDialog, QComboBox, QTableView, QLabel, QMessageBox,
    QTabWidget, QTableWidget, QTableWidgetItem, QListWidget, QHeaderView
)
from PySide6.QtCore import QAbstractTableModel, Qt, QThread, Signal, QTimer
import pandas as pd
import pathlib

from app.core.io import load_table
from app.core.issues import Issues, Kind
from app.core.validate import prepare, check
from app.core.targets import TARGETS
from app.core.migration import MigrationSet
from app.core.profile import profile_df
from app.core.mapping import suggest_mapping, apply_mapping, save_mapping, load_mapping
from app.core.transforms import REGISTRY, apply_recipe
from app.core.score import cleanliness_score


def apply_theme(app, mode: str):
    from PySide6.QtGui import QPalette, QColor
    app.setStyle("Fusion")
    if mode == "dark":
        pal = QPalette()
        pal.setColor(QPalette.Window, QColor(45, 45, 48))
        pal.setColor(QPalette.WindowText, QColor(220, 220, 220))
        pal.setColor(QPalette.Base, QColor(30, 30, 32))
        pal.setColor(QPalette.AlternateBase, QColor(45, 45, 48))
        pal.setColor(QPalette.Text, QColor(220, 220, 220))
        pal.setColor(QPalette.Button, QColor(60, 60, 65))
        pal.setColor(QPalette.ButtonText, QColor(220, 220, 220))
        pal.setColor(QPalette.Highlight, QColor(26, 115, 232))
        pal.setColor(QPalette.HighlightedText, QColor(255, 255, 255))
        app.setPalette(pal)
    else:
        app.setPalette(app.style().standardPalette())


class AiWorker(QThread):
    done = Signal(object, object)  # result, error
    def __init__(self, fn, *a, **k):
        super().__init__()
        self.fn, self.a, self.k = fn, a, k
    def run(self):
        try:
            self.done.emit(self.fn(*self.a, **self.k), None)
        except Exception as e:
            self.done.emit(None, str(e))

class DFModel(QAbstractTableModel):
    def __init__(self, df: pd.DataFrame):
        super().__init__()
        self._df = df.reset_index(drop=True)

    def rowCount(self, *_): return len(self._df)
    def columnCount(self, *_): return len(self._df.columns)
    def data(self, idx, role=Qt.DisplayRole):
        if role == Qt.DisplayRole:
            return str(self._df.iat[idx.row(), idx.column()])
        return None
    def headerData(self, s, o, role=Qt.DisplayRole):
        if role == Qt.DisplayRole and o == Qt.Horizontal:
            return str(self._df.columns[s])
        return None


class MainWindow(QMainWindow):
    def __init__(self):
        super().__init__()
        self.setWindowTitle("M3 Data Cleanser — Profile / Cleanse / Map / Validate")
        self.resize(1200, 780)
        self.raw: pd.DataFrame | None = None
        self.cleaned: pd.DataFrame | None = None
        self.clean: pd.DataFrame | None = None
        self.issues: Issues | None = None
        self.mapping: dict = {}
        self.recipe: list[dict] = []
        self.migration = MigrationSet()
        self._member_names: list[str] = []

        root = QWidget()
        self.setCentralWidget(root)
        lay = QVBoxLayout(root)

        bar = QHBoxLayout()
        self.tpl = QComboBox()
        self.tpl.addItems(TARGETS.list())
        self.tpl.currentTextChanged.connect(self.auto_map)
        b_open = QPushButton("Open")
        b_open.clicked.connect(self.open_file)
        b_recent = QPushButton("Recent ▾")
        from PySide6.QtWidgets import QMenu
        self.recent_menu = QMenu(self)
        b_recent.setMenu(self.recent_menu)
        self.recent_menu.aboutToShow.connect(self._refresh_recent_menu)
        self.b_run = QPushButton("Validate")
        self.b_run.clicked.connect(self.run_validate)
        self.b_exp = QPushButton("Export")
        self.b_exp.clicked.connect(self.export)
        b_ai_key = QPushButton("⚙")
        b_ai_key.setToolTip("Set AI key")
        b_ai_key.setFixedWidth(36)
        b_ai_key.clicked.connect(self.set_ai_key)
        bar.addWidget(b_open)
        bar.addWidget(b_recent)
        bar.addWidget(QLabel("M3 template:"))
        bar.addWidget(self.tpl, 1)
        bar.addStretch(1)
        self.score_lbl = QLabel("Score: —")
        self.score_lbl.setStyleSheet("font-weight: bold;")
        bar.addWidget(self.score_lbl)
        bar.addWidget(self.b_run)
        bar.addWidget(self.b_exp)
        bar.addWidget(b_ai_key)
        lay.addLayout(bar)
        srow = QHBoxLayout()
        self.status = QLabel("Step 1: open a legacy extract. Profile it, Cleanse it, then Map + Validate.")
        self.ai_spin = QLabel("")
        self.ai_spin.setVisible(False)
        self.ai_spin.setStyleSheet("font-weight: bold; color: #1a73e8;")
        srow.addWidget(self.status, 1)
        srow.addWidget(self.ai_spin)
        lay.addLayout(srow)
        self._ai_timer = QTimer(self)
        self._ai_timer.timeout.connect(self._ai_tick)
        self._ai_dots = 0

        self.tabs = QTabWidget()
        lay.addWidget(self.tabs)
        self.v_preview = QTableView()
        self.v_profile = QTableView()
        for _v in (self.v_preview, self.v_profile):
            _v.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeToContents)
            _v.horizontalHeader().setStretchLastSection(True)
        self.t_map = QTableWidget(0, 6)
        self.t_map.setHorizontalHeaderLabels(["legacy_column", "M3_field", "description", "len", "req", "type"])
        self.t_map.horizontalHeader().setSectionResizeMode(0, QHeaderView.ResizeToContents)
        self.t_map.horizontalHeader().setSectionResizeMode(1, QHeaderView.ResizeToContents)
        self.t_map.horizontalHeader().setSectionResizeMode(2, QHeaderView.Stretch)
        self.v_errors = QTableView()
        self.v_errors.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeToContents)
        self.tabs.addTab(self.v_preview, "Preview (raw)")
        self.tabs.addTab(self.v_profile, "Cleanliness profile")

        # --- Cleanse tab ---
        clean = QWidget()
        cl = QVBoxLayout(clean)
        ctl = QHBoxLayout()
        self.c_col = QComboBox()
        self.c_op = QComboBox()
        self.c_op.addItems(sorted(REGISTRY.keys()))
        b_add = QPushButton("Add step")
        b_add.clicked.connect(self.add_step)
        b_apply = QPushButton("Apply")
        b_apply.clicked.connect(self.apply_recipe_ui)
        self.b_apply = b_apply
        b_undo = QPushButton("Undo")
        b_undo.clicked.connect(self.undo_step)
        b_ai_fix = QPushButton("AI suggest")
        b_ai_fix.clicked.connect(self.ai_fixes)
        self.b_ai_fix = b_ai_fix
        b_rsave = QPushButton("Save")
        b_rsave.clicked.connect(self.save_recipe_ui)
        b_rload = QPushButton("Load")
        b_rload.clicked.connect(self.load_recipe_ui)
        for w in (self.c_col, self.c_op, b_add, b_apply, b_undo, b_ai_fix, b_rsave, b_rload):
            ctl.addWidget(w)
        cl.addLayout(ctl)
        mid = QHBoxLayout()
        left = QVBoxLayout()
        self.c_list = QListWidget()
        self.c_list.itemDoubleClicked.connect(self.edit_step)
        left.addWidget(self.c_list)
        rctl = QHBoxLayout()
        b_edit = QPushButton("Edit")
        b_edit.clicked.connect(self.edit_step)
        b_del = QPushButton("Delete")
        b_del.clicked.connect(self.delete_step)
        b_up = QPushButton("↑")
        b_up.clicked.connect(lambda: self.move_step(-1))
        b_down = QPushButton("↓")
        b_down.clicked.connect(lambda: self.move_step(1))
        for w in (b_edit, b_del, b_up, b_down):
            rctl.addWidget(w)
        left.addLayout(rctl)
        mid.addLayout(left, 1)
        self.c_preview = QTableView()
        mid.addWidget(self.c_preview, 2)
        cl.addLayout(mid)
        self.tabs.addTab(clean, "Cleanse")

        # --- Mapping tab with its own toolbar ---
        mapp = QWidget()
        ml = QVBoxLayout(mapp)
        mtl = QHBoxLayout()
        b_map = QPushButton("Auto-map")
        b_map.clicked.connect(self.auto_map)
        b_ai_map = QPushButton("AI map")
        b_ai_map.clicked.connect(self.ai_map)
        self.b_ai_map = b_ai_map
        b_save = QPushButton("Save map")
        b_save.clicked.connect(self.save_map)
        b_load = QPushButton("Load map")
        b_load.clicked.connect(self.load_map)
        for w in (b_map, b_ai_map, b_save, b_load):
            mtl.addWidget(w)
        mtl.addStretch(1)
        ml.addLayout(mtl)
        self.map_info = QLabel("")
        ml.addWidget(self.map_info)
        ml.addWidget(self.t_map, 1)
        self.tabs.addTab(mapp, "Mapping")
        val = QWidget()
        vl = QVBoxLayout(val)
        vbar = QHBoxLayout()
        vbar.addWidget(QLabel("Severity"))
        self.sev_filter = QComboBox()
        self.sev_filter.addItems(["all", "error", "warn", "note"])
        self.sev_filter.currentTextChanged.connect(self.render_issues)
        vbar.addWidget(self.sev_filter)
        b_add = QPushButton("Add to migration")
        b_add.clicked.connect(self.add_to_migration)
        vbar.addWidget(b_add)
        vbar.addStretch(1)
        self.issue_info = QLabel("")
        vbar.addWidget(self.issue_info)
        vl.addLayout(vbar)
        vl.addWidget(self.v_errors, 1)
        self.tabs.addTab(val, "Validation")

        # --- Migration tab: the targets loaded together, in load order ---
        mig = QWidget()
        ml = QVBoxLayout(mig)
        mrow = QHBoxLayout()
        for label, slot in (
            ("Check migration", self.check_migration),
            ("Export migration", self.export_migration),
            ("Remove", self.remove_member),
            ("Clear", self.clear_migration),
        ):
            b = QPushButton(label)
            b.clicked.connect(slot)
            mrow.addWidget(b)
        mrow.addStretch(1)
        self.migration_info = QLabel("")
        mrow.addWidget(self.migration_info)
        ml.addLayout(mrow)
        self.v_members = QTableView()
        self.v_migration_issues = QTableView()
        for view in (self.v_members, self.v_migration_issues):
            view.horizontalHeader().setSectionResizeMode(QHeaderView.ResizeToContents)
            view.horizontalHeader().setStretchLastSection(True)
        ml.addWidget(self.v_members, 1)
        ml.addWidget(QLabel("Migration issues (includes cross-target checks)"))
        ml.addWidget(self.v_migration_issues, 2)
        self.tabs.addTab(mig, "Migration")
        self.refresh_migration()

    def _autosize(self, view):
        try:
            view.resizeColumnsToContents()
        except Exception:
            pass

    def _set_score(self, score: dict, label: str = ""):
        s, g = score["score"], score["grade"]
        color = "#1a73e8" if g in ("A", "B") else "#e8710a" if g == "C" else "#d93025"
        self.score_lbl.setText(f"Score: {s}% ({g}){(' — ' + label) if label else ''}")
        self.score_lbl.setStyleSheet(f"font-weight: bold; color: {color};")
        d = score.get("details", {})
        self.score_lbl.setToolTip(
            f"missing/placeholder: {d.get('missing',0)} | inconsistent: {d.get('inconsistent',0)} | "
            f"errors: {d.get('mi_errors',0)} (invalid email {d.get('invalid_email',0)}, schema {d.get('schema_errors',0)})"
        )

    def _score_for(self, df, issues: Issues | None = None, label=""):
        sc = cleanliness_score(df, issues, label, codes=self._target().codes)
        self._set_score(sc, label)
        d = sc.get("details", {})
        self.status.setText(
            f"{self.status.text()} | missing {d.get('missing',0)}, inconsistent {d.get('inconsistent',0)}, "
            f"errors {d.get('mi_errors',0)}"
        )
        return sc

    def _recent_paths(self) -> list[str]:
        import pathlib
        try:
            from app.core.settings import load
            rec = load().get("recent_files", [])
            return [p for p in rec if pathlib.Path(p).exists()][:10]
        except Exception:
            return []

    def _push_recent(self, path: str):
        try:
            from app.core.settings import load, save
            cfg = load()
            rec = [path] + [p for p in cfg.get("recent_files", []) if p != path]
            cfg["recent_files"] = rec[:10]
            save(cfg)
        except Exception:
            pass

    def _refresh_recent_menu(self):
        from PySide6.QtGui import QAction
        self.recent_menu.clear()
        rec = self._recent_paths()
        if not rec:
            a = QAction("No recent files", self)
            a.setEnabled(False)
            self.recent_menu.addAction(a)
            return
        import pathlib
        for p in rec:
            a = QAction(pathlib.Path(p).name, self)
            a.setToolTip(p)
            a.triggered.connect(lambda _=False, pp=p: self.open_path(pp))
            self.recent_menu.addAction(a)

    def open_file(self):
        path, _ = QFileDialog.getOpenFileName(self, "Open legacy", "", "Data (*.csv *.xlsx *.xls)")
        if not path:
            return
        self.open_path(path)

    def open_path(self, path: str):
        self.path = path
        self._push_recent(path)
        self.raw = load_table(path)
        self.cleaned = None
        self.clean = None
        self.issues = None
        self.recipe = []
        self.c_list.clear()
        self.render_issues()
        self.v_preview.setModel(DFModel(self.raw.head(500)))
        self._autosize(self.v_preview)
        prof = profile_df(self.raw)
        self.v_profile.setModel(DFModel(prof))
        self._autosize(self.v_profile)
        self.c_col.clear()
        self.c_col.addItems(list(self.raw.columns))
        bad = prof[prof["missing_%"] > 20].shape[0]
        self.status.setText(f"{pathlib.Path(path).name}: {len(self.raw)} rows. {bad} cols >20% missing. Cleanse -> Map -> Validate.")
        self._score_for(self.raw, None, "raw")
        self.auto_map()
        self.tabs.setCurrentIndex(2)

    def add_step(self):
        from app.ui.step_dialog import StepDialog
        df = self.working_df()
        cols = list(df.columns) if df is not None else []
        if not cols:
            return
        seed = {"op": self.c_op.currentText() if hasattr(self, "c_op") else "trim",
                "column": self.c_col.currentText() if hasattr(self, "c_col") else cols[0], "params": {}}
        dlg = StepDialog(self, cols, seed)
        if dlg.exec():
            r = dlg.result()
            step = {"id": f"s{len(self.recipe)+1:02d}", "op": r["op"], "column": r["column"],
                    "params": r["params"], "enabled": True, "note": ""}
            self.recipe.append(step)
            self.refresh_recipe_list()

    def refresh_recipe_list(self):
        self.c_list.clear()
        for s in self.recipe:
            mark = "" if s.get("enabled", True) else "[off] "
            p = s.get("params", {})
            desc = {"trim": "trim spaces", "change_case": str(p.get("case", "upper")),
                    "find_replace": f"'{p.get('find','')}'→'{p.get('replace','')}'" + (" [whole]" if p.get("whole_cell") else " [part]"),
                    "normalize_number": str(p.get("output_type", "decimal")),
                    "normalize_date": "→YYYYMMDD", "map_codes": str(p.get("domain", "")),
                    "fill_defaults": f"fill '{p.get('fill_value','')}'",
                    "drop_duplicates": "dedupe"}.get(s["op"], str(p))
            self.c_list.addItem(f"{mark}{s['id']}. {s.get('column') or 'table'}: {s['op']} {desc}")

    def _selected_step(self):
        r = self.c_list.currentRow()
        return r if 0 <= r < len(self.recipe) else None

    def edit_step(self):
        from app.ui.step_dialog import StepDialog
        r = self._selected_step()
        if r is None:
            return
        df = self.working_df()
        cols = list(df.columns) if df is not None else []
        dlg = StepDialog(self, cols, self.recipe[r])
        if dlg.exec():
            res = dlg.result()
            self.recipe[r]["op"] = res["op"]
            self.recipe[r]["column"] = res["column"]
            self.recipe[r]["params"] = res["params"]
            self.refresh_recipe_list()

    def delete_step(self):
        r = self._selected_step()
        if r is not None:
            self.recipe.pop(r)
            self.refresh_recipe_list()

    def move_step(self, d: int):
        r = self._selected_step()
        if r is None:
            return
        n = r + d
        if 0 <= n < len(self.recipe):
            self.recipe[r], self.recipe[n] = self.recipe[n], self.recipe[r]
            self.refresh_recipe_list()
            self.c_list.setCurrentRow(n)

    def undo_step(self):
        if self.recipe:
            self.recipe.pop()
            self.refresh_recipe_list()

    def set_ai_key(self):
        from app.core.settings import load, save
        from app.ui.settings_dialog import SettingsDialog
        from PySide6.QtWidgets import QApplication
        dlg = SettingsDialog(self, load())
        if dlg.exec():
            cfg = dlg.result_cfg()
            save(cfg)
            apply_theme(QApplication.instance(), cfg.get("theme", "system"))
            self.status.setText("Setup saved. AI ready — try AI map.")

    def _set_ai_busy(self, busy: bool, text: str = ""):
        from PySide6.QtWidgets import QApplication
        self.ai_spin.setVisible(busy)
        if busy:
            self._ai_dots = 0
            self._ai_timer.start(400)
            QApplication.setOverrideCursor(Qt.BusyCursor)
            self.status.setText(text)
            for b in (getattr(self, "b_ai_map", None), getattr(self, "b_ai_fix", None), self.b_run):
                if b is not None:
                    b.setEnabled(False)
        else:
            self._ai_timer.stop()
            self.ai_spin.setVisible(False)
            try:
                from PySide6.QtWidgets import QApplication
                QApplication.restoreOverrideCursor()
            except Exception:
                pass
            for b in (getattr(self, "b_ai_map", None), getattr(self, "b_ai_fix", None), self.b_run):
                if b is not None:
                    b.setEnabled(True)

    def _ai_tick(self):
        self._ai_dots = (self._ai_dots + 1) % 4
        self.ai_spin.setText("● AI thinking" + "." * self._ai_dots + " " * (3 - self._ai_dots))

    def ai_map(self):
        from app.core.ai_assist import suggest_mapping_ai, is_configured
        df = self.working_df()
        if df is None:
            return
        if not is_configured():
            QMessageBox.information(self, "AI not configured", "Click AI key first, then AI map. Using heuristic for now.")
            return self.auto_map()
        self._set_ai_busy(True, "Calling AI for mapping…")
        m3 = list(self._target().fields)
        samples = {c: df[c].head(3).tolist() for c in list(df.columns)[:20]}
        cols = list(df.columns)
        self._w = AiWorker(suggest_mapping_ai, cols, m3, samples)
        self._w.done.connect(self._ai_map_done)
        self._w.start()

    def _ai_map_done(self, sug, err):
        self._set_ai_busy(False)
        if err:
            QMessageBox.warning(self, "AI map failed", err[:1000])
            self.status.setText(f"AI map failed: {err[:200]}")
            return
        if "_error" in (sug or {}):
            QMessageBox.warning(self, "AI map failed", sug["_error"][:1000])
            return
        df = self.working_df()
        self.mapping = {c: (sug or {}).get(c, "") for c in df.columns}
        self.render_map()
        self.status.setText("AI mapping done — review dropdowns, then Validate.")

    def ai_fixes(self):
        from app.core.ai_assist import suggest_recipe_ai, is_configured
        df = self.working_df()
        if df is None:
            return
        if not is_configured():
            QMessageBox.information(self, "AI not configured", "Click AI key first.")
            return
        self._set_ai_busy(True, "Calling AI for fixes…")
        prof = profile_df(df).to_dict(orient="records")
        samples = {c: df[c].head(3).tolist() for c in list(df.columns)[:15]}
        top_values = {}
        for c in list(df.columns)[:15]:
            try:
                vc = df[c].astype(str).value_counts().head(10)
                top_values[c] = [f"{v} ({n})" for v, n in vc.items()][:10]
            except Exception:
                pass
        self._w2 = AiWorker(suggest_recipe_ai, prof, samples, top_values)
        self._w2.done.connect(self._ai_fixes_done)
        self._w2.start()

    def _ai_fixes_done(self, steps, err):
        self._set_ai_busy(False)
        if err:
            QMessageBox.warning(self, "AI suggest failed", err[:1000])
            return
        for s in steps or []:
            if s.get("op") == "error":
                QMessageBox.warning(self, "AI suggest failed", str(s["params"])[:1000])
                return
            s.setdefault("id", f"s{len(self.recipe)+1:02d}")
            s.setdefault("enabled", True)
            s.setdefault("note", "AI")
            self.recipe.append(s)
        self.refresh_recipe_list()
        self.status.setText(f"AI added {len(steps or [])} steps — double-click to edit, then Apply recipe.")

    def apply_recipe_ui(self):
        if self.raw is None:
            return
        self.b_apply.setEnabled(False)
        try:
            out, iss = apply_recipe(self.raw, self.recipe, codes=self._target().codes)
        except Exception as e:
            QMessageBox.warning(self, "Apply failed", str(e)[:1000])
            self.b_apply.setEnabled(True)
            return
        self.b_apply.setEnabled(True)
        self.cleaned = out
        self.c_preview.setModel(DFModel(out.head(500)))
        self._autosize(self.c_preview)
        skipped = iss.count(kind=Kind.SKIPPED)
        self.status.setText(f"Recipe {len(self.recipe)} steps -> {len(out)} rows, {len(iss)} notes ({skipped} skipped). Re-edit + Apply as needed.")
        self._score_for(out, iss, "cleansed")
        # refresh mapping cols
        self.c_col.clear()
        self.c_col.addItems(list(out.columns))
        self.auto_map()

    def save_recipe_ui(self):
        import json
        p, _ = QFileDialog.getSaveFileName(self, "Save recipe", "recipes/recipe.json", "JSON (*.json)")
        if p:
            pathlib.Path(p).write_text(json.dumps({"version": 1, "steps": self.recipe}, indent=2), encoding="utf-8")
            self.status.setText(f"Saved {len(self.recipe)} steps to {pathlib.Path(p).name}")

    def load_recipe_ui(self):
        import json
        p, _ = QFileDialog.getOpenFileName(self, "Load recipe", "recipes", "JSON (*.json)")
        if not p:
            return
        try:
            data = json.loads(pathlib.Path(p).read_text(encoding="utf-8"))
            steps = data.get("steps", data) if isinstance(data, dict) else data
            # re-id to keep stable
            for i, s in enumerate(steps):
                s.setdefault("id", f"s{i+1:02d}")
                s.setdefault("enabled", True)
            self.recipe = steps
            self.refresh_recipe_list()
            self.status.setText(f"Loaded {len(steps)} steps — hit Apply to re-run.")
        except Exception as e:
            QMessageBox.warning(self, "Load failed", str(e)[:500])

    def working_df(self):
        return self.cleaned if self.cleaned is not None else self.raw

    def _target(self):
        """The selected target. Targets owns the cache; the combo stays the only selection."""
        return TARGETS.get(self.tpl.currentText())

    def m3_field_names(self):
        return [""] + list(self._target().fields)

    def auto_map(self):
        df = self.working_df()
        if df is None:
            return
        tpl = self._target()
        fresh = suggest_mapping(list(df.columns), list(tpl.fields.values()))
        # preserve manual edits for cols that still exist
        for k in list(df.columns):
            if k in self.mapping and self.mapping[k]:
                fresh[k] = self.mapping[k]
        self.mapping = fresh
        self.render_map()

    def render_map(self):
        from functools import partial
        fields = self.m3_field_names()
        self.t_map.setRowCount(len(self.mapping))
        for r, (lc, m3) in enumerate(self.mapping.items()):
            self.t_map.setItem(r, 0, QTableWidgetItem(lc))
            cb = QComboBox()
            cb.addItems(fields)
            if m3 in fields:
                cb.setCurrentText(m3)
            cb.currentTextChanged.connect(partial(self._update_map_meta, r))
            self.t_map.setCellWidget(r, 1, cb)
            self._update_map_meta(r, refresh_info=False)
        self.t_map.resizeColumnsToContents()
        self._refresh_map_info()

    def _update_map_meta(self, r, _text=None, refresh_info=True):
        cb = self.t_map.cellWidget(r, 1)
        m3 = cb.currentText() if cb is not None else ""
        f = self._target().fields.get(m3, {})
        for c, val in ((2, f.get("desc", "")), (3, str(f.get("len", ""))), (4, "Y" if f.get("required") else ""), (5, f.get("type", ""))):
            it = QTableWidgetItem(val)
            it.setFlags(Qt.ItemIsSelectable | Qt.ItemIsEnabled)
            self.t_map.setItem(r, c, it)
        if refresh_info:
            self._refresh_map_info()

    def _refresh_map_info(self):
        try:
            df = self.working_df()
            n_src = len(df.columns) if df is not None else 0
            m = self.read_map_ui_silent()
            n_mapped = sum(1 for v in m.values() if v)
            required = self._target().required
            mapped_vals = set(m.values())
            missing = [r for r in required if r not in mapped_vals]
            self.map_info.setText(f"{n_src} source cols | {n_mapped} mapped | required missing: {', '.join(missing) if missing else 'none'}")
        except Exception:
            pass

    def read_map_ui_silent(self):
        m = {}
        try:
            for r in range(self.t_map.rowCount()):
                it = self.t_map.item(r, 0)
                cb = self.t_map.cellWidget(r, 1)
                if it is None or cb is None:
                    continue
                m[it.text()] = cb.currentText()
        except Exception:
            pass
        return m

    def read_map_ui(self):
        m = {}
        for r in range(self.t_map.rowCount()):
            lc = self.t_map.item(r, 0).text()
            cb = self.t_map.cellWidget(r, 1)
            m[lc] = cb.currentText()
        self.mapping = m
        return m

    def save_map(self):
        if not self.mapping:
            return
        p, _ = QFileDialog.getSaveFileName(self, "Save mapping", "recipes/map.json", "JSON (*.json)")
        if p:
            save_mapping(p, self.read_map_ui())

    def load_map(self):
        p, _ = QFileDialog.getOpenFileName(self, "Load mapping", "recipes", "JSON (*.json)")
        if p:
            loaded = load_mapping(p)
            df = self.working_df()
            if df is not None:
                # keep all source cols, overlay loaded choices where they match
                merged = {c: loaded.get(c, self.mapping.get(c, "")) for c in df.columns}
                # keep extras from file that still exist as M3 fields (harmless)
                self.mapping = merged
            else:
                self.mapping = loaded
            self.render_map()

    def _issues_frame(self, issues, severity="all", with_target=False):
        columns = ["row"] + (["target"] if with_target else []) + ["severity", "stage", "field", "kind", "value"]
        items = [it for it in issues if severity == "all" or it.severity.value == severity]
        return pd.DataFrame(
            [
                {
                    "row": "" if it.row is None else it.row,
                    "target": it.target,
                    "severity": it.severity.value,
                    "stage": it.stage,
                    "field": it.field,
                    "kind": it.kind.value,
                    "value": it.value,
                }
                for it in items
            ],
            columns=columns,
        )

    def render_issues(self):
        items = self.issues if self.issues is not None else []
        frame = self._issues_frame(items, self.sev_filter.currentText())
        self.v_errors.setModel(DFModel(frame.head(1000)))
        self._autosize(self.v_errors)
        summary = self.issues.summary() if self.issues is not None else {"error": 0, "warn": 0, "note": 0}
        self.issue_info.setText(f"error {summary['error']} · warn {summary['warn']} · note {summary['note']}")

    def refresh_migration(self, issues=None):
        checked = issues if issues is not None else self.migration.check()
        counts = {}
        for it in checked:
            bucket = counts.setdefault(it.target, {"error": 0, "warn": 0, "note": 0})
            bucket[it.severity.value] += 1
        rows = []
        for name in self.migration.load_order():
            target = self.migration.target(name)
            c = counts.get(name, {"error": 0, "warn": 0, "note": 0})
            rows.append({
                "order": target.order,
                "target": name,
                "rows": len(self.migration.frame(name)),
                "error": c["error"],
                "warn": c["warn"],
                "note": c["note"],
            })
        self._member_names = [row["target"] for row in rows]
        members = pd.DataFrame(rows, columns=["order", "target", "rows", "error", "warn", "note"])
        self.v_members.setModel(DFModel(members))
        self._autosize(self.v_members)
        self.v_migration_issues.setModel(DFModel(self._issues_frame(checked, with_target=True).head(2000)))
        self._autosize(self.v_migration_issues)
        summary = checked.summary()
        self.migration_info.setText(
            f"{len(rows)} targets · error {summary['error']} · warn {summary['warn']} · note {summary['note']}"
        )

    def add_to_migration(self):
        if self.clean is None or self.issues is None:
            QMessageBox.warning(self, "No validation", "Validate the current file first.")
            return
        target = self._target()
        self.migration.add(target, self.clean)
        self.refresh_migration()
        self.status.setText(
            f"Added {target.name} — {len(self.migration)} target(s) in load order: {', '.join(self.migration.load_order())}"
        )

    def check_migration(self):
        if not self.migration:
            QMessageBox.information(self, "Migration empty", "Add at least one validated target first.")
            return
        issues = self.migration.check()
        self.refresh_migration(issues)
        summary = issues.summary()
        self.status.setText(
            f"Migration check: {len(self.migration)} targets, {summary['error']} errors, {summary['warn']} warnings."
        )
        self.tabs.setCurrentIndex(5)

    def export_migration(self):
        if not self.migration:
            QMessageBox.information(self, "Migration empty", "Add at least one validated target first.")
            return
        directory = QFileDialog.getExistingDirectory(self, "Export migration to")
        if not directory:
            return
        written = self.migration.export(directory)
        QMessageBox.information(self, "Exported", f"Wrote {len(written)} files to {directory}.")

    def remove_member(self):
        index = self.v_members.currentIndex()
        if not index.isValid() or index.row() >= len(self._member_names):
            return
        self.migration.remove(self._member_names[index.row()])
        self.refresh_migration()

    def clear_migration(self):
        self.migration.clear()
        self.refresh_migration()

    def run_validate(self):
        df = self.working_df()
        if df is None:
            QMessageBox.warning(self, "No file", "Open a legacy file first.")
            return
        mapping = self.read_map_ui()
        mapped = apply_mapping(df, mapping)
        if mapped.empty:
            QMessageBox.warning(self, "Empty mapping", "Map at least one column to an M3 field.")
            return
        target = self._target()
        self.clean = prepare(mapped, target)
        self.issues = check(self.clean, target)
        self.render_issues()
        self.status.setText(f"Mapped {len(mapped.columns)} cols -> {self.tpl.currentText()}: {len(self.issues)} issues.")
        self._score_for(mapped, self.issues, "M3-ready")
        self.tabs.setCurrentIndex(4)

    def export(self):
        if self.clean is None or self.issues is None:
            QMessageBox.warning(self, "No validation", "Run Validate first.")
            return
        import json
        out = pathlib.Path(self.path)
        self.clean.to_csv(out.parent / f"M3_READY_{out.stem}.csv", index=False)
        self.issues.frame(legacy=True).to_excel(out.parent / f"ERRORS_{out.stem}.xlsx", index=False)
        save_mapping(str(out.parent / f"MAP_{out.stem}.json"), self.mapping)
        pathlib.Path(out.parent / f"RECIPE_{out.stem}.json").write_text(json.dumps({"version": 1, "steps": self.recipe}, indent=2))
        QMessageBox.information(self, "Exported", "Wrote M3_READY + ERRORS + MAP + RECIPE next to source file.")
