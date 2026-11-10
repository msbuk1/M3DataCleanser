import json
import pathlib

from app.core.ai_assist import AiSettings, ai_settings, is_configured
from app.core.settings import Config


def write(path, data):
    path.write_text(json.dumps(data), encoding="utf-8")
    return path


def make(tmp_path, data=None, environ=None):
    path = tmp_path / ".settings.json"
    if data is not None:
        write(path, data)
    return Config(path, environ if environ is not None else {})


def test_defaults_without_a_file(tmp_path):
    cfg = make(tmp_path)

    assert cfg.get("theme") == "system"
    assert cfg.get("M3_AI_MODEL") == "mimo-v2.6-pro"


def test_file_values_are_read(tmp_path):
    cfg = make(tmp_path, {"theme": "dark", "M3_AI_API_KEY": "secret"})

    assert cfg.get("theme") == "dark"
    assert cfg.get("M3_AI_API_KEY") == "secret"


def test_environment_overrides_the_file(tmp_path):
    cfg = make(tmp_path, {"theme": "dark"}, {"theme": "light"})

    assert cfg.get("theme") == "light"


def test_unknown_key_returns_the_fallback(tmp_path):
    assert make(tmp_path).get("nope", "x") == "x"


def test_update_persists_and_never_blanks_a_saved_key(tmp_path):
    cfg = make(tmp_path, {})
    cfg.update({"M3_AI_API_KEY": "secret", "theme": "dark"})

    cfg.update({"M3_AI_API_KEY": "", "theme": "light"})

    data = json.loads((tmp_path / ".settings.json").read_text(encoding="utf-8"))
    assert data["M3_AI_API_KEY"] == "secret"
    assert data["theme"] == "light"


def test_update_does_not_write_the_environment(tmp_path):
    environ = {}
    cfg = Config(tmp_path / ".settings.json", environ)

    cfg.update({"M3_AI_API_KEY": "secret"})

    assert environ == {}


def test_saved_key_is_visible_on_the_next_launch(tmp_path):
    """The bug: a key on disk used to read as unset after a restart."""
    path = tmp_path / ".settings.json"
    Config(path, {}).update({"M3_AI_API_KEY": "secret"})

    fresh = Config(path, {})  # a new process

    assert is_configured(fresh)
    assert ai_settings(fresh).api_key == "secret"


def test_ai_settings_uses_the_configured_url_and_model(tmp_path):
    cfg = make(
        tmp_path,
        {"M3_AI_BASE_URL": "https://ai.example/v1", "M3_AI_MODEL": "m", "M3_AI_API_KEY": "k"},
    )

    settings = ai_settings(cfg)

    assert settings.endpoint == "https://ai.example/v1/chat/completions"
    assert settings.model == "m"


def test_endpoint_strips_a_trailing_slash():
    assert AiSettings("https://x/v1/", "m", "k").endpoint == "https://x/v1/chat/completions"


def test_recent_files_keep_newest_existing_and_unique(tmp_path):
    paths = []
    for i in range(12):
        path = tmp_path / f"f{i}.csv"
        path.write_text("x", encoding="utf-8")
        paths.append(str(path))
    cfg = Config(tmp_path / ".settings.json", {})
    for path in paths:
        cfg.push_recent(path)

    cfg.push_recent(paths[0])  # re-open an old file

    recent = cfg.recent_files()
    assert len(recent) == 10
    assert recent[0] == paths[0]
    assert len(set(recent)) == 10
    assert paths[3] in recent
    assert paths[2] not in recent


def test_recent_files_drop_missing_paths(tmp_path):
    missing = str(tmp_path / "gone.csv")
    present = tmp_path / "here.csv"
    present.write_text("x", encoding="utf-8")
    cfg = make(tmp_path, {"recent_files": [missing, str(present)]})

    assert cfg.recent_files() == [str(present)]


def test_recent_files_are_capped_when_read(tmp_path):
    present = tmp_path / "a.csv"
    present.write_text("x", encoding="utf-8")
    cfg = make(tmp_path, {"recent_files": [str(present)] * 20})

    assert len(cfg.recent_files()) == 10
