"""Single-consumer, explicitly closeable Rust subscriptions."""

from __future__ import annotations

import math
import threading
from collections.abc import AsyncIterator, Callable, Iterator
from time import monotonic
from types import TracebackType
from typing import Any, Generic, TypeVar

from . import _native
from .errors import ErrorCode, OperationError, VelaError

T = TypeVar("T")
S = TypeVar("S", bound="Subscription[Any]")


class Subscription(Iterator[T], AsyncIterator[T], Generic[T]):
    """Read via for, async for, recv or arecv. Only one read can be in flight.

    close() interrupts readers on other threads and leaves the emulator running.
    A caller timeout does not close a subscription or retry an operation.
    """

    def __init__(self, stream: _native.Stream, decode: Callable[[Any], T]):
        self._stream = stream
        self._decode = decode
        self._reading = threading.Lock()
        self._closed = False

    @property
    def closed(self) -> bool:
        return self._closed

    def close(self) -> None:
        """Stop delivery and interrupt a blocked reader. Calling close again is safe."""
        self._closed = True
        self._stream.close()

    def __enter__(self: S) -> S:
        return self

    def __exit__(
        self, kind: type[BaseException] | None, exc: BaseException | None, tb: TracebackType | None
    ) -> None:
        self.close()

    async def __aenter__(self: S) -> S:
        return self

    async def __aexit__(
        self, kind: type[BaseException] | None, exc: BaseException | None, tb: TracebackType | None
    ) -> None:
        self.close()

    def _begin(self) -> None:
        if not self._reading.acquire(blocking=False):
            raise VelaError(OperationError(ErrorCode.BUSY, "Already reading this subscription"))

    def _error(self, error: _native.Error) -> VelaError:
        cause = VelaError._from_native(error)
        if cause.code not in (ErrorCode.TIMEOUT, ErrorCode.INVALID_ARGUMENT):
            self.close()
        return cause

    def recv(self, *, timeout: float | None = None) -> T:
        """Return the next item. Raise StopIteration after close. Timeout is in host seconds."""
        self._begin()
        try:
            item = self._stream.recv(timeout).wait()
            if item is None:
                raise StopIteration
            result = self._decode(item)
            self._stream.ack()
            return result
        except _native.Error as exc:
            raise self._error(exc) from None
        finally:
            self._reading.release()

    async def arecv(self, *, timeout: float | None = None) -> T:
        """Cancellable asynchronous receive. Raise StopAsyncIteration after close."""
        self._begin()
        try:
            item = await self._stream.recv(timeout).aio()
            if item is None:
                raise StopAsyncIteration
            result = self._decode(item)
            self._stream.ack()
            return result
        except _native.Error as exc:
            raise self._error(exc) from None
        finally:
            self._reading.release()

    def __next__(self) -> T:
        return self.recv()

    async def __anext__(self) -> T:
        return await self.arecv()


class LatestSubscription(Subscription[T]):
    """Only the newest state is retained. The first sample is available immediately."""

    def latest(self) -> T:
        """Read the current sample without consuming an event, including silent counter changes."""
        try:
            item = self._stream.latest()
            if item is None:
                raise StopIteration
            return self._decode(item)
        except _native.Error as exc:
            raise self._error(exc) from None

    def wait_for(self, predicate: Callable[[T], bool], *, timeout: float | None = None) -> T:
        """Consume samples through the first match, with one total deadline in host seconds.

        This observes the stream. A timeout leaves it open and has no device side effects.
        """
        end = _deadline(timeout)
        while True:
            item = self.recv(timeout=_remaining(end))
            if predicate(item):
                return item

    async def wait_for_async(
        self, predicate: Callable[[T], bool], *, timeout: float | None = None
    ) -> T:
        """Asynchronously consume samples through the first match. The predicate is synchronous."""
        end = _deadline(timeout)
        while True:
            item = await self.arecv(timeout=_remaining(end))
            if predicate(item):
                return item


def _deadline(timeout: float | None) -> float | None:
    if timeout is None:
        return None
    if timeout <= 0 or not math.isfinite(timeout):
        raise VelaError(OperationError(ErrorCode.INVALID_ARGUMENT, "expected positive timeout"))
    return monotonic() + timeout


def _remaining(end: float | None) -> float | None:
    if end is None:
        return None
    remaining = end - monotonic()
    if remaining <= 0:
        raise VelaError(OperationError(ErrorCode.TIMEOUT, "no matching sample before deadline"))
    return remaining
