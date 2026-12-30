"""Optional integration suite, also run outside the checkout against a wheel."""

import asyncio
import datetime
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest

import velalab


async def test_development_setup(development_device: velalab.Device) -> None:
    """Fresh OTA, service-only startup and cold reconnect. No debugger or UI client."""
    device = development_device
    first = device.start()
    assert first.status.ready and first.status.bluetooth == "connected"
    assert first.status.debug is None
    prefs = first.guest_preferences
    assert prefs and prefs.locale and prefs.tutorial is False
    assert prefs.time_zone and prefs.time_zone_offset is not None
    assert prefs.setup_errno is None
    previous = device.session()
    assert previous.guest_info(17).echo == 17
    device.stop()

    second = await device.aio.start()
    assert second.status.ready and second.status.bluetooth == "connected"
    assert second.status.session and second.status.session != first.status.session
    assert second.guest_preferences and second.guest_preferences.tutorial is False
    assert second.guest_preferences.locale
    assert second.guest_preferences.time_zone == prefs.time_zone
    assert second.guest_preferences.setup_errno is None
    # A live worker for the same device must not accept the old session.
    with pytest.raises(velalab.VelaError) as stale:
        await previous.aio.guest_info(18)
    assert stale.value.code == velalab.ErrorCode.SESSION_CHANGED
    assert (await device.session().aio.guest_info(19)).echo == 19


async def test_boot_and_observe(
    instance: velalab.Device, tmp_path: Path, pytestconfig: pytest.Config
) -> None:
    assert not instance.status().device.running
    assert (await instance.aio.update_config(debug_service="disabled")).development_setup
    instance.update_config(debug_service="enabled")
    with instance.subscribe_status() as inventory:
        assert not next(inventory).device.running
        # A stopped instance has no events. Cancellation keeps the next change readable.
        with pytest.raises(asyncio.TimeoutError):
            await asyncio.wait_for(anext(inventory), timeout=0.05)
        with pytest.raises(velalab.VelaError) as timeout:
            inventory.recv(timeout=0.05)
        assert timeout.value.code == "timeout"

        boot = await instance.aio.start(debug=True)
        assert boot.status.debug and boot.guest_preferences
        assert inventory.wait_for(lambda state: state.device.running, timeout=5).device.running
        session = await instance.aio.session()
        assert session.id == boot.status.session
        assert session.wait_ready(timeout=5).boot_generation == 0
        view = await instance.aio.overview(
            tasks=True, registers=True, storage="/data", gdb_script=True
        )
        assert view.resources and view.tasks and view.storage and view.diagnostics, view.issues

        async with await session.aio.subscribe_frames() as frames:
            frame = await anext(frames)
            assert frames.latest().model == session.model
            assert len(frame.rgb) == frame.width * frame.height * 3
            assert (await frame.aio.png())[25] == 6  # PNG RGBA
        assert frames.closed
        raw = session.with_raw_screen()
        shot = raw.screenshot(tmp_path / "raw.png")
        assert shot.raw and shot.png == shot.path.read_bytes() and shot.png[25] == 2
        assert session.frame().png()[25] == 6  # mask is local to the handle
        await check_guest(session, tmp_path)
        await check_controls(session)
        cursor = await check_logs(session)
        await check_messages(session)
        if light := pytestconfig.getoption("--light-rpk"):
            await check_light_app(session, light, tmp_path)
        assert session.status().device.running
        instance.stop()
        stopped = await inventory.wait_for_async(lambda state: not state.device.running, timeout=5)
        assert stopped.device.instance == instance.instance
        # Closing from another thread must release a blocked reader without the GIL.
        with ThreadPoolExecutor(max_workers=1) as pool:
            read = pool.submit(next, inventory, None)
            inventory.close()
            assert read.result(timeout=3) is None
        assert inventory.closed
        with pytest.raises(velalab.VelaError) as stopped_cursor:
            instance.read_log("system", cursor=cursor)
        assert stopped_cursor.value.code == "session_changed"
        with pytest.raises(velalab.VelaError):
            session.interconnect.history()


