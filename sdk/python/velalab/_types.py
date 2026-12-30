"""Value types shared by independent resource handles."""

from __future__ import annotations

import re
from datetime import datetime
from os import PathLike
from typing import TypeAlias

LocalPath: TypeAlias = str | PathLike[str]
BytesLike: TypeAlias = bytes | bytearray | memoryview


def binary(data: BytesLike) -> bytes:
    """Copy mutable buffers before the asynchronous operation yields."""
    return data if isinstance(data, bytes) else memoryview(data).tobytes()


ArtifactSource: TypeAlias = LocalPath | BytesLike


def source(value: ArtifactSource) -> LocalPath | bytes:
    """A filename or an immutable snapshot of caller-provided bytes."""
    if isinstance(value, (bytes, bytearray, memoryview)):
        return binary(value)
    return value


def variant(name: str) -> str:
    """Map a Python name to a Rust enum variant."""
    return "".join(part.capitalize() for part in name.split("_"))


def snake(name: str) -> str:
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def utc_timestamp(value: str) -> datetime:
    """Chrono emits UTC with up to 9 fractional digits. Python 3.10 accepts 3 or 6."""
    whole, dot, fraction = value.removesuffix("Z").partition(".")
    return datetime.fromisoformat(whole + dot + fraction[:6] + "+00:00")
