import hashlib
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import audit


class AuditTests(unittest.TestCase):
    product = "miwear.watch.q66cn"
    version = "4.100.123"
    digest = hashlib.sha256(b"ota").hexdigest()
    name = f"{product}_v{version}_full_{digest[:8]}.bin"
    tag = f"firmware-{product}-v{version}-aaaaaaaa"

    def asset(self, name, sha=None):
        url = f"/{audit.PRIMARY}/releases/download/{self.tag}/{name}"
        return f'<li><a href="{url}"></a><span>sha256:{sha or self.digest}</span></li>'

    def test_refresh_keeps_last_offline_snapshot_until_all_sources_and_hashes_agree(self):
        def fetch(cmd, timeout):
            url = cmd[-1]
            if url.endswith(f"{audit.PRIMARY}.git"):
                return f"abc refs/tags/{self.tag}\n".encode()
            if url == "HEAD":
                return b"abc HEAD"
            if url.endswith(self.tag):
                return self.asset(self.name).encode()
            if url.endswith("data.json"):
                return b'{"devices":[]}'
            return b""

        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp) / "index"
            directory.mkdir()
            note = directory / "notes"
            note.write_bytes(b"untouched")
            with patch.object(audit.subprocess, "check_output", fetch):
                entries = audit.scan(directory, None, refresh=True)
            self.assertEqual(note.read_bytes(), b"untouched")
            self.assertEqual(audit.scan(directory, None), entries)
            previous = {p.name: p.read_bytes() for p in directory.iterdir()}

            def changed(cmd, timeout):
                return fetch(cmd, timeout).replace(b"abc refs", b"def refs")

            def failed(cmd, timeout):
                if cmd[-1].endswith("data.json"):
                    raise TimeoutError
                return changed(cmd, timeout)

            with patch.object(audit.subprocess, "check_output", failed), self.assertRaises(TimeoutError):
                audit.scan(directory, None, refresh=True)
            self.assertEqual({p.name: p.read_bytes() for p in directory.iterdir()}, previous)
            (Path(tmp) / self.name).write_bytes(b"wrong")
            with patch.object(audit.subprocess, "check_output", changed), self.assertRaisesRegex(ValueError, "mismatch"):
                audit.scan(directory, Path(tmp), refresh=True)
            self.assertEqual({p.name: p.read_bytes() for p in directory.iterdir()}, previous)

    def test_exclude_incrementals_and_source_archives(self):
        archive = '<li><a href="/owner/repo/archive/refs/tags/test.zip"></a></li>'
        delta = self.asset(self.name.replace("_full_", "_from_v1.2.3_incremental_"))
        html = archive + delta + self.asset(self.name)
        row, = audit.release_page(audit.PRIMARY, self.tag, html)
        self.assertEqual(row[0:2], (self.product, self.version))
        self.assertEqual(row[3], self.digest)

    def test_digest_belongs_to_asset(self):
        for bad in ("invalid", "0" * 64):
            html = self.asset(self.name, bad) + self.asset(self.name)
            with self.assertRaises(ValueError):
                list(audit.release_page(audit.PRIMARY, self.tag, html))

    def test_mirror_assets_supply_full_digest_even_without_cache(self):
        html = self.asset(self.name).replace(audit.PRIMARY, audit.MIRROR)
        row, = audit.release_page(audit.MIRROR, self.tag, html)
        index = (*row[:3], self.digest[:8], 3)
        for rows in ([row, index], [index, row]):
            item, = audit.inventory(rows, None)
            self.assertEqual(item["sources"], [row[2]])
            self.assertEqual(item["sha256"], self.digest)
            self.assertEqual(item["bytes"], 3)
        with self.assertRaisesRegex(ValueError, "disagree"):
            list(audit.inventory([row, (*row[:3], "a" * 8, 3)], None))
        with self.assertRaisesRegex(ValueError, "mismatched release"):
            tag = self.tag.replace(self.version, "4.1.1")
            list(audit.release_page(audit.MIRROR, tag, html.replace(self.tag, tag)))

    def test_missing_mirror_refs_are_not_an_empty_release_list(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(FileNotFoundError, "--refresh"):
                list(audit.tags(Path(tmp), False, audit.MIRROR))

    def test_mirror_full_section_rejects_delta_filenames(self):
        name = self.name.replace("_full_", "_from_v1.2.3_incremental_")
        data = {"devices": [{"releases": [{"full": [{"file": name}]}]}]}
        with self.assertRaisesRegex(ValueError, "invalid full OTA"):
            list(audit.mirror_index(data))

    def test_mirror_only_retains_prefix_until_locally_checked(self):
        asset = {"file": self.name, "url": "https://example.org/" + self.name,
                 "hash": self.digest[:8], "size": 3}
        release = {"version": "v" + self.version, "full": [asset], "incrementals": [{}]}
        data = {"devices": [{"code": self.product, "releases": [release]}]}
        rows = list(audit.mirror_index(data))
        known, = audit.inventory(rows, None)
        self.assertNotIn("sha256", known)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / self.name
            path.write_bytes(b"ota")
            checked, = audit.inventory(rows, path.parent)
            self.assertEqual(checked["sha256"], self.digest)
            path.write_bytes(b"bad")
            with self.assertRaises(ValueError):
                list(audit.inventory(rows, path.parent))

    def test_shared_bytes_do_not_merge_products(self):
        rows = [(self.product, self.version, "https://example.org/a.bin", self.digest, 3),
                ("miwear.watch.q66nfc", self.version, "https://example.org/b.bin", self.digest, None)]
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "a.bin"
            path.write_bytes(b"ota")
            a, b = audit.inventory(rows, path.parent)
            self.assertNotEqual(a["product"], b["product"])
            self.assertEqual(a["local"], b["local"])
            self.assertEqual(b["bytes"], 3)

    def test_conflicting_archives_do_not_silently_override(self):
        common = self.product, self.version, "https://example.org/" + self.name
        with self.assertRaises(ValueError):
            list(audit.inventory([(*common, self.digest, 3), (*common, "1" * 8, 3)], None))

    def test_size_conflicts_are_rejected_for_names_and_aliases(self):
        record = self.product, self.version, "https://example.org/a.bin", self.digest, 3
        for url in ("https://example.org/a.bin", "https://example.org/b.bin"):
            conflict = self.product, self.version, url, self.digest, 4
            with self.assertRaisesRegex(ValueError, "size"):
                list(audit.inventory([record, conflict], None))

    def test_cache_hit_by_digest_does_not_override_advertised_size(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "other.bin"
            path.write_bytes(b"ota")
            record = self.product, self.version, "https://example.org/a.bin", self.digest, 4
            with self.assertRaisesRegex(ValueError, "size"):
                list(audit.inventory([record], path.parent))


if __name__ == "__main__":
    unittest.main()
