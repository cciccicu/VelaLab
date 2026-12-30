"""Unscaled RGB frames, lossless screenshots and geometry on a single observed LVGL page."""

from __future__ import annotations

from dataclasses import dataclass, field
from functools import cached_property
from pathlib import Path
from typing import Any, Final, Literal

from . import _native
from ._calls import AsyncView, Request, asynchronous, operation
from .errors import VelaError
from .presets import Model


class Frame:
    """One captured RGB888 buffer. captured is the host receipt time in UTC."""

    width: int
    height: int

    def __init__(self, native: _native.Frame, model: Model):
        self._native = native
        self.model = model
        self.width, self.height = model.screen
        self.captured: str = native.captured

    def __repr__(self) -> str:
        return f"<Frame {self.width}x{self.height} {self.captured}>"

    @cached_property
    def rgb(self) -> bytes:
        """Packed rows, no padding. Obtain a zero-copy Python view with memoryview(frame.rgb)."""
        return self._native.rgb

    @property
    def aio(self) -> AsyncFrame:
        return AsyncFrame(self)

    @operation
    def png(self) -> Request[bytes]:
        """Encode this sample, respecting the originating session's screen mask."""
        return Request(self._native.png(), bytes)


class AsyncFrame(AsyncView[Frame]):
    png: Final = asynchronous(Frame.png)


@dataclass(frozen=True, slots=True)
class Screenshot:
    instance: str
    path: Path
    screen: tuple[int, int]
    captured: str
    raw: bool
    png: bytes = field(repr=False)

    @classmethod
    def _read(cls, data: tuple[dict[str, Any], bytes]) -> Screenshot:
        row, png = data
        row["path"] = Path(row["path"])
        row["screen"] = tuple(row["screen"])
        return cls(png=png, **row)


Bounds = tuple[int, int, int, int]
WidgetProperty = Literal[
    "clickable",
    "click_focusable",
    "checkable",
    "scrollable",
    "press_lock",
    "event_bubble",
    "gesture_bubble",
    "advanced_hit_test",
    "floating",
    "overflow_visible",
    "checked",
    "focused",
    "focus_key",
    "edited",
    "hovered",
    "pressed",
    "scrolled",
    "disabled",
]


@dataclass(frozen=True, slots=True)
class WidgetNode:
    """Inclusive pixel bounds. visible=None means unknown. IDs only apply to this sample."""

    id: int
    parent: int | None
    kind: str
    text: str | None
    bounds: Bounds
    unclipped_bounds: Bounds | None
    properties: tuple[WidgetProperty, ...]
    visible: bool | None

    @property
    def center(self) -> tuple[int, int]:
        """Center of the clipped rectangle. Clickability and occlusion are independent."""
        left, top, right, bottom = self.bounds
        return (left + right) // 2, (top + bottom) // 2


@dataclass(frozen=True, slots=True)
class WidgetTree:
    """A stable sample in preorder. Queries are local and preserve the full page revision."""

    instance: str
    session: str
    screen: tuple[int, int]
    layer: Literal["active", "top", "system"]
    revision: str
    nodes: tuple[WidgetNode, ...]
    _tree: _native.WidgetTree = field(repr=False, compare=False)

    @classmethod
    def _read(cls, native: _native.WidgetTree) -> WidgetTree:
        data = native.data()
        data["screen"] = tuple(data["screen"])
        nodes = []
        for item in data.pop("nodes"):
            item["bounds"] = tuple(item["bounds"])
            item["properties"] = tuple(item["properties"])
            if item["unclipped_bounds"] is not None:
                item["unclipped_bounds"] = tuple(item["unclipped_bounds"])
            nodes.append(WidgetNode(**item))
        return cls(nodes=tuple(nodes), _tree=native, **data)

    def at(self, x: int, y: int) -> list[WidgetNode]:
        """All matches in logical widget coordinates, as selected by Rust WidgetTree.retain_at."""
        try:
            matches = set(self._tree.ids_at(x, y))
        except _native.Error as exc:
            raise VelaError._from_native(exc) from None
        return [node for node in self.nodes if node.id in matches]

    def _require_member(self, node: WidgetNode) -> None:
        # Identical IDs or text can reappear in another observation.
        if not any(item is node for item in self.nodes):
            raise ValueError("Widget does not belong to this observation")

    def children(self, node: WidgetNode | None = None) -> list[WidgetNode]:
        """Direct children in page order. With no argument, return the root nodes."""
        if node is not None:
            self._require_member(node)
        parent = node.id if node is not None else None
        return [item for item in self.nodes if item.parent == parent]

    def ancestors(self, node: WidgetNode) -> list[WidgetNode]:
        """Follow parent IDs within this observation, nearest parent first."""
        self._require_member(node)
        result = []
        # Preorder places every parent before its children.
        for item in reversed(self.nodes):
            if node.parent is None:
                break
            if item.id == node.parent:
                result.append(item)
                node = item
        return result

    def find_all(self, text: str, *, exact: bool = True) -> list[WidgetNode]:
        """Search extracted widget text. No OCR or automatic input."""
        return [
            node
            for node in self.nodes
            if node.text is not None and (node.text == text if exact else text in node.text)
        ]

    def find_one(self, text: str, *, exact: bool = True) -> WidgetNode:
        """Require a unique match. Raise LookupError for both zero and multiple matches."""
        found = self.find_all(text, exact=exact)
        if len(found) != 1:
            raise LookupError(f"Expected one widget matching {text!r}, found {len(found)}")
        return found[0]