async def check_controls(session: velalab.Session) -> None:
    await session.aio.wake()
    # Upper left lies outside the pill. No subsequent action should run.
    with pytest.raises(velalab.VelaError) as partial:
        await session.aio.interact([velalab.Delay(10), velalab.Tap(0, 0), velalab.Delay(100)])
    error = partial.value
    assert error.code == "invalid_argument" and error.delivery == "not_sent"
    assert len(error.completed) == 1
    step = error.completed[0]
    assert not isinstance(step, str) and step.kind == "delay" and not step.sent
    assert step.duration_ms == 10
    async with await session.aio.touch_down(96, 240) as touch:
        with pytest.raises(velalab.VelaError) as bad:
            await touch.move_to(0, 0)
        assert bad.value.code == "invalid_argument"
        await touch.move_to(96, 225)
    assert touch.closed
    with session.touch_down(96, 240) as finger:
        finger.up()
    assert finger.closed
    session.tap(96, 243)
    await session.aio.swipe(96, 230, 96, 250, duration_ms=60)
    assert await session.aio.set_time(datetime.datetime.now().astimezone())
    await session.hardware.aio.set_acceleration(200, -500, 810)
    reading = session.hardware.read()["acceleration"]
    assert reading.value == (200, -500, 810) and reading.samples is None
    assert reading.input.kind == "integer" and reading.input.unit == "mg"
    with pytest.raises(velalab.VelaError) as invalid:
        session.hardware.set_acceleration(16001, 0, 0)
    assert invalid.value.code == "invalid_argument"
    raw = await session.aio.hardware.raw()
    assert raw.platform == "bes" and raw.readings
    assert raw.readings.acceleration_mg == reading.value
    session.hardware.set_battery_level(65)
    assert (await session.aio.hardware.read())["battery_level"].value == 65
    with pytest.raises(velalab.VelaError) as unsupported:
        session.hardware.set_gnss(None)
    assert unsupported.value.code == "unsupported"


async def check_guest(session: velalab.Session, tmp_path: Path) -> None:
    guest = await session.aio.guest_info(42)
    assert guest.echo == 42 and guest.target == "n66@3.1.32"
    assert session.tasks().entries
    assert session.diagnostics().info.version == guest.version
    assert session.host_resources().rss_bytes > 0
    assert (await session.aio.storage("/data")).total_bytes > 0
    ports = session.status().debug
    assert ports and str(ports.gdb) in session.gdb_script()
    assert b"check" in await session.aio.shell("echo check")

    root = "/data/pytest"
    path = root + "/data.bin"
    files = session.files
    await files.aio.mkdir(root)
    assert files.stat(root).directory
    data = bytes(range(256)) * 17 + b"\0\xff"
    assert files.write_bytes(path, memoryview(data)) == len(data)
    st = await session.aio.files.stat(path)
    assert st.regular and st.size == len(data)
    assert [entry.name for entry in files.list(root)] == ["data.bin"]
    with pytest.raises(velalab.VelaError) as exists:
        await files.aio.write_bytes(path, b"lost")
    assert exists.value.code == "path_already_exists" and exists.value.guest_errno == -17
    assert files.read_bytes(path) == data
    host_copy = tmp_path / "guest.bin"
    assert await files.aio.get(path, host_copy) == len(data)
    assert host_copy.read_bytes() == data
    with pytest.raises(velalab.VelaError) as no_overwrite:
        files.get(path, host_copy)
    assert no_overwrite.value.code == "path_already_exists"
    assert files.write_bytes(path, b"", replace=True) == 0
    assert files.read_bytes(path) == b""
    assert files.put(host_copy, path, replace=True) == len(data)
    renamed = path + ".new"
    files.rename(path, renamed)
    assert await files.aio.read_bytes(renamed) == data
    files.remove(renamed)
    await files.aio.remove(root)
    with pytest.raises(velalab.VelaError) as absent:
        files.stat(path)
    assert absent.value.code == "path_not_found" and absent.value.guest_errno == -2

    terminal = await session.aio.terminal()
    async with terminal as shell:
        assert terminal.pid == shell.pid > 0
        pending = b"cd /data\npwd\necho terminal42\nexit\n"
        output = bytearray()
        deadline = asyncio.get_running_loop().time() + 8
        while not shell.closed:
            assert asyncio.get_running_loop().time() < deadline
            frame = await shell.step(pending)
            assert 0 <= frame.written <= len(pending)
            pending = pending[frame.written :]
            output.extend(frame.output)
            if not frame.output and not frame.written:
                await asyncio.sleep(0.01)
        assert not pending and b"/data" in output and b"terminal42" in output
    terminal.close()
    assert terminal.closed


