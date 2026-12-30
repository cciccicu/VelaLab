"""Test real Rust deployment inspection without requiring a running guest."""

from pathlib import Path
from zipfile import ZipFile

import pytest

from velalab import (
    ErrorCode,
    Failure,
    Host,
    Installation,
    ModuleFailure,
    ReadbackFailure,
    VelaError,
)
from velalab.deploy import RpkInfo
from velalab.errors import OperationError


async def test_batch_retains_every_target(tmp_path: Path) -> None:
    rpk = tmp_path / "probe.rpk"
    with ZipFile(rpk, "w") as package:
        package.writestr("manifest.json", '{"package":"org.velalab.probe","versionCode":14}')
        package.writestr("app.js", "export default {}")
    host = Host.from_paths(worker=tmp_path / "worker", qemu=tmp_path / "qemu", instances=tmp_path)
    result = await host.aio.deploy(rpk, ["absent1", "absent2"], kind="quick_app")
    assert result.failed == 2 and len(result.devices) == 2
    assert result.artifact.path == rpk.resolve()
    assert isinstance(result.artifact.contents, RpkInfo)
    assert result.artifact.contents.version_code == 14
    assert [r.instance for r in result.devices] == ["absent1", "absent2"]
    for row in result.devices:
        assert isinstance(row.outcome, Failure)
        assert row.outcome.cause.code == "instance_not_found"
        assert row.outcome.receipt is None
    assert "Err" in result.raw["devices"][0]["outcome"]
    with pytest.raises(VelaError) as mismatch:
        host.deploy(rpk, ["absent1"], kind="watchface")
    assert mismatch.value.code == "invalid_argument"
    with pytest.raises(VelaError):
        host.deploy(rpk, ["absent1", "absent1"], kind="quick_app")


def test_receipts_distinguish_pending_and_rejected() -> None:
    row = {
        "status": "accepted",
        "details": {
            "Canopus": {
                "id": "lab_water",
                "result": "reboot_required",
                "confirmed": False,
                "reboot_required": True,
                "requested_version": 2,
                "observed": None,
            }
        },
        "verification": None,
    }
    pending = Installation._read(row)
    assert pending.status == "accepted" and pending.reboot_required
    assert pending.raw == row
    nack = {
        "Rejected": {"id": "missing", "result": "disallowed", "supervisor": None, "observed": None}
    }
    failure = VelaError(OperationError(ErrorCode.MODULE_FAILED, "disallowed"), receipt=nack)
    assert failure.raw_receipt == nack
    assert isinstance(failure.receipt, ModuleFailure) and failure.receipt.result == "disallowed"
    ack = {"Readback": {"id": "lab_water", "reboot_required": None, "reason": "timeout"}}
    unverified = VelaError(OperationError(ErrorCode.READBACK_FAILED, "query failed"), receipt=ack)
    assert unverified.raw_receipt == ack
    assert isinstance(unverified.receipt, ReadbackFailure)
    assert unverified.receipt.reboot_required is None
