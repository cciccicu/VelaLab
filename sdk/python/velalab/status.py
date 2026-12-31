"""Persistent settings, session status and independent host and firmware observations."""

from __future__ import annotations

from dataclasses import dataclass, fields
from pathlib import Path
from typing import Any, Literal

from .errors import OperationError, _issues

DebugService = Literal["enabled", "disabled", "removed"]
ScreenState = Literal["off", "always_on", "awake"]
BluetoothState = Literal["astrobox", "disconnected", "connecting", "connected", "lost"]


@dataclass(frozen=True, slots=True)
class InstanceIdentity:
    board: str
    product: str
    version: str
    mac: str
    firmware: str
    display_name: str | None = None
    system_files: int | None = None
    system_pages: int | None = None


@dataclass(frozen=True, slots=True)
class DevelopmentSetup:
    language: str


@dataclass(frozen=True, slots=True)
class DeviceConfig:
    display_name: str
    debug_service: DebugService
    development_setup: DevelopmentSetup | None

    @classmethod
    def _read(cls, data: dict[str, Any]) -> DeviceConfig:
        setup = data["development_setup"]
        return cls(
            data["display_name"],
            data["debug_service"],
            DevelopmentSetup(**setup) if setup else None,
        )


@dataclass(frozen=True, slots=True)
class DeviceInfo:
    instance: str
    display_name: str
    model: str
    model_name: str
    version: str
    screen: tuple[int, int]
    pid: int | None

    @property
    def running(self) -> bool:
        """Whether a QEMU process is alive, independently of firmware readiness."""
        return self.pid is not None


@dataclass(frozen=True, slots=True)
class DeviceIssue:
    instance: str
    error: OperationError


def _devices(results: list[dict[str, Any]]) -> list[DeviceInfo | DeviceIssue]:
    devices: list[DeviceInfo | DeviceIssue] = []
    for item in results:
        if "Ok" in item:
            row = item["Ok"]
            row["screen"] = tuple(row["screen"])
            devices.append(DeviceInfo(**row))
        else:
            row = item["Err"]
            devices.append(DeviceIssue(row["instance"], OperationError._read(row)))
    return devices


@dataclass(frozen=True, slots=True)
class DebugPorts:
    gdb: int
    uart: int


@dataclass(frozen=True, slots=True)
class Exit:
    code: int | None
    reason: str | None
    at: str | None
    requested: str | None = None


@dataclass(frozen=True, slots=True)
class BootState:
    state: Literal["starting", "ready", "failed"]
    error: OperationError | None = None


@dataclass(frozen=True, slots=True)
class XringDiagnostics:
    """Machine counters at this sample. Times and ADC codes come from the emulated hardware."""

    virtual_ms: int
    mmio_reads: int
    mmio_writes: int
    last_mmio_pc: int
    last_mmio_address: int
    same_address_reads: int
    uart_bytes: int
    ap_ticks: int
    tee_ticks: int
    ap_irq_acks: int
    tee_irq_acks: int
    adc_samples: int
    adc_id0: int
    adc_id1: int
    gnss_powered: bool
    gnss_signal: bool
    gnss_starts: int
    gnss_queries: int
    gnss_samples: int
    gnss_rx_bytes: int
    gnss_errors: int
    gnss_unsupported: int
    pvt_samples: int
    pvt_reads: int
    pvt_input: int
    pvt_last: int
    vbus: bool
    vbus_edges: int
    charger_reads: int
    charger_writes: int
    charger_active: bool
    battery_mv: int
    battery_load_ma: int
    battery_net_ma: int
    battery_in_raw: int
    battery_out_raw: int
    key_edges: int
    touch_version: int
    nfc_version: int
    nfc_ready: bool
    nfc_ready_edges: int
    sensor_vtor: int
    sensor_ticks: int
    sensor_notifications: int
    sensor_irq_acks: int
    acceleration_mg: tuple[int, int, int]
    angular_rate_mdps: tuple[int, int, int]
    magnetic_nt: tuple[int, int, int]
    imu_reads: int
    imu_writes: int
    imu_samples: int
    imu_fifo_bytes: int
    imu_fifo_dropped: int
    imu_config_frames: int
    imu_range_reads: int
    gyro_samples: int
    gyro_data_reads: int
    mag_reads: int
    mag_writes: int
    mag_samples: int
    mag_consumed: int
    baro_pa: int | None
    baro_centi_c: int | None
    baro_reads: int
    baro_writes: int
    baro_samples: int
    baro_active: bool
    light_samples: int
    light_records: int
    panel_power: bool
    panel_idle: bool
    panel_reset_n: bool
    panel_valid_frame: bool
    panel_brightness: int
    panel_hbm_mode: int
    panel_hbm_level: int
    haptic_ram_bytes: int
    haptic_ram_reads: int
    haptic_effects: int
    haptic_completed: int
    haptic_duration_us: int
    haptic_wave: int
    haptic_gain: int
    haptic_errors: int
    crown_reads: int
    crown_events: int
    crown_samples: int
    hash_finals: int
    trng_fills: int
    te_errors: int
    adsp_messages: int
    mixer_requests: int
    adsp_errors: int
    hci_commands: int
    hci_last_page_ms: int
    hci_page_interval_ms: int
    hci_events: int
    acl_tx: int
    acl_rx: int
    dsi_packets: int
    frame_submits: int
    frame_errors: int
    frames: int
    frame_address: int
    frame_stride: int