async def check_light_app(session: velalab.Session, rpk: Path, tmp_path: Path) -> None:
    """Exercise the repository Light Lab example on a freshly created test device."""
    from io import BytesIO
    from zipfile import ZipFile

    package = "org.velalab.light"
    apps = session.apps
    installed = await apps.aio.install(rpk, if_changed=True)
    assert installed.status == "confirmed" and installed.verification
    skipped = apps.install(rpk.read_bytes(), if_changed=True)
    assert skipped.status == "skipped" and skipped.verification == installed.verification
    assert any(item.package == package for item in apps.registered())
    assert apps.stop(package) == "already_stopped"
    assert apps.data(package).pid is None

    payload = b"test\0\xff\x80"
    buf = BytesIO()
    filename = f"{package}/files/data.bin"
    with ZipFile(buf, "w") as archive:
        archive.writestr(f"{package}/files/", b"")
        archive.writestr(filename, payload)
    stats = await session.aio.apps.import_data(package, buf.getvalue())
    assert stats.bytes == len(payload) and stats.files == 1
    with pytest.raises(velalab.VelaError):
        apps.import_data(package, buf.getvalue())
    result = apps.export_data(package)
    assert result.archive
    with ZipFile(BytesIO(result.archive)) as backup:
        assert backup.read(filename) == payload
    path = tmp_path / "package.zip"
    assert (await apps.aio.export_data(package, path)).archive is None
    assert apps.clear_data(package) > 0
    assert apps.import_data(package, path).bytes == stats.bytes
    await apps.aio.clear_data(package)

    session.enable_app_events()
    session.wake()
    await apps.aio.launch(package)
    tree = await session.aio.wait_for_widgets("Light Lab", timeout=10)
    title = tree.find_one("Light Lab")
    parents = tree.ancestors(title)
    assert parents and parents[-1] in tree.children()
    assert title in tree.children(parents[0])
    assert title in tree.at(*title.center)
    before = apps.list(package).get(package)
    assert before and before.running and before.pid
    pid = await apps.aio.restart(package)
    assert pid != before.pid
    updated = session.wait_for_widgets("Light Lab", timeout=10)
    with pytest.raises(ValueError, match="observation"):
        updated.children(title)
    assert apps.stop(package) == "stopped"
    await apps.aio.uninstall(package)
    listing = apps.list(package)
    assert not listing.issues and listing.get(package) is None


async def check_logs(session: velalab.Session) -> velalab.LogCursor:
    b = await session.aio.read_log("system", lines=3)
    assert b.session == session.id
    assert b.source == "system" and b.live and b.cursor and b.collected_at.tzinfo
    assert len(b.entries) <= 3 and b.path == b.cursor.path
    c = session.read_log("system", errors_only=True, cursor=b.cursor)
    assert c.cursor and all(e.is_error for e in c.entries)
    with pytest.raises(velalab.VelaError) as err:
        session.read_log(lines=501)
    assert err.value.code == "invalid_argument"
    async with await session.aio.subscribe_logs("quickapp", interval=1) as logs:
        first = await anext(logs)
        assert first.cursor and first.session == session.id
        with pytest.raises(velalab.VelaError) as expired:
            logs.recv(timeout=0.02)
        assert expired.value.code == "timeout" and not logs.closed
        waiting = asyncio.create_task(anext(logs))
        await asyncio.sleep(0)
        with pytest.raises(velalab.VelaError) as busy:
            await anext(logs)
        assert busy.value.code == "busy"
        logs.close()
        with pytest.raises(StopAsyncIteration):
            await asyncio.wait_for(waiting, 2)
    return c.cursor


async def check_messages(session: velalab.Session) -> None:
    bus = session.interconnect
    first = bus.history()
    assert first.cursor.session == session.id
    async with await session.aio.interconnect.subscribe(cursor=first.cursor) as messages:
        assert (await anext(messages)).messages == []
        with pytest.raises(asyncio.TimeoutError):
            await asyncio.wait_for(anext(messages), 0.05)
        assert not messages.closed
    with pytest.raises(velalab.VelaError) as stale:
        bus.history(cursor=velalab.MessageCursor("different-session", 0))
    assert stale.value.code == "session_changed"
    with pytest.raises(velalab.VelaError) as ahead:
        bus.history(cursor=velalab.MessageCursor(session.id, first.cursor.after + 100))
    assert ahead.value.code == "invalid_argument"


