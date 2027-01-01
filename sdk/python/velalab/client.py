"""The three ownership scopes: installation, persistent instance and one running session."""

from __future__ import annotations

import shutil
import sys
from collections.abc import Iterable
from dataclasses import asdict
from datetime import datetime
from pathlib import Path
from typing import Any, Final, Literal

from . import _native
from .official import OfficialHost
from .storage import AsyncPartition, Partition, ResetResult
from ._calls import AsyncView, Request, asynchronous, nothing, operation
from ._types import ArtifactSource, LocalPath, source
from .apps import Apps, AsyncApps
from .audio import AsyncAudio, Audio
from .canopus import AsyncCanopus, Canopus
from .companion import AsyncCompanion, Companion
from .deploy import Batch
from .display import Frame, Screenshot, WidgetTree
from .guest import AsyncFiles, Files, Terminal
from .hardware import AsyncHardware, Hardware
from .inputs import InputAction, Touch, WakeResult, _action
from .interconnect import AsyncInterconnect, Interconnect
from .logs import LogBatch, LogCursor, LogSource
from .peripherals import AsyncOptical, DisplayStatus, HapticStatus, Optical, Peripherals
from .presets import Button, Model, model
from .receipts import InputStep, Installation, ResourceKind
from .settings import AsyncSettings, Catalog, Settings
from .status import (
    DebugService,
    DeviceConfig,
    DeviceInfo,
    DeviceIssue,
    FaultReport,
    GuestDiagnostics,
    GuestInfo,
    GuestStorage,
    GuestTasks,
    HostLogs,
    HostResources,
    InstanceIdentity,
    Overview,
    Started,
    Status,
    Stopped,
    _devices,
    _status,
)
from .streams import LatestSubscription, Subscription
from .watchfaces import AsyncWatchfaces, Watchfaces


def _installation() -> Path:
    if sys.platform == "win32":
        import winreg

        def registered(name: str) -> Path | None:
            try:
                with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\VelaLab") as key:
                    root = Path(winreg.QueryValueEx(key, name)[0])
            except (FileNotFoundError, PermissionError):
                return None
            return root if (root / "libexec" / "velalab-emulator.exe").is_file() else None

        installed = registered("InstallRoot")
        if installed:
            return installed

    program = shutil.which("velalab")
    if program:
        return Path(program).resolve().parent.parent
    if sys.platform == "win32":
        development = registered("DevelopmentRoot")
        if development:
            return development
    raise FileNotFoundError("Install VelaLab Core or pass Host(root) with its installation directory")


class Host:
    """Locate the installed VelaLab Core or explicitly select an installation."""

    def __init__(self, root: LocalPath | None = None):
        if root is None:
            root = _installation()
        self._native = _native.Host(root)
        self.official = OfficialHost(root)

    @classmethod
    def from_paths(cls, *, worker: LocalPath, qemu: LocalPath, instances: LocalPath) -> Host:
        """Use explicit host executables and instance directory, overriding path defaults."""
        host = cls.__new__(cls)
        host._native = _native.Host.from_paths(worker, qemu, instances)
        host.official = OfficialHost(Path(worker).resolve().parent.parent)
        return host

    @property
    def aio(self) -> AsyncHost:
        return AsyncHost(self)

    @operation
    def firmware_cache(self) -> Request[dict[str, Any]]:
        """Group cached downloads by filename, including all associated board versions."""
        return Request(self._native.firmware_cache(), dict)

    @operation
    def remove_cached_firmware(self, board: str, version: str) -> Request[dict[str, Any]]:
        """Remove only a verified managed download, shared across any matching boards."""
        return Request(self._native.remove_cached_firmware(board, version), dict)

    @operation
    def devices(self) -> Request[list[DeviceInfo | DeviceIssue]]:
        """List every non-hidden instance, retaining individual open errors."""
        return Request(self._native.devices(), _devices)

    @operation
    def device(self, name: str) -> Request[Device]:
        """Open a persistent instance without connecting, starting or restarting it."""
        return Request(self._native.device(name), Device)

    @operation
    def create(
        self,
        board: str,
        name: str,
        *,
        version: str | None = None,
        ota: LocalPath | None = None,
        display_name: str | None = None,
        debug_service: DebugService | None = None,
        setup: str | None = None,
    ) -> Request[Device]:
        """Create a stopped instance by board code or AstroBox ID. Shared IDs select the standard board.

        Omit ota to use the cache or download the full OTA.

        setup='zh_CN' authorizes initial virtual pairing and development setup when
        debug_service='enabled'. The default keeps confirmation manual.
        """
        update = _native.Update(display_name, debug_service, setup, False)
        return Request(self._native.create(board, name, version, ota, update), Device)

    @operation
    def deploy(
        self,
        path: LocalPath,
        instances: Iterable[str],
        *,
        kind: ResourceKind,
        if_changed: bool = False,
    ) -> Request[Batch]:
        """Inspect one file, bind all targets, then deploy in order. Check Batch.failed.

        Each device retains its own outcome. No target is created, started or restarted.
        """
        names = [instances] if isinstance(instances, str) else list(instances)
        return Request(self._native.deploy(kind, path, names, if_changed), Batch._read)


