"""VelaLab emulator SDK. Construct Host(root) to open a local VelaLab installation."""

from ._native import __version__ as __version__
from .audio import PcmFormat
from .official import OfficialDevice, OfficialHost, OfficialScreen, OfficialSession
from .client import Device, Host, Session
from .companion import Notice
from .deploy import Failure
from .errors import ErrorCode, OperationError, VelaError
from .guest import offline
from .hardware import GnssFix
from .inputs import ButtonPress, Crown, Delay, KeepAwake, ScreenOff, Swipe, Tap, Wake
from .interconnect import Message, MessageBatch, MessageCursor
from .logs import JsFrame, LogBatch, LogCursor, LogEntry
from .presets import Model, model, models
from .receipts import Deployment, InputStep, Installation, ModuleFailure, ReadbackFailure
from .settings import PublicationError, TimeWindow
from .streams import LatestSubscription, Subscription
from .weather import City, Weather

__all__ = [
    "ButtonPress",
    "City",
    "Crown",
    "Delay",
    "Deployment",
    "Device",
    "ErrorCode",
    "Failure",
    "GnssFix",
    "Host",
    "OfficialHost",
    "OfficialDevice",
    "OfficialSession",
    "OfficialScreen",
    "InputStep",
    "Installation",
    "JsFrame",
    "LatestSubscription",
    "LogBatch",
    "LogCursor",
    "LogEntry",
    "Message",
    "MessageBatch",
    "MessageCursor",
    "Model",
    "ModuleFailure",
    "Notice",
    "OperationError",
    "PcmFormat",
    "PublicationError",
    "ReadbackFailure",
    "Session",
    "Subscription",
    "Swipe",
    "Tap",
    "TimeWindow",
    "VelaError",
    "Wake",
    "ScreenOff",
    "KeepAwake",
    "Weather",
    "model",
    "models",
    "offline",
]
