"""Raw, interleaved little-endian PCM on the device's audio ports."""

from __future__ import annotations

from dataclasses import asdict, dataclass
from typing import Any, Final, Literal, TypeAlias, cast

from . import _native
from ._calls import AsyncView, Request, asynchronous, nothing, operation
from ._types import BytesLike, binary, snake, variant

PlaybackPort: TypeAlias = Literal["internal_dac", "speaker_i2s"]


@dataclass(frozen=True, slots=True)
class PcmFormat:
    """16-bit samples occupy two bytes. Both 24- and 32-bit samples occupy four."""

    sample_rate_hz: int
    channels: int
    bits: int


def _format(row: dict[str, Any]) -> PcmFormat | None:
    if "rate" not in row:
        return None
    return PcmFormat(row.pop("rate"), row.pop("channels"), row.pop("bits"))


@dataclass(frozen=True, slots=True)
class Stream:
    format: PcmFormat | None
    active: bool
    starts: int
    stops: int
    samples: int
    frames: int
    stream_frames: int


@dataclass(frozen=True, slots=True)
class InputQueue:
    format: PcmFormat | None
    frames: int
    free_bytes: int
    mismatch: bool


@dataclass(frozen=True, slots=True)
class Microphone(Stream):
    queue: InputQueue
    submitted: int
    consumed: int
    discarded: int
    silence: int
    in_flight: bool


@dataclass(frozen=True, slots=True)
class Output(Stream):
    capture: bool
    epoch: int
    first: int
    next: int


@dataclass(frozen=True, slots=True)
class AudioStatus:
    boot_generation: int
    microphone: Microphone
    internal_dac: Output
    speaker: Output | None

    @classmethod
    def _read(cls, data: dict[str, Any]) -> AudioStatus:
        mic, dac, speaker = data["microphone"], data["playback"], data["speaker"]
        queue = mic.pop("queue")
        mic["queue"] = InputQueue(_format(queue), **queue)
        return cls(
            data["boot_generation"],
            Microphone(_format(mic), **mic),
            Output(_format(dac), **dac),
            Output(_format(speaker), **speaker) if speaker is not None else None,
        )


@dataclass(frozen=True, slots=True)
class AudioCursor:
    session: str
    port: PlaybackPort
    boot_generation: int
    epoch: int
    frame: int

    @classmethod
    def _read(cls, row: dict[str, Any]) -> AudioCursor:
        return cls(port=cast(PlaybackPort, snake(row.pop("port"))), **row)

    def _native(self) -> dict[str, Any]:
        return {**asdict(self), "port": variant(self.port)}


@dataclass(frozen=True, slots=True)
class Playback:
    format: PcmFormat | None
    pcm: bytes
    first: AudioCursor
    next: AudioCursor
    lost_frames: int

    @classmethod
    def _read(cls, data: tuple[Any, bytes]) -> Playback:
        (fmt, first, next_cursor, lost), pcm = data
        return cls(
            _format(fmt) if fmt is not None else None,
            pcm,
            AudioCursor._read(first),
            AudioCursor._read(next_cursor),
            lost,
        )


class Audio:
    def __init__(self, session: _native.Session):
        self._native = session

    @property
    def aio(self) -> AsyncAudio:
        return AsyncAudio(self)

    @operation
    def status(self) -> Request[AudioStatus]:
        return Request(self._native.audio_status(), AudioStatus._read)

    @operation
    def feed_microphone(self, format: PcmFormat, pcm: BytesLike) -> Request[None]:
        """Enqueue PCM at its original rate. Inspect status().microphone for consumption."""
        return Request(
            self._native.feed_microphone(
                format.sample_rate_hz, format.channels, format.bits, binary(pcm)
            ),
            nothing,
        )

    @operation
    def clear_microphone(self) -> Request[None]:
        return Request(self._native.clear_microphone(), nothing)

    @operation
    def set_capture(self, port: PlaybackPort, enabled: bool) -> Request[None]:
        return Request(self._native.set_capture(variant(port), enabled), nothing)

    @operation
    def playback_since(
        self, port: PlaybackPort, cursor: AudioCursor | None = None
    ) -> Request[Playback]:
        """Pass the previous block's next cursor to continue on this port and capture epoch."""
        return Request(
            self._native.playback_since(variant(port), cursor._native() if cursor else None),
            Playback._read,
        )


class AsyncAudio(AsyncView[Audio]):
    status: Final = asynchronous(Audio.status)
    feed_microphone: Final = asynchronous(Audio.feed_microphone)
    clear_microphone: Final = asynchronous(Audio.clear_microphone)
    set_capture: Final = asynchronous(Audio.set_capture)
    playback_since: Final = asynchronous(Audio.playback_since)