@dataclass(frozen=True, slots=True)
class Probe:
    qmp: str
    panel_visible: bool
    last_frame: str | None
    bt_page_scan: bool
    screen_state: ScreenState
    xring: XringDiagnostics | None = None
    firmware_aod: bool | None = None
    slide_up: bool | None = None

    @property
    def paused(self) -> bool:
        return self.qmp == "paused"


@dataclass(frozen=True, slots=True)
class Status:
    device: DeviceInfo
    session: str | None
    started: str | None
    logs: Path | None
    uart_updated: str | None
    boot: BootState | None
    boot_generation: int | None
    bluetooth: BluetoothState | None
    probe: Probe | None
    debug: DebugPorts | None = None
    time_sent: str | None = None
    clock_error: OperationError | None = None
    qmp_error: OperationError | None = None
    worker_error: OperationError | None = None
    exit: Exit | None = None

    @property
    def screen_state(self) -> ScreenState | None:
        """None when no live observation is available."""
        return self.probe.screen_state if self.probe else None

    @property
    def ready(self) -> bool:
        """Readiness of the firmware. Pairing and Guest Tools are separate."""
        return self.boot is not None and self.boot.state == "ready"


def _status(sample: tuple[dict[str, Any], ScreenState | None]) -> Status:
    data, screen = sample
    data["screen"] = tuple(data["screen"])
    device = DeviceInfo(**{f.name: data.pop(f.name) for f in fields(DeviceInfo)})
    probe = None
    if screen is not None:
        xr = data.pop("xring", None)
        if xr is not None:
            for key in ("acceleration_mg", "angular_rate_mdps", "magnetic_nt"):
                xr[key] = tuple(xr[key])
        probe = Probe(
            qmp=data.pop("qmp"),
            panel_visible=data.pop("panel_visible"),
            last_frame=data.pop("last_frame"),
            bt_page_scan=data.pop("bt_page_scan"),
            screen_state=screen,
            firmware_aod=data.pop("firmware_aod", None),
            slide_up=data.pop("slide_up", None),
            xring=XringDiagnostics(**xr) if xr else None,
        )
    if boot := data.get("boot"):
        if "error" in boot:
            boot["error"] = OperationError._read(boot["error"])
        data["boot"] = BootState(**boot)
    for key in ("worker_error", "qmp_error", "clock_error"):
        if key in data:
            data[key] = OperationError._read(data[key])
    if "debug" in data:
        data["debug"] = DebugPorts(**data["debug"])
    if "exit" in data:
        data["exit"] = Exit(**data["exit"])
    if data["logs"] is not None:
        data["logs"] = Path(data["logs"])
    return Status(device=device, probe=probe, **data)


@dataclass(frozen=True, slots=True)
class GuestPreferences:
    locale: str | None
    time_zone: str | None
    time_zone_offset: int | None
    tutorial: bool | None
    setup_errno: int | None


@dataclass(frozen=True, slots=True)
class Started:
    status: Status
    guest_preferences: GuestPreferences | None

    @classmethod
    def _read(cls, result: tuple[Any, Any]) -> Started:
        status, preferences = result
        return cls(_status(status), GuestPreferences(**preferences) if preferences else None)


@dataclass(frozen=True, slots=True)
class Stopped:
    instance: str
    pid: int
    stopped: bool
    reason: str


@dataclass(frozen=True, slots=True)
class HostLogs:
    instance: str
    session: str
    running: bool
    path: Path
    qemu: str
    companion: str
    uart: str


@dataclass(frozen=True, slots=True)
class HostResources:
    """Host process resident memory and cumulative CPU time across threads."""

    pid: int
    rss_bytes: int
    cpu_ms: int


@dataclass(frozen=True, slots=True)
class Registers:
    pc: int
    lr: int
    sp: int
    xpsr: int
    exception: int


