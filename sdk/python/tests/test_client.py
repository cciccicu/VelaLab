import asyncio
import importlib
import inspect
import pkgutil
from pathlib import Path
from typing import get_type_hints

import pytest

import velalab as vela
from velalab.status import DeviceIssue


def test_public_annotations_are_resolvable() -> None:
    # Notebooks and schema generators resolve annotations at runtime. An
    # import available only to the static checker is insufficient here.
    for item in pkgutil.iter_modules(vela.__path__):
        if item.name.startswith("_"):
            continue
        module = importlib.import_module(f"velalab.{item.name}")
        for name, cls in inspect.getmembers(module, inspect.isclass):
            if name.startswith("_") or cls.__module__ != module.__name__:
                continue
            get_type_hints(cls)
            for attr, member in vars(cls).items():
                if attr.startswith("_") and attr != "__init__":
                    continue
                if isinstance(member, property):
                    member = member.fget
                if inspect.isfunction(member):
                    get_type_hints(member)
                    assert "Request[" not in str(inspect.signature(member))


@pytest.fixture
def host(tmp_path: Path) -> vela.Host:
    return vela.Host.from_paths(
        worker=tmp_path / "worker", qemu=tmp_path / "qemu", instances=tmp_path / "instances"
    )


def test_model_catalog() -> None:
    presets = vela.models(details=True)
    assert {m.board for m in vela.models()} == {m.primary for m in presets}
    assert len({m.board for m in presets}) == len(presets)
    assert vela.model("xmb9").board == "n66"
    assert vela.model("xmb10nfc").board == "o66nfc"
    assert vela.model("o66gl") in vela.model("o66").variants
    for m in presets:
        assert m.default_version == m.versions[0]
        assert m.versions == tuple(f.version for f in m.firmware)
        assert all(
            (f.url == "") if m.local_firmware_only else f.url.startswith("https://")
            for f in m.firmware
        )
        width, height = m.screen
        assert m.visible_span(height // 2) == range(width)
        assert not m.visible_span(height)
        assert m.visible_span(0) == m.visible_span(height - 1)
        assert m.supports("power")
        for capability in m.hardware:
            assert m.capability(capability.kind) is capability
    assert all(m.local_firmware_only for m in vela.model("r66").variants)
    assert not vela.model("q66").local_firmware_only
    assert vela.model("n66").screen == (192, 490)
    assert vela.model("o62m").supports("gnss")
    assert all(
        vela.model(board).crown for board in ("o63", "q63", "p65", "p65gl", "p62", "n62s", "o65")
    )
    assert not vela.model("n66").crown
    assert 0 not in vela.model("q63").visible_span(0)
    with pytest.raises(vela.VelaError, match="unknown") as caught:
        vela.model("unknown")
    assert caught.value.code == "invalid_argument"


def test_logical_and_physical_coordinates() -> None:
    watch = vela.model("p62")
    assert watch.screen_point(240, 389, rotation=180) == (239, 90)
    band = vela.model("n66")
    assert band.capability("gnss") is None
    assert band.screen_point(91, 314, rotation=0) == (91, 314)
    assert band.screen_point(489, 191, rotation=90) == (0, 489)
    assert band.screen_point(489, 191, rotation=270) == (191, 0)
    with pytest.raises(ValueError, match="outside"):
        band.screen_point(490, 0, rotation=90)


def test_empty_and_damaged_instances(host: vela.Host, tmp_path: Path) -> None:
    assert host.devices() == []
    (tmp_path / "instances" / "broken").mkdir(parents=True)
    (tmp_path / "instances" / ".stage").mkdir()
    (issue,) = host.devices()
    assert isinstance(issue, DeviceIssue)
    assert issue.instance == "broken"
    assert issue.error.code is vela.ErrorCode.INSTANCE_NOT_FOUND
    with pytest.raises(vela.VelaError) as caught:
        host.device("../other")
    assert caught.value.code == "invalid_instance_name"
    assert caught.value.guest_errno is None


async def test_independent_calls(host: vela.Host) -> None:
    assert await asyncio.gather(*(host.aio.devices() for _ in range(20))) == [[]] * 20
    with pytest.raises(vela.VelaError) as caught:
        await host.aio.device("absent")
    assert caught.value.code == "instance_not_found"
    assert inspect.iscoroutinefunction(host.aio.create)
    assert inspect.signature(host.create) == inspect.signature(host.aio.create)
    assert inspect.signature(host.create).return_annotation == "Device"
    assert host.devices() == []


def test_explicit_paths_and_environment(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    (tmp_path / "data" / "instances" / "missing").mkdir(parents=True)
    monkeypatch.setenv("VELALAB_HOME", str(tmp_path / "data"))
    assert vela.Host(tmp_path).devices()[0].instance == "missing"
    monkeypatch.setenv("PATH", "")
    with pytest.raises(FileNotFoundError, match="Host"):
        vela.Host()


async def test_offline_helpers() -> None:
    instant = await vela.offline.aio.parse_time("2026-11-01T09:30:12+08:00")
    assert instant.isoformat() == "2026-11-01T09:30:12+08:00"
    with pytest.raises(vela.VelaError) as bad:
        vela.offline.parse_time("25:60")
    assert bad.value.code == "invalid_argument"
    assert vela.offline.uart_faults("ordinary line") == []
    (fault,) = vela.offline.uart_faults("PANIC!!! test\n")
    assert fault.reason == "PANIC!!! test" and fault.registers is None
    with pytest.raises(vela.VelaError):
        await vela.offline.aio.firmware_bindings("n66", "3.1.32", b"bad image")


def test_quickapp_trace_keeps_original_locations() -> None:
    message = (
        "===Error:=== page's lifecycle hook function onShow executed error:  TypeError: not a function\n"
        "    at start (@aiot/index:204)\n"
        "    at apply (native)\n"
        "    at <anonymous> (@aiot/framework)\n"
        "    at onShow (file:///pages/index.js:220:8)\n"
        "    at C:\\work\\app.js:8:2\n"
        "    at /pages/main.ux:55"
    )
    e = vela.LogEntry("12/29 14:05:45", 103, None, "ap", "quickapp", message, True)
    start, native, anonymous, show, windows, main = e.stack
    assert (start.function, start.source, start.line, start.column) == (
        "start",
        "@aiot/index",
        204,
        None,
    )
    assert native.native and native.function == "apply" and native.source is None
    assert anonymous.source == "@aiot/framework" and anonymous.line is None
    assert (show.source, show.line, show.column) == ("file:///pages/index.js", 220, 8)
    assert windows.source == r"C:\work\app.js" and windows.column == 2
    assert main.source == "/pages/main.ux" and main.line == 55 and main.column is None
    assert native.text == "    at apply (native)" and e.message == message
