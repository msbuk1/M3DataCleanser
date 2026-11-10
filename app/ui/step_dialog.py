"""Friendly editor for a single cleanse step. No JSON typing."""
from PySide6.QtWidgets import (
    QDialog, QVBoxLayout, QFormLayout, QComboBox, QLineEdit,
    QCheckBox, QLabel, QDialogButtonBox, QWidget, QHBoxLayout
)

OP_HELP = {
    "trim": "Remove extra spaces. Collapse turns 'A  B' into 'A B'.",
    "change_case": "UPPER for M3 keys (ITNO/CUNO), Title for names.",
    "find_replace": "Replace text. Whole-cell = only when the full cell matches (safe for CORP).",
    "normalize_number": "Fix 1,234.56 / 1.234,56 into M3 dot decimals.",
    "normalize_date": "Any date into YYYYMMDD for M3. Tick day-first if your file is DD/MM/YYYY.",
    "map_codes": "USA→US, $→USD, EA→PCS using built-in lists.",
    "fill_defaults": "Fill blanks, e.g. empty Country → UNKNOWN or 0.",
    "drop_duplicates": "Table-level: keep first of each duplicate key.",
}


class StepDialog(QDialog):
    def __init__(self, parent, columns: list[str], step: dict | None = None):
        super().__init__(parent)
        self.setWindowTitle("Edit cleanse step" if step else "Add cleanse step")
        self.setMinimumWidth(420)
        step = step or {"op": "trim", "column": columns[0] if columns else "", "params": {}}
        lay = QVBoxLayout(self)
        form = QFormLayout()

        self.col = QComboBox()
        self.col.addItems(columns)
        if step.get("column") in columns:
            self.col.setCurrentText(step["column"])
        # table-level ops allow empty column
        self.col.setEditable(False)

        self.op = QComboBox()
        self.op.addItems(["trim", "change_case", "find_replace", "normalize_number", "normalize_date", "map_codes", "fill_defaults", "drop_duplicates"])
        self.op.setCurrentText(step.get("op", "trim"))
        self.op.currentTextChanged.connect(self._rebuild_params)

        form.addRow("Column", self.col)
        form.addRow("Operation", self.op)
        self.help = QLabel(OP_HELP.get(self.op.currentText(), ""))
        self.help.setWordWrap(True)
        form.addRow("", self.help)
        lay.addLayout(form)

        self.param_box = QVBoxLayout()
        lay.addLayout(self.param_box)

        btns = QDialogButtonBox(QDialogButtonBox.Ok | QDialogButtonBox.Cancel)
        btns.accepted.connect(self.accept)
        btns.rejected.connect(self.reject)
        lay.addWidget(btns)

        self._params = dict(step.get("params", {}))
        self._rebuild_params()

    def _clear_params(self):
        while self.param_box.count():
            w = self.param_box.takeAt(0).widget()
            if w:
                w.deleteLater()
        self.widgets = {}

    def _row(self, label, widget):
        h = QHBoxLayout()
        h.addWidget(QLabel(label))
        h.addWidget(widget, 1)
        w = QWidget()
        w.setLayout(h)
        self.param_box.addWidget(w)
        return widget

    def _rebuild_params(self):
        op = self.op.currentText()
        self.help.setText(OP_HELP.get(op, ""))
        # table ops don't need a column
        self.col.setEnabled(op != "drop_duplicates")
        self._clear_params()
        p = self._params if getattr(self, "_last_op", None) == op else {}
        # per-op widgets with current values
        if op == "trim":
            mode = QComboBox()
            mode.addItems(["both", "leading", "trailing"])
            mode.setCurrentText(p.get("mode", "both") if p.get("mode", "both") in ["both", "leading", "trailing"] else "both")
            self.widgets["mode"] = mode
            self._row("Trim", mode)
            col = QCheckBox("Collapse double spaces")
            col.setChecked(bool(p.get("collapse_inner", False)))
            self.widgets["collapse_inner"] = col
            self._row("", col)
        elif op == "change_case":
            case = QComboBox()
            case.addItems(["upper", "lower", "title"])
            case.setCurrentText(p.get("case", "upper"))
            self.widgets["case"] = case
            self._row("Case", case)
        elif op == "find_replace":
            f = QLineEdit(p.get("find", ""))
            f.setPlaceholderText("e.g. CORP")
            r = QLineEdit(p.get("replace", ""))
            r.setPlaceholderText("e.g. CORPORATE")
            rx = QCheckBox("Regex")
            rx.setChecked(bool(p.get("regex", False)))
            wc = QCheckBox("Whole cell only (safe: CORP won't touch CORPORATE)")
            wc.setChecked(bool(p.get("whole_cell", True)))
            cs = QCheckBox("Match case")
            cs.setChecked(bool(p.get("case_sensitive", True)))
            self.widgets.update(find=f, replace=r, regex=rx, whole_cell=wc, case_sensitive=cs)
            self._row("Find", f)
            self._row("Replace", r)
            self._row("", rx)
            self._row("", wc)
            self._row("", cs)
        elif op == "normalize_number":
            t = QComboBox()
            t.addItems(["decimal", "int"])
            t.setCurrentText(p.get("output_type", "decimal"))
            self.widgets["output_type"] = t
            self._row("Output", t)
        elif op == "normalize_date":
            df = QCheckBox("Day first (DD/MM/YYYY)")
            df.setChecked(bool(p.get("dayfirst", False)))
            self.widgets["dayfirst"] = df
            self._row("", df)
        elif op == "map_codes":
            d = QComboBox()
            d.addItems(["country", "currency", "uom"])
            d.setCurrentText(p.get("domain", "country"))
            self.widgets["domain"] = d
            self._row("List", d)
        elif op == "fill_defaults":
            v = QLineEdit(str(p.get("fill_value", "")))
            v.setPlaceholderText("e.g. UNKNOWN")
            self.widgets["fill_value"] = v
            self._row("Fill with", v)
        elif op == "drop_duplicates":
            k = QComboBox()
            k.addItems(["first", "last"])
            k.setCurrentText(p.get("keep", "first"))
            self.widgets["keep"] = k
            self._row("Keep", k)
        self._last_op = op

    def result(self) -> dict:
        op = self.op.currentText()
        w = self.widgets
        def val(k, d=None):
            x = w.get(k)
            if x is None:
                return d
            if hasattr(x, "currentText"):
                return x.currentText()
            if hasattr(x, "isChecked"):
                return x.isChecked()
            return x.text()
        params: dict = {}
        if op == "trim":
            m = val("mode", "both")
            if m != "both":
                params["mode"] = m
            if val("collapse_inner", False):
                params["collapse_inner"] = True
        elif op == "change_case":
            params = {"case": val("case", "upper")}
        elif op == "find_replace":
            params = {"find": val("find", ""), "replace": val("replace", ""), "regex": bool(val("regex", False)),
                      "whole_cell": bool(val("whole_cell", True)), "case_sensitive": bool(val("case_sensitive", True))}
        elif op == "normalize_number":
            params = {"output_type": val("output_type", "decimal")}
        elif op == "normalize_date":
            if val("dayfirst", False):
                params = {"dayfirst": True}
        elif op == "map_codes":
            params = {"domain": val("domain", "country")}
        elif op == "fill_defaults":
            params = {"fill_value": val("fill_value", "")}
        elif op == "drop_duplicates":
            # subset = current column if set, else None (whole row)
            col = self.col.currentText() if self.col.isEnabled() else ""
            params = {"keep": val("keep", "first")}
            if col:
                params["subset"] = [col]
        col = self.col.currentText() if op != "drop_duplicates" else None
        # drop_duplicates stores subset instead of column
        if op == "drop_duplicates":
            col = None
        return {"op": op, "column": col, "params": params}
