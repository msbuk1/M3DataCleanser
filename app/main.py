import sys
from PySide6.QtWidgets import QApplication
from app.ui.main_window import MainWindow


def main():
    app = QApplication(sys.argv)
    try:
        from app.core.settings import load
        from app.ui.main_window import apply_theme
        apply_theme(app, load().get("theme", "system"))
    except Exception:
        pass
    w = MainWindow()
    w.show()
    sys.exit(app.exec())


if __name__ == "__main__":
    main()
