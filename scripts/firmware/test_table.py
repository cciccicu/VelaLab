import unittest

from report import INTERACTIVE
from table import delta_table, outcome, render, representative, totals


class TableTests(unittest.TestCase):
    def test_totals_count_a_shared_package_and_each_attempted_target_once(self):
        miss, ok = dict(interactive=False, system=False), dict(interactive=True, system=True)
        rows = [dict(target="p67gl@3.201.026", sha256="a", runs=[miss, ok, ok]),
                dict(target="p67gln@3.201.026", sha256="a", runs=[miss, miss]),
                dict(target="p67gln@3.201.016", sha256="b", runs=[])]
        self.assertEqual(totals(rows), (2, 2, 3, 2, 1, 0, 1, 1))
        self.assertEqual(totals([]), (0,) * 8)

    def test_system_evidence_outranks_an_incomplete_run_with_more_steps(self):
        device = dict(interactive=False, system=True, passed=["guest"], errors=["optional.apps"])
        incomplete = dict(device, system=False, passed=list(INTERACTIVE), errors=["clock"])
        row = dict(target="q63gl@4.201.050", sha256="c", runs=[incomplete, device])
        self.assertIs(representative(row["runs"]), device)
        self.assertEqual(totals([row]), (1, 1, 1, 1, 0, 1, 0, 0))
        self.assertEqual(outcome(device), "系统项通过，optional.apps")
        row["runs"].append(dict(device, interactive=True, errors=[]))
        self.assertEqual(totals([row]), (1, 1, 1, 1, 1, 0, 0, 0))

    def test_delta_match_requires_both_product_and_version(self):
        board = dict(target="q66tc@4.100.215", product="miwear.watch.q66tc")
        delta = {"from": {"miwear.watch.q66tc": ["4.100.139"]},
                 "to": {"miwear.watch.q66tc": ["4.100.215"],
                        "miwear.watch.q66u": ["4.100.215"]}}
        lines = list(delta_table([board], delta))
        self.assertIn("| `miwear.watch.q66tc` | 起点 | 4.100.139 | — |", lines)
        self.assertIn("| `miwear.watch.q66tc` | 终点 | — | 4.100.215 |", lines)
        self.assertIn("| `miwear.watch.q66u` | 终点 | 4.100.215 | — |", lines)
        delta["to"]["miwear.watch.q66tc"] = ["4.100.215|hidden"]
        with self.assertRaises(ValueError):
            list(delta_table([board], delta))

    def test_no_join_across_attempts_or_boards(self):
        a = dict(passed=["setup", "guest"], system=False, interactive=False, errors=["nodes"], pid=17)
        b = dict(passed=["restart"], system=False, interactive=False, errors=[], restart_pid=19)
        row = dict(target="n66@3.1.32", public=True, sha256="a" * 64, ap_sha256="b" * 64,
                   url="https://example.org/one.bin", product="one", published_as=["one"],
                   runs=[a, b], source_listed=True)
        other = dict(row, target="n66nfc@3.1.32", public=False, product="two",
                     source_listed=False, runs=[])
        lines = list(render({"targets": [other, row]}))
        first, second = [line for line in lines if line.startswith("| [")]
        self.assertIn("同名", first)
        self.assertIn("0 / 2", first)
        self.assertIn("17 / — | nodes", first)
        self.assertIn("共包（所选地址未匹配）", second)
        self.assertIn("未测", second)
        self.assertEqual(sum(line.startswith("[ota-") for line in lines), 1)

    def test_unregistered_names_keep_their_own_links_and_package_counts(self):
        first = "miwear.watch.n66nfc@3.1.9"
        other = "miwear.watch.n66nfc@3.1.32"
        one = dict(sha256="1" * 64, selected_by=["n66@3.1.9"],
                   unselected_products={first: ["https://example.org/a b.bin"]})
        two = dict(sha256="2" * 64, selected_by=[],
                   unselected_products={other: ["file:///private.bin"]})
        data = dict(targets=[], packages=[two, one], unresolved=["/tmp/short.bin"])
        table = "\n".join(render(data))
        self.assertIn("1 个文件缺完整摘要", table)
        self.assertLess(table.index(first), table.index(other))
        self.assertIn("a%20b.bin>) | 111111111111 | 1 |", table)
        self.assertIn(f"| {other} | 222222222222 | 0 |", table)
        self.assertNotIn("private.bin", table)
        self.assertNotIn("short.bin", table)
        two["unselected_products"] = {other + "|hidden": []}
        with self.assertRaisesRegex(ValueError, "invalid unregistered"):
            list(render(data))

    def test_complete_run_wins_and_ties_keep_input_order(self):
        full = dict(passed=list(INTERACTIVE), errors=[], system=True, interactive=True)
        bad = dict(full, errors=["screen_timeout"], system=False, interactive=False)
        self.assertIs(representative([bad, full, dict(full)]), full)
        self.assertEqual(outcome(full), "通过")
        self.assertEqual(outcome(bad), "screen_timeout")
        self.assertEqual(outcome(dict(bad, errors=[], passed=list(INTERACTIVE - {"shell"}))),
                         "未完成 shell")

    def test_raw_diagnostics_do_not_appear_in_the_table(self):
        bad = dict(passed=[], system=False, interactive=False, errors=["unknown|field\nsecond line"])
        self.assertEqual(outcome(bad), "其他错误")


if __name__ == "__main__":
    unittest.main()