async def test_relay_round_trip(relay: tuple[velalab.Device, Path]) -> None:
    """Stock firmware, real JS pressure subscription and phone link."""
    import json

    device, rpk = relay
    await device.aio.start(debug=True)
    session = device.session()
    package = "org.velalab.relay"
    assert session.apps.install(rpk).status == "confirmed"
    link = session.interconnect
    session.enable_app_events()
    assert session.model.supports("barometer")
    session.hardware.set_barometer(96917, 2234)
    raw = session.hardware.raw().readings
    assert raw is not None and (raw.baro_pa, raw.baro_centi_c) == (96917, 2234)
    session.wake()
    cursor = link.history().cursor
    async with (
        await link.aio.subscribe(package, cursor=cursor) as messages,
        await session.aio.subscribe_logs("navigation", interval=0.25) as logs,
    ):
        assert next(logs).cursor
        assert (await anext(messages)).cursor == cursor
        with pytest.raises(asyncio.TimeoutError):
            await asyncio.wait_for(anext(messages), 0.05)
        await session.aio.apps.restart(package)
        await link.aio.set_peer(package, "connected")
        ready = await messages.arecv(timeout=10)
        assert any(
            m.direction == "from_device" and json.loads(m.data)["kind"] == "ready"
            for m in ready.messages
        )
        payload = b'{"kind":"read","ticket":"8e43bc70"}'
        sent = await session.aio.interconnect.send(package, memoryview(payload))
        records = []
        for _ in range(2):
            batch = await messages.arecv(timeout=8)
            assert not batch.missed
            records.extend(batch.messages)
            if any(m.direction == "from_device" for m in records):
                break
        assert (
            records[0].id == sent
            and records[0].data == payload
            and records[0].direction == "to_device"
        )
        reply = next(m for m in records if m.direction == "from_device")
        assert reply.at.tzinfo and reply.id > sent
        sample = json.loads(reply.data)
        assert sample["ticket"] == "8e43bc70" and sample["hpa"] == pytest.approx(969.17, abs=0.02)
        assert session.wait_for_widgets("8e43bc70", timeout=5).find_all("969.17")
        after = session.hardware.raw().readings
        assert after and after.baro_samples and after.baro_samples > (raw.baro_samples or 0)
        assert (await logs.arecv(timeout=5)).entries
        filtered = link.history("org.velalab.unrelated", cursor=cursor)
        assert filtered.cursor.after >= reply.id and not filtered.messages
        assert not link.history(package, cursor=filtered.cursor).messages
        data = b"\xff\x00\x80"
        queued = link.send(package, data)
        binary = messages.recv(timeout=5)
        assert any(m.id == queued and m.data == data for m in binary.messages)
        await link.aio.set_peer(package, "disconnected")
    assert session.status().device.running


async def test_gnss_loss_and_recovery(gnss_rpk: Path, development_device: velalab.Device) -> None:
    """Install on the first boot. Check Fix Lab callbacks after a cold start."""
    from velalab.hardware import GnssSignal

    device = development_device
    # Installation and pairing need no UI. Some stock pairing reminders can
    # cover an app for longer than the panel stays lit on the first boot.
    first_boot = await device.aio.start()
    assert first_boot.status.ready and first_boot.status.bluetooth == "connected"
    assert device.session().apps.install(gnss_rpk).status == "confirmed"
    await device.aio.stop()

    started = await device.aio.start(debug=True)
    assert started.status.ready and started.status.bluetooth == "connected"
    assert started.status.session != first_boot.status.session
    session = device.session()
    assert session.model.supports("gnss")
    hardware = session.hardware
    session.wake()
    session.apps.launch("org.velalab.gnss")
    # Let the launcher animation settle before inspecting the new page.
    await asyncio.sleep(1.5)
    page = await session.aio.wait_for_widgets("Start", timeout=15)
    hardware.set_gnss(velalab.GnssFix(31230400, 121473700, 150, 230, 840))
    session.tap(*page.find_one("Start").center)
    first = await session.aio.wait_for_widgets("31.23040", timeout=24)
    assert first.find_one("121.47370")
    assert first.find_one("2.3 m/s", exact=False)

    await hardware.aio.set_gnss(None)
    loss = hardware.read()["gnss"]
    assert loss.value == GnssSignal(False)
    assert loss.samples is not None and loss.samples > 0
    # A missing signal must not generate new valid fixes. The UI may keep its
    # previous result, and a sample already in the driver may arrive late.
    await asyncio.sleep(2)
    assert hardware.read()["gnss"].samples == loss.samples

    await hardware.aio.set_gnss(velalab.GnssFix(-33868820, 151209300, 110, 680, 2816))
    second = await session.aio.wait_for_widgets("-33.86882", timeout=18)
    assert second.find_one("151.20930")
    assert second.find_one("6.8 m/s", exact=False)
    recovered = hardware.read()["gnss"]
    assert recovered.value == GnssSignal(True)
    assert recovered.samples is not None and recovered.samples > loss.samples
    session.tap(*second.find_one("Stop").center)
    assert (await session.aio.wait_for_widgets("Stopped", timeout=6)).find_one("Start")