class Device:
    """A persistent instance. Deletion and recreation invalidate this handle."""

    def __init__(self, native: _native.Device):
        self._native = native
        self.instance: str = native.instance
        self.identity: InstanceIdentity = InstanceIdentity(**native.identity())
        self.model: Model = model(self.identity.board)

    def __repr__(self) -> str:
        return f"<Device {self.instance!r} {self.model.board}@{self.identity.version}>"

    @property
    def aio(self) -> AsyncDevice:
        return AsyncDevice(self)

    @operation
    def config(self) -> Request[DeviceConfig]:
        """Read saved configuration, which can differ from this boot's options."""
        return Request(self._native.config(), DeviceConfig._read)

    @operation
    def settings_catalog(self) -> Request[Catalog]:
        """List this firmware's settings without starting the device or connecting to it."""
        return Request(self._native.settings_catalog(), Catalog._read)

    @operation
    def update_config(
        self,
        *,
        display_name: str | None = None,
        debug_service: DebugService | None = None,
        setup: str | None = None,
        clear_setup: bool = False,
    ) -> Request[DeviceConfig]:
        """Configure a stopped instance. Omitted settings stay unchanged.

        Disabling preserves setup authorization. Removing the service clears it.
        """
        update = _native.Update(display_name, debug_service, setup, clear_setup)
        return Request(self._native.update_config(update), DeviceConfig._read)

    def partition(self, name: str, *, romfs: bool = False) -> Partition:
        """Select a partition for offline work. File operations require the instance to be stopped."""
        return Partition(self._native, name, romfs)

    @operation
    def clone_to(self, name: str, *, display_name: str | None = None) -> Request[InstanceIdentity]:
        """Copy a stopped instance and its writable storage to a new instance."""
        return Request(self._native.clone_to(name, display_name), lambda row: InstanceIdentity(**row))

    @operation
    def factory_reset(self, *, ota: LocalPath | None = None) -> Request[ResetResult]:
        """Erase the stopped instance and rebuild from the selected local firmware."""
        return Request(self._native.factory_reset(ota), lambda row: ResetResult(InstanceIdentity(**row[0]), row[1]))

    @operation
    def canopus_development(self, /, action: str, **options: Any) -> Request[dict[str, Any]]:
        """Execute a development action. On failure VelaError.report holds completed stages and receipts."""
        return Request(self._native.canopus_development({"action": action, **options}), dict)

    @operation
    def delete(self) -> Request[None]:
        """Permanently delete this stopped instance, including its saved state."""
        return Request(self._native.delete(), nothing)

    @operation
    def session(self) -> Request[Session]:
        """Attach to the current run. A restart always requires another explicit attachment."""
        return Request(self._native.session(), lambda handle: Session(self, handle))

    @operation
    def start(
        self, *, wait: bool = True, timeout: float | None = None, debug: bool = False
    ) -> Request[Started]:
        """Start a stopped device. debug opens GDB and UART for this run only.

        wait includes configured Guest Tools checks. timeout is a positive number
        of host seconds after launch. A timeout leaves the emulator running.
        """
        return Request(self._native.start(None, wait, timeout, debug), Started._read)

    @operation
    def restart(
        self,
        *,
        force: bool = False,
        wait: bool = True,
        timeout: float | None = None,
        debug: bool = False,
    ) -> Request[Started]:
        """Stop if running, then start. force kills the old QEMU process and risks lost writes."""
        return Request(self._native.start(force, wait, timeout, debug), Started._read)

    @operation
    def stop(self, *, force: bool = False) -> Request[Stopped]:
        """Request a host-side stop. Use force only to kill an unresponsive QEMU process."""
        return Request(self._native.stop(force), lambda result: Stopped(**result))

    @operation
    def status(self) -> Request[Status]:
        """Read current or last-run status without waking or reconnecting."""
        return Request(self._native.status(), _status)

    @operation
    def subscribe_status(self) -> Request[LatestSubscription[Status]]:
        """Follow this instance across stops and restarts, including exit records."""
        return Request(
            self._native.subscribe_status(), lambda stream: LatestSubscription(stream, _status)
        )

    @operation
    def overview(
        self,
        *,
        tasks: bool = False,
        registers: bool = False,
        gdb_script: bool = False,
        storage: str | None = None,
    ) -> Request[Overview]:
        """Collect diagnostics and per-component issues. storage is an optional guest path."""
        return Request(self._native.overview(tasks, registers, gdb_script, storage), Overview._read)

    @operation
    def faults(self) -> Request[FaultReport]:
        """Read the last reset, UART failures and live registers independently of Guest Tools."""
        return Request(self._native.faults(), FaultReport._read)

    @operation
    def read_log(
        self,
        source: LogSource = "quickapp",
        *,
        lines: int = 100,
        errors_only: bool = False,
        cursor: LogCursor | None = None,
    ) -> Request[LogBatch]:
        """Read live guest logs when available, or a saved snapshot. Continuation requires a live guest.

        Request 1..500 entries. Preserve the returned cursor even when no entries match.
        errors_only uses the firmware log parser, including JS exceptions at INFO level.
        """
        return Request(
            self._native.read_log(source, lines, errors_only, asdict(cursor) if cursor else None),
            lambda row: LogBatch._read(source, row),
        )

    @operation
    def logs(self, lines: int = 100) -> Request[HostLogs]:
        """Tail host QEMU, companion and device UART output, including after a stop."""

        def decode(row: dict[str, Any]) -> HostLogs:
            return HostLogs(path=Path(row.pop("path")), **row)

        return Request(self._native.logs(lines), decode)


