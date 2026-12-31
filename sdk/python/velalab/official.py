"""Xiaomi SDK images, distinct from stock firmware devices and Guest Tools."""

from __future__ import annotations

from base64 import b64decode
from pathlib import Path
from typing import Any, Final, Literal, TypedDict

from . import _native
from ._calls import AsyncView, Request, asynchronous, nothing, operation
from ._types import LocalPath
from .errors import ErrorCode, OperationError, VelaError

Report = dict[str, Any]


class OfficialScreen(TypedDict, total=False):
    shape: Literal["circle", "rect", "pill-shaped"]
    width: int
    height: int
    density: int
    radius: int
    flavor: Literal["watch", "band"]


class OfficialHost:
    def __init__(self, root: LocalPath):
        self._root = Path(root).resolve()

    @property
    def aio(self) -> AsyncOfficialHost:
        return AsyncOfficialHost(self)

    @operation
    def presets(self) -> Request[Report]:
        """Return images with their recommended runtime, runtime versions and DPI choices."""
        return Request(_native.official_request(self._root, {"action": "presets"}, None), dict)

    @operation
    def devices(self) -> Request[list[Report]]:
        """Return one row per device, with name and error for unreadable entries."""
        return Request(_native.official_request(self._root, {"action": "list"}, None), list)

    def device(self, name: str) -> OfficialDevice:
        """Address an official SDK device by its persistent name."""
        return OfficialDevice(self._root, name)

    @operation
    def create(
        self,
        name: str,
        image: str,
        *,
        display_name: str | None = None,
        runtime: str | None = None,
        screen: OfficialScreen | None = None,
    ) -> Request[OfficialDevice]:
        """Choose image as id@date. The runtime is selected automatically if omitted."""
        args = {
            "action": "create",
            "name": name,
            "image": image,
            "display_name": display_name,
            "runtime": runtime,
            "screen": screen,
        }
        return Request(
            _native.official_request(self._root, args, None), lambda _: self.device(name)
        )


class OfficialDevice:
    def __init__(self, root: Path, name: str):
        self._root, self.name = root, name

    @property
    def aio(self) -> AsyncOfficialDevice:
        return AsyncOfficialDevice(self)

    def _task(self, action: str, **args: Any) -> _native.Task:
        return _native.official_request(
            self._root, dict(action=action, name=self.name, **args), None
        )

    def _session(self, status: Report) -> OfficialSession:
        if not status.get("session"):
            raise VelaError(OperationError(ErrorCode.INSTANCE_NOT_RUNNING, "官方设备未运行"))
        return OfficialSession(self, status["session"])

    @operation
    def status(self) -> Request[Report]:
        return Request(self._task("status"), dict)

    @operation
    def start(self, *, wait: bool = True) -> Request[OfficialSession]:
        return Request(self._task("start", wait=wait), self._session)

    @operation
    def session(self) -> Request[OfficialSession]:
        """Attach to an existing run without starting the emulator."""
        return Request(self._task("status"), self._session)

    @operation
    def stop(self, *, force: bool = False) -> Request[None]:
        return Request(self._task("kill" if force else "stop"), nothing)

    @operation
    def delete(self) -> Request[None]:
        return Request(self._task("delete"), nothing)


class OfficialSession:
    """Operations stay bound to the same run, including across UI restarts."""

    def __init__(self, device: OfficialDevice, token: str):
        self.device, self._token = device, token

    @property
    def aio(self) -> AsyncOfficialSession:
        return AsyncOfficialSession(self)

    def _task(self, action: str, **args: Any) -> _native.Task:
        request = dict(action=action, name=self.device.name, **args)
        return _native.official_request(self.device._root, request, self._token)

    @operation
    def pause(self) -> Request[Report]:
        return Request(self._task("pause"), dict)

    @operation
    def resume(self) -> Request[Report]:
        return Request(self._task("resume"), dict)

    @operation
    def screenshot(self) -> Request[bytes]:
        """Return a PNG."""
        return Request(self._task("screenshot"), lambda frame: b64decode(frame["png"]))

    @operation
    def logs(self, *, cursor: int | None = None, limit: int = 100) -> Request[Report]:
        """Read at most limit entries. Continue from the cursor returned by the last page."""
        return Request(self._task("logs", cursor=cursor, limit=limit), dict)

    @operation
    def shell(self, command: str) -> Request[Report]:
        return Request(self._task("shell", command=command), dict)

    @operation
    def tap(self, x: int, y: int, *, duration_ms: int = 120) -> Request[None]:
        return Request(self._task("tap", x=x, y=y, duration_ms=duration_ms), nothing)

    @operation
    def swipe(
        self,
        start: tuple[int, int],
        end: tuple[int, int],
        *,
        duration_ms: int = 300,
        steps: int = 12,
    ) -> Request[None]:
        return Request(
            self._task("swipe", **{"from": start}, to=end, duration_ms=duration_ms, steps=steps),
            nothing,
        )

    @operation
    def press(self, key: int | str, *, duration_ms: int = 120) -> Request[None]:
        return Request(self._task("press", key=key, duration_ms=duration_ms), nothing)

    @operation
    def install(self, path: LocalPath) -> Request[Report]:
        return Request(self._task("install", path=str(Path(path).resolve())), dict)

    @operation
    def launch(self, package: str) -> Request[Report]:
        return Request(self._task("launch", package=package), dict)

    @operation
    def stop_app(self, package: str) -> Request[Report]:
        return Request(self._task("stop_app", package=package), dict)

    @operation
    def inspect(self, package: str) -> Request[Report]:
        """Launch a debuggable quick app and connect the official Inspector."""
        return Request(self._task("inspect", package=package), dict)

    @operation
    def tree(self) -> Request[list[Report]]:
        """Return DOM elements from the connected Inspector."""
        return Request(self._task("tree"), list)

    @operation
    def heap(self) -> Request[Report]:
        return Request(self._task("heap"), dict)

    @operation
    def detach(self) -> Request[None]:
        return Request(self._task("detach"), nothing)


class AsyncOfficialHost(AsyncView[OfficialHost]):
    presets: Final = asynchronous(OfficialHost.presets)
    devices: Final = asynchronous(OfficialHost.devices)
    create: Final = asynchronous(OfficialHost.create)


class AsyncOfficialDevice(AsyncView[OfficialDevice]):
    status: Final = asynchronous(OfficialDevice.status)
    start: Final = asynchronous(OfficialDevice.start)
    session: Final = asynchronous(OfficialDevice.session)
    stop: Final = asynchronous(OfficialDevice.stop)
    delete: Final = asynchronous(OfficialDevice.delete)


class AsyncOfficialSession(AsyncView[OfficialSession]):
    pause: Final = asynchronous(OfficialSession.pause)
    resume: Final = asynchronous(OfficialSession.resume)
    screenshot: Final = asynchronous(OfficialSession.screenshot)
    logs: Final = asynchronous(OfficialSession.logs)
    shell: Final = asynchronous(OfficialSession.shell)
    tap: Final = asynchronous(OfficialSession.tap)
    swipe: Final = asynchronous(OfficialSession.swipe)
    press: Final = asynchronous(OfficialSession.press)
    install: Final = asynchronous(OfficialSession.install)
    launch: Final = asynchronous(OfficialSession.launch)
    stop_app: Final = asynchronous(OfficialSession.stop_app)
    inspect: Final = asynchronous(OfficialSession.inspect)
    tree: Final = asynchronous(OfficialSession.tree)
    heap: Final = asynchronous(OfficialSession.heap)
    detach: Final = asynchronous(OfficialSession.detach)
