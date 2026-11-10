"""Setup modal: AI endpoint + model + key + theme."""
from PySide6.QtWidgets import (
    QDialog, QVBoxLayout, QFormLayout, QLineEdit, QComboBox,
    QDialogButtonBox, QLabel, QPushButton, QHBoxLayout, QMessageBox
)

from app.core.ai_assist import DEFAULT_BASE_URL, DEFAULT_MODEL, AiSettings, test_connection
from app.core.settings import Config


class SettingsDialog(QDialog):
    def __init__(self, parent, cfg: Config):
        super().__init__(parent)
        self.setWindowTitle("Setup")
        self.setMinimumWidth(480)
        lay = QVBoxLayout(self)
        form = QFormLayout()

        self.key = QLineEdit(cfg.get("M3_AI_API_KEY", ""))
        self.key.setEchoMode(QLineEdit.Password)
        self.key.setPlaceholderText("paste Mimo token — stored locally only")
        form.addRow("AI key", self.key)

        self.base = QLineEdit(cfg.get("M3_AI_BASE_URL", ""))
        self.base.setPlaceholderText(DEFAULT_BASE_URL)
        form.addRow("AI base URL", self.base)

        self.model = QComboBox()
        self.model.setEditable(True)
        for m in [DEFAULT_MODEL, cfg.get("M3_AI_MODEL", "")]:
            if m and self.model.findText(m) < 0:
                self.model.addItem(m)
        self.model.setCurrentText(cfg.get("M3_AI_MODEL", DEFAULT_MODEL))
        form.addRow("AI model", self.model)

        self.theme = QComboBox()
        self.theme.addItems(["system", "light", "dark"])
        self.theme.setCurrentText(cfg.get("theme", "system"))
        form.addRow("Theme", self.theme)

        lay.addLayout(form)

        hint = QLabel("Key + URL stay on this machine (.settings.json). Only headers + samples go to AI, never full files.")
        hint.setWordWrap(True)
        lay.addWidget(hint)

        trow = QHBoxLayout()
        b_test = QPushButton("Test AI")
        b_test.clicked.connect(self._test)
        self.test_lbl = QLabel("")
        trow.addWidget(b_test)
        trow.addWidget(self.test_lbl, 1)
        lay.addLayout(trow)

        btns = QDialogButtonBox(QDialogButtonBox.Ok | QDialogButtonBox.Cancel)
        btns.accepted.connect(self.accept)
        btns.rejected.connect(self.reject)
        lay.addWidget(btns)

    def typed_settings(self) -> AiSettings:
        """The values as typed, without saving anything."""
        return AiSettings(
            base_url=self.base.text().strip() or DEFAULT_BASE_URL,
            model=self.model.currentText().strip() or DEFAULT_MODEL,
            api_key=self.key.text().strip(),
        )

    def _test(self):
        try:
            out = test_connection(self.typed_settings())
            self.test_lbl.setText(f"OK: {out[:80]}")
        except Exception as e:
            self.test_lbl.setText(f"Failed: {e}"[:300])
            QMessageBox.warning(self, "AI test failed", str(e)[:1000])

    def result_cfg(self) -> dict:
        return {
            "M3_AI_API_KEY": self.key.text().strip(),
            "M3_AI_BASE_URL": self.base.text().strip() or DEFAULT_BASE_URL,
            "M3_AI_MODEL": self.model.currentText().strip() or DEFAULT_MODEL,
            "theme": self.theme.currentText(),
        }