class Session:
    """One Rust session, never silently rebound to a new run."""

    def __init__(self, device: Device, native: _native.Session):
        self._native = native
        self.device = device
        self.id: str = native.id
        self.model: Model = device.model
        self.hardware: Hardware = Hardware(native)
        self.optical: Optical = Optical(native)
        self.audio: Audio = Audio(native)
        self.settings: Settings = Settings(native)
        self.companion: Companion = Companion(native)
        self.files: Files = Files(native)
        self.apps: Apps = Apps(native)
        self.watchfaces: Watchfaces = Watchfaces(native)
        self.canopus: Canopus = Canopus(native)
        self.interconnect: Interconnect = Interconnect(native)

    def __repr__(self) -> str:
        return f"<Session {self.device.instance!r} {self.id}>"

    @property
    def aio(self) -> AsyncSession:
        return AsyncSession(self)

    def with_raw_screen(self, raw: bool = True) -> Session:
        """Clone this binding with rectangular PNG and touch coordinates on this handle only."""
        return Session(self.device, self._native.with_raw_screen(raw))

    @operation
    def status(self) -> Request[Status]:
        """Read this run only. boot_generation changes on an in-process firmware reset."""
        return Request(self._native.status(), _status)

    @operation
    def pause(self) -> Request[bool]:
        """Pause this run. False means it was already paused. Host deadlines keep running."""
        return Request(self._native.pause(), bool)

    @operation
    def resume(self) -> Request[bool]:
        """Resume this run. False means it was already running."""
        return Request(self._native.resume(), bool)

    @operation
    def nsh_commands(self) -> Request[dict[str, list[str]]]:
        """Read supported commands and built-in apps from the current NSH session."""
        return Request(self._native.nsh_commands(), dict)

    @operation
    def wait_ready(self, *, timeout: float | None = None) -> Request[Status]:
        """Wait for firmware Ready on this run, independently of pairing or Guest Tools.

        Pass a positive deadline in host seconds, or None for no deadline.
        """
        return Request(self._native.wait_ready(timeout), _status)

    @operation
    def subscribe_status(self) -> Request[LatestSubscription[Status]]:
        """Observe only this run. A stop or restart terminates the subscription."""
        return Request(
            self._native.subscribe_status(), lambda stream: LatestSubscription(stream, _status)
        )

    @operation
    def frame(self) -> Request[Frame]:
        """Capture a live RGB888 sample in memory without writing a file."""
        return Request(self._native.frame(), lambda frame: Frame(frame, self.model))

    @operation
    def subscribe_frames(self) -> Request[LatestSubscription[Frame]]:
        """Receive the initial frame and subsequent changes. Static displays may remain silent."""

        def decode(stream: _native.Stream) -> LatestSubscription[Frame]:
            return LatestSubscription(stream, lambda frame: Frame(frame, self.model))

        return Request(self._native.subscribe_frames(), decode)

    @operation
    def screenshot(self, path: LocalPath | None = None) -> Request[Screenshot]:
        """Save PNG and return the same bytes. Omitting path writes screenshot.png in the current directory."""
        return Request(self._native.screenshot(path), Screenshot._read)

    @operation
    def inspect(self) -> Request[WidgetTree]:
        """Read one LVGL page without waking or retrying a widget_pending error."""
        return Request(self._native.inspect(), WidgetTree._read)

    @operation
    def wait_for_widgets(
        self,
        text: str | None = None,
        *,
        after: str | None = None,
        timeout: float | None = None,
    ) -> Request[WidgetTree]:
        """Wait for a stable tree with a text substring and/or a revision different from after.

        timeout is in host seconds. A dark screen or a changed session fails immediately.
        """
        return Request(self._native.wait_for_widgets(text, after, timeout), WidgetTree._read)

    @operation
    def wake(self) -> Request[WakeResult]:
        """Wake through the firmware. sent=False means the panel was already active."""
        return Request(self._native.wake(), lambda data: WakeResult(**data))

    @operation
    def screen_off(self) -> Request[None]:
        """Request screen-off through the firmware, respecting its AOD policy."""
        return Request(self._native.screen_off(), nothing)

    @operation
    def keep_awake(self, enabled: bool) -> Request[None]:
        """Control the debug display session for this boot. Manual screen-off remains available."""
        return Request(self._native.keep_awake(enabled), nothing)

    @operation
    def touch_down(self, x: int, y: int) -> Request[Touch]:
        """Hold a finger at this pixel until Touch.up(), context exit or disconnection."""
        return Request(self._native.touch_down((x, y)), Touch)

    @operation
    def tap(self, x: int, y: int, *, duration_ms: int = 100) -> Request[None]:
        """Press and release a pixel. Use 1–10,000 ms for a tap or long press."""
        return Request(self._native.tap((x, y), duration_ms), nothing)

    @operation
    def swipe(
        self, x: int, y: int, to_x: int, to_y: int, *, duration_ms: int = 300
    ) -> Request[None]:
        """Swipe between pixels over 1–10,000 milliseconds."""
        return Request(self._native.swipe((x, y), (to_x, to_y), duration_ms), nothing)

    @operation
    def button(self, name: Button, *, duration_ms: int = 100) -> Request[None]:
        """Press and release a physical button from model.buttons."""
        return Request(self._native.button(name, duration_ms), nothing)

    @operation
    def crown(self, steps: int) -> Request[None]:
        """Rotate 1–64 detents. Positive scrolls down and negative scrolls up."""
        return Request(self._native.crown(steps, False), nothing)

    @operation
    def raw_xring_crown(self, counts: int) -> Request[None]:
        """Set optical sensor counts on XRING, before firmware processing."""
        return Request(self._native.crown(counts, True), nothing)

    @operation
    def interact(self, actions: Iterable[InputAction]) -> Request[tuple[InputStep, ...]]:
        """Run on one boot. First failure raises VelaError with completed steps and delivery.

        Delay uses host time. No action runs after a failure, including a reset during a delay.
        """
        return Request(
            self._native.interact([_action(a) for a in actions]),
            lambda data: tuple(InputStep._read(step) for step in data),
        )

    @operation
    def set_time(
        self, value: str | datetime, *, hour_cycle: Literal[12, 24] | None = None
    ) -> Request[str]:
        """Queue a manual clock update and return the instant sent to the companion.

        Accepts an aware datetime, a naive local datetime, RFC 3339, local HH:MM[:SS],
        or local YYYY-MM-DD HH:MM[:SS]. The host clock remains unchanged.
        Pass hour_cycle to change the format. When omitted, Guest Tools preserves
        the published preference if available. Otherwise the firmware decides.
        """
        if isinstance(value, datetime):
            value = (
                value.isoformat()
                if value.utcoffset() is not None
                else value.strftime("%Y-%m-%d %H:%M:%S")
            )
        return Request(self._native.set_time(value, hour_cycle), str)

    @operation
    def hour_cycle(self) -> Request[Literal[12, 24] | None]:
        """Read the clock preference via Guest Tools. None means unpublished."""
        return Request(self._native.hour_cycle(), lambda value: value)

    @operation
    def peripherals(self) -> Request[Peripherals]:
        """Discover the hardware actually exposed by this emulator session."""
        return Request(self._native.peripherals(), lambda row: Peripherals(**row))

    @operation
    def display_status(self) -> Request[DisplayStatus]:
        return Request(self._native.display_status(), DisplayStatus._read)

    @operation
    def haptic_status(self) -> Request[HapticStatus]:
        return Request(self._native.haptic_status(), HapticStatus._read)

    @operation
    def guest_info(self, challenge: int = 0) -> Request[GuestInfo]:
        """Exchange a u32 challenge for echo, protocol version and guest clocks."""
        return Request(self._native.guest_info(challenge), lambda row: GuestInfo(**row))

    @operation
    def tasks(self) -> Request[GuestTasks]:
        """Sample guest tasks and stack usage. missing contains vanished task IDs."""
        return Request(self._native.tasks(), GuestTasks._read)

    @operation
    def storage(self, path: str) -> Request[GuestStorage]:
        """Query the guest filesystem containing path."""
        return Request(self._native.storage(path), lambda row: GuestStorage(**row))

    @operation
    def diagnostics(self) -> Request[GuestDiagnostics]:
        """Sample firmware load, heaps, Guest Tools and device preferences."""
        return Request(self._native.diagnostics(), GuestDiagnostics._read)

    @operation
    def host_resources(self) -> Request[HostResources]:
        """Read QEMU process usage even when the guest is unresponsive."""
        return Request(self._native.host_resources(), lambda row: HostResources(**row))

    @operation
    def gdb_script(self) -> Request[str]:
        """Generate GDB command text for this debug boot without attaching a debugger."""
        return Request(self._native.gdb_script(), str)

    @operation
    def serial_shell(self, command: str) -> Request[str]:
        """Issue one command through the debug UART and return the serial transcript."""
        return Request(self._native.serial_shell(command), str)

    @operation
    def shell(self, command: str) -> Request[bytes]:
        """Run a single NSH line via Guest Tools on a debug boot. No exit code is reported.

        Combines stdout and stderr. Limits are 1024 input bytes, 1 MiB of output and 15 s.
        A timeout leaves the outcome unknown. Use terminal() for longer commands.
        """
        return Request(self._native.shell(command), bytes)

    @operation
    def terminal(self) -> Request[Terminal]:
        """Open an interactive NSH task via Guest Tools on a debug boot."""
        return Request(self._native.terminal(), Terminal)

    @operation
    def install(
        self, artifact: ArtifactSource, *, kind: ResourceKind, if_changed: bool = False
    ) -> Request[Installation]:
        """Install into this run. if_changed is available for quick_app and watchface only."""
        return Request(self._native.install(kind, source(artifact), if_changed), Installation._read)

    @operation
    def read_log(
        self,
        source: LogSource = "quickapp",
        *,
        lines: int = 100,
        errors_only: bool = False,
        cursor: LogCursor | None = None,
    ) -> Request[LogBatch]:
        """Read live logs from this boot. A device restart never switches this handle to a different session.

        Request 1..500 entries. Preserve the returned cursor even when no entries match.
        errors_only uses the firmware log parser, including JS exceptions at INFO level.
        """
        return Request(
            self._native.read_log(source, lines, errors_only, asdict(cursor) if cursor else None),
            lambda row: LogBatch._read(source, row, session=self.id),
        )

    @operation
    def subscribe_logs(
        self,
        source: LogSource = "quickapp",
        *,
        lines: int = 100,
        errors_only: bool = False,
        cursor: LogCursor | None = None,
        interval: float = 0.5,
    ) -> Request[Subscription[LogBatch]]:
        """Return an initial batch, then new records and gaps using the live cursor.

        Poll on demand, interval host seconds after each read. No background queue.
        The line limit applies per batch. Check gap and truncated even on empty batches.
        """
        return Request(
            self._native.subscribe_logs(
                source, lines, errors_only, asdict(cursor) if cursor else None, interval
            ),
            lambda stream: Subscription(
                stream, lambda row: LogBatch._read(source, row, session=self.id)
            ),
        )

    @operation
    def enable_app_events(self) -> Request[bool]:
        """Request system INFO logs for this boot. False means no log-level control.

        Explicitly opt in. Some firmware overwrites a manually selected DEBUG level.
        """
        return Request(self._native.enable_app_events(), bool)


