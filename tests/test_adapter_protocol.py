import json
import subprocess
import sys
from pathlib import Path

import openpyxl

ADAPTER = Path(__file__).resolve().parents[1] / "python_adapter" / "adapter.py"


def start_adapter():
    return subprocess.Popen(
        [sys.executable, str(ADAPTER)],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
    )


def send(process, request):
    process.stdin.write(json.dumps(request) + "\n")
    process.stdin.flush()
    return json.loads(process.stdout.readline())


def stop(process):
    process.stdin.close()
    assert process.wait(timeout=10) == 0
    process.stdout.close()
    process.stderr.close()


def test_ping_and_unsupported_operation_keep_the_protocol_alive(tmp_path: Path):
    process = start_adapter()
    try:
        assert send(process, {"id": "ping-1", "op": "ping"}) == {
            "id": "ping-1",
            "ok": True,
            "result": {"ready": True},
        }
        failure = send(process, {"id": "bad-1", "op": "no_such_op"})
        assert failure["id"] == "bad-1"
        assert failure["ok"] is False
        assert "unsupported operation" in failure["error"]

        source = tmp_path / "source.csv"
        source.write_text("CODE,NAME\n001,Åsa\n", encoding="utf-8")
        table = tmp_path / "table.parquet"
        result = send(
            process,
            {
                "id": "read-1",
                "op": "read_table",
                "path": str(source),
                "output_path": str(table),
            },
        )
        assert result["ok"] is True
        assert result["result"]["row_count"] == 1
        assert table.is_file()
    finally:
        stop(process)


def test_invalid_json_returns_an_error_without_stopping(tmp_path: Path):
    process = start_adapter()
    try:
        process.stdin.write("not json\n")
        process.stdin.flush()
        failure = json.loads(process.stdout.readline())
        assert failure["ok"] is False
        assert "invalid JSON" in failure["error"]

        assert send(process, {"id": "ping-2", "op": "ping"})["ok"] is True
    finally:
        stop(process)


def test_xlsx_reads_through_the_protocol(tmp_path: Path):
    source = tmp_path / "source.xlsx"
    workbook = openpyxl.Workbook()
    sheet = workbook.active
    sheet.title = "Items"
    sheet.append(["CODE", "NAME"])
    sheet.append(["001", "Åsa"])
    workbook.save(source)
    table = tmp_path / "table.parquet"

    process = start_adapter()
    try:
        result = send(
            process,
            {
                "id": "read-xlsx",
                "op": "read_table",
                "path": str(source),
                "output_path": str(table),
            },
        )
        assert result["ok"] is True
        assert result["result"]["source_type"] == "xlsx"
        assert result["result"]["sheet"] == "Items"
        assert table.is_file()
    finally:
        stop(process)
