"""Host deployment, including metadata inspected once and per-device outcomes."""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from .errors import OperationError
from .receipts import FailureReceipt, Installation, ResourceKind, _failure


@dataclass(frozen=True, slots=True)
class RpkInfo:
    package: str
    version_code: int
    version_name: str | None
    toolkit: str | None
    bytecode: bool
    certificate_present: bool


@dataclass(frozen=True, slots=True)
class FaceInfo:
    id: str
    version_code: int | None
    mwz: bool


@dataclass(frozen=True, slots=True)
class Elf:
    bytes: int
    resident_bytes: int
    constructors: int
    abi_major: int | None = None
    abi_minor: int | None = None
    flags: int | None = None
    module_id: str | None = None
    module_version: str | None = None
    version_warning: str | None = None
    build_id: str | None = None
    target_id: str | None = None
    registration_warning: str | None = None


@dataclass(frozen=True, slots=True)
class Languages:
    keys: int
    locales: list[str]


@dataclass(frozen=True, slots=True)
class Resource:
    name: str
    bytes: int
    sha256: str
    catalog: Languages | None = None

    @classmethod
    def _read(cls, row: dict[str, Any]) -> Resource:
        return cls(
            row["name"],
            row["bytes"],
            row["sha256"],
            Languages(**row["catalog"]) if row.get("catalog") is not None else None,
        )


@dataclass(frozen=True, slots=True)
class NativeTarget:
    target_id: str
    firmware_sha256: str
    target_pack_revision: int | None
    path: str
    sha256: str
    receipt_path: str
    receipt_sha256: str
    elf: Elf | None = None
    resources: list[Resource] | None = None

    @classmethod
    def _read(cls, data: dict[str, Any]) -> NativeTarget:
        row = data.copy()
        if row.get("elf") is not None:
            row["elf"] = Elf(**row["elf"])
        if row.get("resources") is not None:
            row["resources"] = [Resource._read(r) for r in row["resources"]]
        return cls(**row)


@dataclass(frozen=True, slots=True)
class NativeApp:
    app_id: str | None
    name: str | None
    entry: str | None
    icon: str | None
    role: str | None


@dataclass(frozen=True, slots=True)
class NativeManifest:
    module_id: str
    version: str | None
    version_code: int | None
    lifecycle: str
    canopus_abi: str
    artifacts: list[NativeTarget]
    min_manager_version: str | None = None
    native_app: NativeApp | None = None


@dataclass(frozen=True, slots=True)
class Artifact:
    path: Path
    bytes: int
    kind: ResourceKind
    contents: RpkInfo | FaceInfo | NativeManifest

    @classmethod
    def _read(cls, data: dict[str, Any]) -> Artifact:
        row = data.copy()
        path = Path(row.pop("path"))
        size = row.pop("bytes")
        kind = row.pop("kind")
        contents: RpkInfo | FaceInfo | NativeManifest
        if kind == "quick_app":
            contents = RpkInfo(**row)
        elif kind == "watchface":
            contents = FaceInfo(**row)
        else:
            row["artifacts"] = [NativeTarget._read(a) for a in row["artifacts"]]
            if row.get("native_app") is not None:
                row["native_app"] = NativeApp(**row["native_app"])
            contents = NativeManifest(**row)
        return cls(path, size, kind, contents)


@dataclass(frozen=True, slots=True)
class Failure:
    cause: OperationError
    receipt: FailureReceipt | None
    raw_receipt: dict[str, Any] | None = field(repr=False, compare=False)


@dataclass(frozen=True, slots=True)
class DeviceResult:
    instance: str
    outcome: Installation | Failure

    @classmethod
    def _read(cls, data: dict[str, Any]) -> DeviceResult:
        result = data["outcome"]
        if "Ok" in result:
            return cls(data["instance"], Installation._read(result["Ok"]))
        error = result["Err"]
        raw = error["receipt"]
        return cls(
            data["instance"], Failure(OperationError._read(error["cause"]), _failure(raw), raw)
        )


@dataclass(frozen=True, slots=True)
class Batch:
    """Ordered results. Individual device failures don't discard successes."""

    artifact: Artifact
    devices: list[DeviceResult]
    failed: int
    raw: dict[str, Any] = field(repr=False, compare=False)

    @classmethod
    def _read(cls, row: dict[str, Any]) -> Batch:
        return cls(
            Artifact._read(row["artifact"]),
            [DeviceResult._read(r) for r in row["devices"]],
            row["failed"],
            row,
        )