class AsyncHost(AsyncView[Host]):
    firmware_cache: Final = asynchronous(Host.firmware_cache)
    remove_cached_firmware: Final = asynchronous(Host.remove_cached_firmware)
    devices: Final = asynchronous(Host.devices)
    device: Final = asynchronous(Host.device)
    create: Final = asynchronous(Host.create)
    deploy: Final = asynchronous(Host.deploy)


class AsyncDevice(AsyncView[Device]):
    def partition(self, name: str, *, romfs: bool = False) -> AsyncPartition:
        return self._client.partition(name, romfs=romfs).aio

    clone_to: Final = asynchronous(Device.clone_to)
    factory_reset: Final = asynchronous(Device.factory_reset)
    canopus_development: Final = asynchronous(Device.canopus_development)
    config: Final = asynchronous(Device.config)
    settings_catalog: Final = asynchronous(Device.settings_catalog)
    update_config: Final = asynchronous(Device.update_config)
    delete: Final = asynchronous(Device.delete)
    session: Final = asynchronous(Device.session)
    start: Final = asynchronous(Device.start)
    restart: Final = asynchronous(Device.restart)
    stop: Final = asynchronous(Device.stop)
    status: Final = asynchronous(Device.status)
    subscribe_status: Final = asynchronous(Device.subscribe_status)
    overview: Final = asynchronous(Device.overview)
    faults: Final = asynchronous(Device.faults)
    logs: Final = asynchronous(Device.logs)
    read_log: Final = asynchronous(Device.read_log)


