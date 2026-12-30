"""Bind one operation to a blocking method and an asyncio view with the same parameters."""

from __future__ import annotations

from collections.abc import Callable, Coroutine
from functools import wraps
from inspect import signature
from typing import Any, Concatenate, Generic, ParamSpec, TypeVar

from . import _native
from .errors import VelaError

P = ParamSpec("P")
C = TypeVar("C")
T = TypeVar("T")


class Request(Generic[T]):
    """Construction is cheap. Work starts in Rust at wait() or aio()."""

    def __init__(self, task: _native.Task, decode: Callable[[Any], T]):
        self.task = task
        self.decode = decode


class AsyncView(Generic[C]):
    """An asynchronous view of the very same handle, including its session ID.

    Each derived class binds Final methods with asynchronous(). This preserves the
    sync signature in IDEs without maintaining a second copy of the parameters.
    """

    def __init__(self, client: C):
        self._client = client


def operation(plan: Callable[P, Request[T]]) -> Callable[P, T]:
    @wraps(plan)
    def run(*args: P.args, **kwargs: P.kwargs) -> T:
        try:
            request = plan(*args, **kwargs)
            return request.decode(request.task.wait())
        except _native.Error as exc:
            raise VelaError._from_native(exc) from None

    # Show the public return type in help(), inspect and notebook tooltips.
    sig = signature(plan)
    result = str(sig.return_annotation).removeprefix("Request[").removesuffix("]")
    run.__dict__["__signature__"] = sig.replace(return_annotation=result)
    run.__annotations__ = {**plan.__annotations__, "return": result}
    return run


def asynchronous(
    method: Callable[Concatenate[C, P], T],
) -> Callable[Concatenate[AsyncView[C], P], Coroutine[Any, Any, T]]:
    """Give an explicit async method the sync method's signature and implementation."""
    plan: Callable[Concatenate[C, P], Request[T]] = method.__dict__["__wrapped__"]

    @wraps(method)
    async def run(self: AsyncView[C], /, *args: P.args, **kwargs: P.kwargs) -> T:
        try:
            request = plan(self._client, *args, **kwargs)
            return request.decode(await request.task.aio())
        except _native.Error as exc:
            raise VelaError._from_native(exc) from None

    return run


def nothing(_: object) -> None:
    return None
