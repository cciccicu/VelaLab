import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import report


class ReportTests(unittest.TestCase):
    board = "n66@3.1.32"
    alias = "n66nfc@3.1.32"
    row = {"target": board, "product": "miwear.watch.n66cn",
           "url": "https://example.org/band.bin", "bytes": 3,
           "sha256": "a" * 64, "ap_sha256": "b" * 64}
    asset = {"file": "band.bin", "product": "miwear.watch.n66cn",
             "version": "3.1.32", "bytes": 3, "sha256": "a" * 64}

    def selections(self, *extra):
        output = report.MARKER + json.dumps([self.row, *extra])
        return report.registry("running 1 test\n" + output + "\ntest result: ok")

    def test_shared_bytes_and_app_images_do_not_share_execution_evidence(self):
        other = dict(self.row, target="n66@3.1.35", sha256="c" * 64,
                     url="https://example.org/other.bin")
        catalog = self.selections(dict(self.row, target=self.alias,
                                       product="miwear.watch.n66nfc"), other)
        run = {"target": self.board, "ota_url": self.row["url"], "bytes": 32785,
               "info": {"target": self.board}, "optional": {"apps": 0, "app": None}}
        data = report.compare([self.asset], catalog, [("observations", 1, run)])
        package, = data["packages"]
        self.assertEqual(package["selected_by"], [self.board, self.alias])
        standard, separate, nfc = data["targets"]
        self.assertEqual(standard["runs"][0]["passed"], ["guest", "files", "apps_list"])
        self.assertEqual(nfc["runs"], [])
        self.assertEqual(separate["runs"], [])
        self.assertEqual(separate["published_as"], [])

    def test_a_shared_asset_does_not_register_every_product_name(self):
        url = "https://example.org/alias.bin"
        alias = dict(self.asset, product="miwear.watch.n66nfc", sources=[url])
        data = report.compare([self.asset, alias, dict(alias)], self.selections(), [])
        package, = data["packages"]
        self.assertEqual(package["selected_by"], [self.board])
        self.assertEqual(package["unselected_products"], {"miwear.watch.n66nfc@3.1.32": [url]})

    def test_selected_address_requires_its_own_release_and_digest(self):
        current = dict(self.asset, sources=[self.row["url"]])
        mirror = dict(self.asset, sources=["https://example.org/mirror.bin"])
        mislabeled = dict(current, version="3.1.33")
        for assets, listed in [([current, mirror], True), ([mirror], False),
                               ([mislabeled, mirror], False)]:
            target, = report.compare(assets, self.selections(), [])["targets"]
            self.assertEqual(target["source_listed"], listed)
            self.assertEqual(target["published_as"], [self.row["product"]])
        changed = dict(current, sha256="d" * 64)
        for assets in ([changed, mirror], [current, changed]):
            with self.assertRaises(ValueError):
                report.compare(assets, self.selections(), [])

    def test_new_content_at_the_same_version_is_still_unregistered(self):
        url = "https://example.org/reissued.bin"
        reissued = dict(self.asset, sha256="d" * 64, sources=[url])
        data = report.compare([self.asset, reissued], self.selections(), [])
        original, updated = data["packages"]
        self.assertEqual(original["unselected_products"], {})
        self.assertEqual(updated["selected_by"], [])
        self.assertEqual(updated["unselected_products"], {"miwear.watch.n66cn@3.1.32": [url]})

    def test_shared_full_package_requires_one_payload_across_urls(self):
        mirrored = dict(self.row, target=self.alias, url="https://example.org/mirror.bin")
        self.assertEqual(len(self.selections(mirrored)), 2)
        for row in (dict(mirrored, ap_sha256="c" * 64), dict(mirrored, bytes=5),
                    dict(mirrored, bytes=True)):
            with self.assertRaises(ValueError):
                self.selections(row)

    def test_preserve_counts_without_interpreting_malformed_observations(self):
        extra = {"apps": 0, "faces": {"count": 7}, "app": {"pid": 23, "restart": 24}}
        run = {"target": self.board, "boot_ms": 12000, "nodes": 39, "optional": extra}
        result = report.evidence(run)
        self.assertEqual((result["nodes"], result["face_count"]), (39, 7))
        self.assertEqual((result["pid"], result["restart_pid"]), (23, 24))
        self.assertIn("apps_list", result["passed"])
        extra = {"apps": False, "faces": {"count": None}, "app": {"pid": True, "restart": 0}}
        bad = report.evidence(dict(run, boot_ms=-1, nodes="3", nsh=False,
                                   bytes=32785.0, optional=extra))
        self.assertEqual(bad["passed"], [])
        for field in ("boot_ms", "nodes", "face_count", "pid", "restart_pid"):
            self.assertIsNone(bad[field])

    def complete_run(self):
        package = "org.velalab.pulsepad"
        task = {"package": package, "pid": 3, "running": True}
        progress = {"counter": "PulsePad / 1", "detail": ["Keys entered", "1", "Last ten", "3", "Back"]}
        app = {"pid": 3, "restart": 4, "install": {"files": 8}, "pulsepad": True,
               "package": package, "state": {"apps": [task]}, "input": progress,
               "stop": True, "uninstalled": True, "layer": "active", "nodes": 140, "screen": True}
        first = {"id": "A", "current": True}
        second = {"id": "B", "current": True}
        change = dict(original=first, other=dict(second, current=False), selected=second, restored=first)
        optional = {"bluetooth": "connected", "faces": {"count": 2}, "face_change": change, "apps": 0,
                    "face_roundtrip": True, "application": True, "app": app}
        sample = {"target": self.board}
        info = dict(sample, requests=2, uptime_ms=100, service_start_ms=50, echo=0)
        last = dict(info, requests=4, uptime_ms=150, echo=0xffffffff)
        faults = dict(instance="check-a", session="one", uart=[], last_reset=None,
                      live={"qmp": "running"}, live_error=None)
        expected = {"Ok": {"ScreenTimeout": {"Milliseconds": 30_000}}}
        setting = {"key": "ScreenTimeout", "published": expected, "live": expected}
        run = dict(sample, bytes=32785, setup="sent", info=info, last=last,
                   screenshot=True, screen_timeout=setting, faults=faults,
                   nodes=1, nsh=0, stopped=True, completed=True, optional=optional)
        return run

    def test_system_verification_does_not_depend_on_application_support(self):
        run = self.complete_run()
        extra = dict(run["optional"], errors={"apps": "not available"})
        for name in ("app", "application", "apps"):
            del extra[name]
        run["optional"] = extra
        actual = report.evidence(run)
        self.assertTrue(actual["system"])
        self.assertFalse(actual["interactive"])
        self.assertEqual(set(actual["passed"]), report.SYSTEM)
        self.assertEqual(actual["errors"], ["optional.apps"])
        for change in (dict(stopped=False), dict(last={}), dict(screen_timeout=None),
                       dict(screenshot=None), dict(errors={"optional.apps": "unexpected"}),
                       dict(optional=dict(extra, errors={"faces": "timeout"})),
                       dict(optional=dict(extra, errors={"new": "unknown"})),
                       dict(optional=dict(extra, face_change={})),
                       dict(faults=dict(run["faults"], uart=["panic"]))):
            self.assertFalse(report.evidence(dict(run, **change))["system"], change)

    def test_application_failure_preserves_the_device_result_only(self):
        run = self.complete_run()
        extra = run["optional"]
        for app in (dict(extra["app"], errors={"launch": "rejected"}),
                    dict(extra["app"], screen=False),
                    dict(extra["app"], stop=False)):
            result = report.evidence(dict(run, optional=dict(extra, app=app)))
            self.assertTrue(result["system"])
            self.assertFalse(result["interactive"])

    def test_full_interaction_requires_one_complete_error_free_run(self):
        run = self.complete_run()
        info, last, faults = run["info"], run["last"], run["faults"]
        setting, optional = run["screen_timeout"], run["optional"]
        change, app = optional["face_change"], optional["app"]
        first, second = change["original"], change["selected"]
        progress, task = app["input"], app["state"]["apps"][0]
        self.assertTrue(report.evidence(run)["system"])
        self.assertTrue(report.evidence(run)["interactive"])
        for changed in (None, dict(change, selected=first), dict(change, restored=second),
                        dict(change, other=first, selected=first)):
            result = report.evidence(dict(run, optional=dict(optional, face_change=changed)))
            self.assertEqual(result["errors"], ["evidence.face_change"])
        for updated, field in (
                (dict(app, package="another.app"), "task"),
                (dict(app, state={"apps": [dict(task, running=None)]}), "task"),
                (dict(app, state={"apps": [dict(task, pid=4)]}), "task"),
                (dict(app, input=dict(progress, counter="PulsePad / 0")), "input"),
                (dict(app, input=dict(progress, detail=["Keys entered", "1", "Last ten", "Back"])), "input")):
            result = report.evidence(dict(run, optional=dict(optional, app=updated)))
            self.assertEqual(result["errors"], ["evidence." + field])
            self.assertFalse(result["interactive"])
        for changed, field in (
                (dict(run, last=dict(last, service_start_ms=70)), "boot"),
                (dict(run, last=dict(info, echo=0xffffffff)), "boot"),
                (dict(run, info=dict(info, echo=False)), "echo"),
                (dict(run, last=dict(last, echo=0)), "echo"),
                (dict(run, nsh=1), "echo"),
                (dict(run, faults=dict(faults, session=[])), "faults"),
                (dict(run, faults=dict(faults, uart=["panic"])), "faults"),
                (dict(run, faults=dict(faults, last_reset={})), "faults"),
                (dict(run, faults=dict(faults, live=None)), "faults"),
                (dict(run, screenshot=False), "screenshot"),
                (dict(run, optional=dict(optional, app=dict(app, screen=None))), "app_screen"),
                (dict(run, optional=dict(optional, app=dict(app, layer="system"))), "app_tree"),
                (dict(run, screen_timeout=None), "screen_timeout"),
                (dict(run, screen_timeout=dict(setting, published={"Ok": None})), "screen_timeout")):
            result = report.evidence(changed)
            self.assertEqual(result["errors"], ["evidence." + field])
            self.assertFalse(result["interactive"])
        for changed in (dict(run, stopped=False), dict(run, last=None),
                        dict(run, errors={"clock": "timeout"}),
                        dict(run, optional=dict(optional, errors={"log": "busy"})),
                        dict(run, optional=dict(optional, app=dict(app, restart=True))),
                        dict(run, optional=dict(optional, app=dict(app, pulsepad=False)))):
            self.assertFalse(report.evidence(changed)["interactive"])
        with self.assertRaisesRegex(ValueError, "another target"):
            report.evidence(dict(run, last={"target": self.alias}))

    def test_observations_do_not_merge_partial_attempts(self):
        run = {"target": self.board, "ota_url": self.row["url"]}
        first = dict(run, nodes=10, optional={"app": {"pid": 4, "restart": 4,
                                                      "errors": {"restart": "same PID"}}})
        second = dict(run, errors={"nodes": "no tree"}, optional={"face_roundtrip": True})
        data = report.compare([], self.selections(), [("a", 1, first), ("a", 2, second)])
        a, b = data["targets"][0]["runs"]
        self.assertEqual(a["passed"], ["tree", "launch"])
        self.assertEqual(a["errors"], ["app.restart"])
        self.assertEqual(b["passed"], ["face_roundtrip"])
        self.assertEqual(b["errors"], ["nodes"])

    def test_duplicate_session_cannot_be_counted_again_under_another_filename(self):
        faults = dict(instance="check-a", session="one")
        run = {"target": self.board, "ota_url": self.row["url"], "faults": faults}
        with self.assertRaisesRegex(ValueError, "copy:3: duplicate .* original:9"):
            report.compare([], self.selections(), [("original", 9, run), ("copy", 3, run)])
        other = dict(run, faults=dict(faults, session="two"))
        data = report.compare([], self.selections(), [("a", 1, run), ("b", 1, other)])
        self.assertEqual(len(data["targets"][0]["runs"]), 2)

    def test_missing_url_different_url_or_another_board_is_unmatched(self):
        run = {"target": self.board}
        attempts = [run, dict(run, ota_url="other"),
                    dict(run, target=self.alias, ota_url=self.row["url"])]
        data = report.compare([], self.selections(), [("x", i, r) for i, r in enumerate(attempts)])
        self.assertEqual(len(data["unmatched_runs"]), 3)
        self.assertEqual(data["targets"][0]["runs"], [])

    def test_report_points_to_the_first_unrelated_or_broken_record(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "batch.ndjson"
            for invalid in ('{"ok":true}', '[', '[]'):
                path.write_text(json.dumps({"target": self.board}) + "\n" + invalid,
                                encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "batch.ndjson:2:"):
                    list(report.read_runs([path]))

    def test_prefix_is_not_a_package_and_sizes_must_match(self):
        unresolved = {"file": "short.bin", "sha256_prefix": "a" * 8}
        data = report.compare([unresolved], self.selections(), [])
        self.assertEqual(data["unresolved"], ["short.bin"])
        self.assertEqual(data["packages"], [])
        with self.assertRaisesRegex(ValueError, "byte count"):
            report.compare([dict(self.asset, bytes=1)], self.selections(), [])

    def test_inconsistent_guest_or_export_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "another target"):
            report.evidence({"target": self.board, "info": {"target": self.alias}})
        for row in (self.row, dict(self.row, target=self.alias, bytes=4),
                    dict(self.row, target=self.alias, ap_sha256="bad")):
            with self.assertRaises(ValueError):
                self.selections(row)
        with self.assertRaises(ValueError):
            report.registry("no tests found")


if __name__ == "__main__":
    unittest.main()