class AsyncSession(AsyncView[Session]):
    pause: Final = asynchronous(Session.pause)
    resume: Final = asynchronous(Session.resume)
    nsh_commands: Final = asynchronous(Session.nsh_commands)
    @property
    def interconnect(self) -> AsyncInterconnect:
        return self._client.interconnect.aio

    read_log: Final = asynchronous(Session.read_log)
    subscribe_logs: Final = asynchronous(Session.subscribe_logs)

    @property
    def apps(self) -> AsyncApps:
        return self._client.apps.aio

    @property
    def watchfaces(self) -> AsyncWatchfaces:
        return self._client.watchfaces.aio

    @property
    def canopus(self) -> AsyncCanopus:
        return self._client.canopus.aio

    @property
    def files(self) -> AsyncFiles:
        return self._client.files.aio

    @property
    def hardware(self) -> AsyncHardware:
        return self._client.hardware.aio

    @property
    def optical(self) -> AsyncOptical:
        return self._client.optical.aio

    @property
    def audio(self) -> AsyncAudio:
        return self._client.audio.aio

    @property
    def settings(self) -> AsyncSettings:
        return self._client.settings.aio

    @property
    def companion(self) -> AsyncCompanion:
        return self._client.companion.aio

    peripherals: Final = asynchronous(Session.peripherals)
    display_status: Final = asynchronous(Session.display_status)
    haptic_status: Final = asynchronous(Session.haptic_status)
    status: Final = asynchronous(Session.status)
    subscribe_status: Final = asynchronous(Session.subscribe_status)
    wait_ready: Final = asynchronous(Session.wait_ready)
    frame: Final = asynchronous(Session.frame)
    subscribe_frames: Final = asynchronous(Session.subscribe_frames)
    screenshot: Final = asynchronous(Session.screenshot)
    inspect: Final = asynchronous(Session.inspect)
    wait_for_widgets: Final = asynchronous(Session.wait_for_widgets)
    wake: Final = asynchronous(Session.wake)
    screen_off: Final = asynchronous(Session.screen_off)
    keep_awake: Final = asynchronous(Session.keep_awake)
    touch_down: Final = asynchronous(Session.touch_down)
    tap: Final = asynchronous(Session.tap)
    swipe: Final = asynchronous(Session.swipe)
    button: Final = asynchronous(Session.button)
    crown: Final = asynchronous(Session.crown)
    raw_xring_crown: Final = asynchronous(Session.raw_xring_crown)
    interact: Final = asynchronous(Session.interact)
    set_time: Final = asynchronous(Session.set_time)
    hour_cycle: Final = asynchronous(Session.hour_cycle)
    guest_info: Final = asynchronous(Session.guest_info)
    tasks: Final = asynchronous(Session.tasks)
    storage: Final = asynchronous(Session.storage)
    diagnostics: Final = asynchronous(Session.diagnostics)
    host_resources: Final = asynchronous(Session.host_resources)
    gdb_script: Final = asynchronous(Session.gdb_script)
    serial_shell: Final = asynchronous(Session.serial_shell)
    shell: Final = asynchronous(Session.shell)
    terminal: Final = asynchronous(Session.terminal)
    install: Final = asynchronous(Session.install)
    enable_app_events: Final = asynchronous(Session.enable_app_events)
