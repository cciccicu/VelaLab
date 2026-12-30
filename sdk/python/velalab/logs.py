"""Ordered guest log records and opaque live continuation positions."""

from __future__ import annotations

import re
from dataclasses import dataclass
from datetime import datetime, timezone
from typing import Any, Literal

LogSource = Literal["quickapp", "navigation", "system"]


@dataclass(frozen=True, slots=True)
class LogCursor:
    """Keep all fields unchanged. A saved snapshot has no live cursor."""

    boot: str
    path: str
    offset: int
    anchor: str
    tail: int


@dataclass(frozen=True, slots=True)
class JsFrame:
    """An 'at ...' line. Missing names, line numbers and columns stay unknown."""

    text: str
    function: str | None
    source: str | None
    line: int | None
    column: int | None
    native: bool

    @classmethod
    def _parse(cls, text: str) -> JsFrame:
        body = text.strip()[3:].strip()
        function = None
        source = body
        if body.endswith(")"):
            name, sep, location = body[:-1].partition(" (")
            if sep:
                function = name or None
                source = location
        if source == "native":
            return cls(text, function, None, None, None, True)
        # File names and URI schemes may themselves include a colon.
        match = re.fullmatch(r"(.+?):([0-9]{1,10})(?::([0-9]{1,10}))?", source)
        if match:
            source, row, col = match.groups()
            return cls(text, function, source, int(row), int(col) if col else None, False)
        return cls(text, function, source or None, None, None, False)


@dataclass(frozen=True, slots=True)
class LogEntry:
    """time is firmware text and can move backwards. message includes stack continuations."""

    time: str
    task: int
    level: str | None
    core: str
    tag: str | None
    message: str
    is_error: bool

    @property
    def stack(self) -> tuple[JsFrame, ...]:
        """Read JS frames in firmware order without rewriting the original message."""
        return tuple(
            JsFrame._parse(line)
            for line in self.message.splitlines()
            if line.lstrip().startswith("at ")
        )


@dataclass(frozen=True, slots=True)
class LogBatch:
    """File order, including gap and truncation indicators even for an empty result.

    collected_at is the host UTC time of the read. gap marks a discontinuity
    such as a reboot or log rotation. truncated means the read window or line
    limit discarded earlier records. Check both before inferring absence.
    """

    source: LogSource
    path: str
    live: bool
    entries: list[LogEntry]
    cursor: LogCursor | None
    gap: bool
    truncated: bool
    collected_at: datetime
    session: str | None = None

    @classmethod
    def _read(
        cls, source: LogSource, row: dict[str, Any], *, session: str | None = None
    ) -> LogBatch:
        return cls(
            source,
            row["path"],
            row["live"],
            [LogEntry(**entry) for entry in row["entries"]],
            LogCursor(**row["cursor"]) if row["cursor"] is not None else None,
            row["gap"],
            row["truncated"],
            datetime.fromtimestamp(row["collected_at"], timezone.utc),
            session,
        )