@dataclass(frozen=True, slots=True)
class CpuSample:
    qmp: str
    registers: Registers


@dataclass(frozen=True, slots=True)
class FirmwareFault:
    reason: str
    registers: Registers | None


def _faults(rows: list[dict[str, Any]]) -> list[FirmwareFault]:
    return [
        FirmwareFault(row["reason"], Registers(**row["registers"]) if row["registers"] else None)
        for row in rows
    ]


@dataclass(frozen=True, slots=True)
class Reset:
    generation: int
    at: str
    reason: str


@dataclass(frozen=True, slots=True)
class FaultReport:
    """Live registers can represent a different boot from the captured UART failure."""

    instance: str
    session: str
    last_reset: Reset | None
    live: CpuSample | None
    live_error: OperationError | None
    uart: list[FirmwareFault]

    @classmethod
    def _read(cls, data: dict[str, Any]) -> FaultReport:
        if live := data["live"]:
            data["live"] = CpuSample(live["qmp"], Registers(**live["registers"]))
        if err := data["live_error"]:
            data["live_error"] = OperationError._read(err)
        if reset := data["last_reset"]:
            data["last_reset"] = Reset(**reset)
        data["uart"] = _faults(data["uart"])
        return cls(**data)


@dataclass(frozen=True, slots=True)
class GuestInfo:
    target: str
    version: int
    echo: int
    requests: int
    virtual_ms: int
    service_start_ms: int
    uptime_ms: int
    realtime_ms: int


@dataclass(frozen=True, slots=True)
class GuestUsage:
    cpu_load: str | None
    stack_used_bytes: int | None
    stack_bytes: int | None
    stack_in_extension: bool | None


@dataclass(frozen=True, slots=True)
class GuestTask:
    pid: int
    group: int | None
    name: str
    state: str
    priority: str
    usage: GuestUsage


@dataclass(frozen=True, slots=True)
class GuestTasks:
    entries: list[GuestTask]
    missing: list[int]

    @classmethod
    def _read(cls, data: dict[str, Any]) -> GuestTasks:
        entries = []
        for item in data["entries"]:
            usage = GuestUsage(**{f.name: item.pop(f.name) for f in fields(GuestUsage)})
            entries.append(GuestTask(usage=usage, **item))
        return cls(entries, data["missing"])


@dataclass(frozen=True, slots=True)
class GuestHeap:
    name: str
    total_bytes: int
    used_bytes: int
    free_bytes: int
    largest_free_bytes: int


@dataclass(frozen=True, slots=True)
class GuestStorage:
    path: str
    fs_type: int
    block_bytes: int
    total_bytes: int
    free_bytes: int
    available_bytes: int


@dataclass(frozen=True, slots=True)
class GuestDiagnostics:
    """host_time_ms is the host sample. info contains separate guest clocks."""

    preferences: GuestPreferences
    info: GuestInfo
    kernel: str
    cpu_load: str | None
    service: GuestUsage
    heaps: list[GuestHeap]
    host_time_ms: int

    @classmethod
    def _read(cls, data: dict[str, Any]) -> GuestDiagnostics:
        prefs = GuestPreferences(**{f.name: data.pop(f.name) for f in fields(GuestPreferences)})
        data["info"] = GuestInfo(**data["info"])
        data["service"] = GuestUsage(**data["service"])
        data["heaps"] = [GuestHeap(**v) for v in data["heaps"]]
        return cls(preferences=prefs, **data)


@dataclass(frozen=True, slots=True)
class Overview:
    status: Status
    gdb_script: str | None
    config: DeviceConfig | None
    resources: HostResources | None
    diagnostics: GuestDiagnostics | None
    faults: FaultReport | None
    tasks: GuestTasks | None
    storage: GuestStorage | None
    issues: dict[str, OperationError]

    @classmethod
    def _read(cls, sample: tuple[dict[str, Any], ScreenState | None]) -> Overview:
        data, screen = sample
        return cls(
            status=_status((data["status"], screen)),
            gdb_script=data["gdb_script"],
            config=DeviceConfig._read(data["config"]) if data["config"] else None,
            resources=HostResources(**data["resources"]) if data["resources"] else None,
            diagnostics=GuestDiagnostics._read(data["diagnostics"])
            if data["diagnostics"]
            else None,
            faults=FaultReport._read(data["faults"]) if data["faults"] else None,
            tasks=GuestTasks._read(data["tasks"]) if data["tasks"] else None,
            storage=GuestStorage(**data["storage"]) if data["storage"] else None,
            issues=_issues(data["issues"]),
        )
