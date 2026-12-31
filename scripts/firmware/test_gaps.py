import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from audit import ARCHIVES, MIRROR, PRIMARY
from gaps import gaps, hints, mirror_history


class GapTests(unittest.TestCase):
    def test_history_keeps_retired_builds_separate_and_uses_the_snapshot_revision(self):
        ref, older = "a" * 40, "b" * 40

        def snapshot(host, versions):
            product = "miwear.watch.o66gl"
            releases = []
            for version in versions:
                name = f"{product}_v{version}_full_12345678.bin"
                item = {"file": name, "hash": "12345678", "size": 123,
                        "url": f"https://{host}/{name}"}
                releases.append({"version": "v" + version, "full": [item]})
            return json.dumps({"devices": [{"code": product, "releases": releases}]}).encode()

        current = snapshot("now.invalid", ["3.2.7"])
        previous = snapshot("old.invalid", ["3.2.7", "3.2.1"])

        def git(cmd, env, timeout):
            self.assertEqual(env["GIT_ALLOW_PROTOCOL"], "")
            if cmd[3] == "rev-parse":
                return b"false\n"
            if cmd[3] == "log":
                self.assertIn("--full-history", cmd)
                self.assertIn(ref, cmd)
                return f"{ref}\n{ref}\n{older}\n".encode()
            return {f"{ref}:docs/data.json": current, f"{older}:docs/data.json": previous}[cmd[-1]]

        with tempfile.TemporaryDirectory() as tmp, patch("gaps.subprocess.check_output", git):
            path = Path(tmp)
            (path / "mirror.ref").write_text(f"{ref}\tHEAD\n", encoding="utf-8")
            (path / "mirror.json").write_bytes(current)
            report = mirror_history(path, path)
            self.assertEqual((report["snapshots"], report["files"]), (2, 2))
            item, = report["unlisted"]
            self.assertEqual((item["revision"], item["version"]), (older, "3.2.1"))
            self.assertNotIn("sha256", item)
            (path / "mirror.json").write_bytes(previous)
            with self.assertRaisesRegex(ValueError, "disagrees"):
                mirror_history(path, path)

    def test_shallow_clone_cannot_establish_missing_versions(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            (path / "mirror.ref").write_text("a" * 40 + "\tHEAD", encoding="utf-8")
            with patch("gaps.subprocess.check_output", return_value=b"true\n"):
                with self.assertRaisesRegex(ValueError, "complete clone"):
                    mirror_history(path, path)

    def test_both_endpoints_require_product_and_version(self):
        code = "miwear.watch.q66tc"
        full = {("miwear.watch.q66cn", "4.1.10"), (code, "4.1.11")}
        deltas = [(code, "4.1.2", "4.1.10"), (code, "4.1.10", "4.1.11"),
                  (code, "4.1.2", "4.1.10"), ("miwear.watch.m66", "1.0.1", "1.0.2")]
        self.assertEqual(gaps(full, deltas), {
            "from": {code: ["4.1.2", "4.1.10"]}, "to": {code: ["4.1.10"]}})

    def test_current_refs_only_and_no_unrelated_downloads(self):
        code = "miwear.watch.o66cn"
        tag = f"firmware-{code}-v3.1.23-aaaaaaaa"
        name = f"{code}_v3.1.23_from_v3.1.16_incremental_12345678.bin"
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            (path / "mirror.json").write_text('{"devices":[]}', encoding="utf-8")
            (path / (MIRROR.split("/")[0] + ".refs")).touch()
            owner = PRIMARY.split("/")[0]
            refs = path / f"{owner}.refs"
            refs.write_text(f"abc refs/tags/{tag}\n", encoding="utf-8")
            url = f"/{PRIMARY}/releases/download/{tag}/"
            html = "".join(f'<li><a href="{url}{asset}"></a></li>'
                           for asset in [name, name.replace("_from_v3.1.16_incremental_", "_full_")])
            (path / f"{owner}-{tag}.html").write_text(html, encoding="utf-8")
            self.assertEqual(list(hints(path)), [(code, "3.1.16", "3.1.23")])
            refs.write_text("", encoding="utf-8")
            self.assertEqual(list(hints(path)), [])
            # A new release can already exist while the JSON index still lags.
            mirror = MIRROR.split("/")[0]
            (path / f"{mirror}.refs").write_text(f"abc refs/tags/{tag}\n", encoding="utf-8")
            (path / f"{mirror}-{tag}.html").write_text(html.replace(PRIMARY, MIRROR), encoding="utf-8")
            self.assertEqual(list(hints(path)), [(code, "3.1.16", "3.1.23")])

    def test_mirror_cannot_rename_a_delta_source(self):
        code = "mijia.watch.o62"
        name = f"{code}_v3.101.47_from_v3.101.27_incremental_12345678.bin"
        asset = {"from": "v3.101.27", "file": name, "hash": "12345678",
                 "url": f"https://example.org/{name}"}
        release = {"version": "v3.101.47", "incrementals": [asset]}
        data = {"devices": [{"code": code, "releases": [release]}]}
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp)
            for repo in ARCHIVES:
                (path / (repo.split("/")[0] + ".refs")).touch()
            mirror = path / "mirror.json"
            mirror.write_text(json.dumps(data), encoding="utf-8")
            self.assertEqual(list(hints(path)), [(code, "3.101.27", "3.101.47")])
            asset["from"] = "v3.101.37"
            mirror.write_text(json.dumps(data), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "inconsistent"):
                list(hints(path))
