"""Real firmware tests always create their own disposable device."""

import sys
from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path

import pytest

import velalab


def pytest_addoption(parser: pytest.Parser) -> None:
    parser.addoption("--velalab-root", type=Path, help="VelaLab installation to test")
    parser.addoption(
        "--watch-board",
        default="q63",
        help="Device preset for initialization, Pressure Lab or Fix Lab",
    )
    parser.addoption("--watch-version", help="Stock OTA version for --watch-board")
    parser.addoption("--watch-ota", type=Path, help="Full stock OTA matching the watch preset")
    parser.addoption(
        "--relay-rpk", type=Path, help="RPK built from emulator/examples/xring_relay_app"
    )
    parser.addoption(
        "--gnss-rpk", type=Path, help="RPK built from emulator/examples/xring_gnss_app"
    )
    parser.addoption("--n66-ota", type=Path, help="Local n66@3.1.32 full stock OTA")
    parser.addoption(
        "--light-rpk", type=Path, help="Optional RPK built from emulator/examples/light_app"
    )


@pytest.fixture(scope="module")
def instance(
    pytestconfig: pytest.Config, tmp_path_factory: pytest.TempPathFactory
) -> Iterator[velalab.Device]:
    with disposable(pytestconfig, tmp_path_factory, "n66", "--n66-ota") as device:
        yield device


@pytest.fixture
def development_device(
    pytestconfig: pytest.Config, tmp_path_factory: pytest.TempPathFactory
) -> Iterator[velalab.Device]:
    board = pytestconfig.getoption("--watch-board")
    assert isinstance(board, str)
    with disposable(pytestconfig, tmp_path_factory, board, "--watch-ota") as device:
        yield device


@pytest.fixture
def gnss_rpk(pytestconfig: pytest.Config) -> Path:
    rpk = pytestconfig.getoption("--gnss-rpk")
    if not isinstance(rpk, Path):
        pytest.skip("requires --gnss-rpk and --watch-ota")
    return rpk


@pytest.fixture
def relay(
    pytestconfig: pytest.Config, tmp_path_factory: pytest.TempPathFactory
) -> Iterator[tuple[velalab.Device, Path]]:
    app = pytestconfig.getoption("--relay-rpk")
    if app is None:
        pytest.skip("requires --relay-rpk and --watch-ota")
    board = pytestconfig.getoption("--watch-board")
    assert isinstance(board, str)
    with disposable(pytestconfig, tmp_path_factory, board, "--watch-ota") as device:
        yield device, app


@contextmanager
def disposable(
    pytestconfig: pytest.Config, tmp_path_factory: pytest.TempPathFactory, board: str, option: str
) -> Iterator[velalab.Device]:
    root = pytestconfig.getoption("--velalab-root")
    ota = pytestconfig.getoption(option)
    if root is None or ota is None:
        pytest.skip(f"requires --velalab-root and {option}")
    suffix = ".exe" if sys.platform == "win32" else ""
    host = velalab.Host.from_paths(
        worker=root / "libexec" / ("velalab-emulator" + suffix),
        qemu=root / "libexec" / "qemu" / ("qemu-system-arm" + suffix),
        instances=tmp_path_factory.mktemp("instances"),
    )
    version = pytestconfig.getoption("--watch-version") if option == "--watch-ota" else None
    device = host.create(
        board, "pytest", version=version, ota=ota, debug_service="enabled", setup="zh_CN"
    )
    try:
        yield device
    finally:
        if device.status().device.running:
            device.stop()
        device.delete()
