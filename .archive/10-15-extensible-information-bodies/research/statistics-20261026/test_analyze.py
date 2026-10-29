#!/usr/bin/env python3
"""Synthetic checks plus independent metadata reconciliation; no raw text fixtures."""

import collections
import datetime as dt
import hashlib
import importlib.util
import json
import unittest
from pathlib import Path

DIRECTORY = Path(__file__).parent
spec = importlib.util.spec_from_file_location("ib_stats", DIRECTORY / "analyze.py")
if spec is None or spec.loader is None:
    raise RuntimeError("Cannot load the retained analyzer")
analyzer = importlib.util.module_from_spec(spec)
spec.loader.exec_module(analyzer)


class AnalyzerTests(unittest.TestCase):
    def test_timestamp_window_boundaries(self):
        self.assertEqual(analyzer.stamp("2026-10-20T00:00:00Z"), analyzer.START)
        self.assertEqual(analyzer.stamp(1792454400000), analyzer.START)
        self.assertIsNone(analyzer.stamp("invalid"))
        self.assertEqual(
            analyzer.record_time(
                {"timestamp": "2026-10-20T00:00:00Z", "message": {"timestamp": 1}}
            ),
            (analyzer.START, "entry"),
        )
        self.assertEqual(
            analyzer.record_time({"message": {"timestamp": "2026-10-20T00:00:00Z"}}),
            (analyzer.START, "message_fallback"),
        )
        self.assertFalse(analyzer.START <= analyzer.END < analyzer.END)

    def test_bad_lines_and_valid_objects(self):
        result = list(
            analyzer.entries(b'{"type":"session"}\nnot-json\n[]\n{"unfinished":')
        )
        self.assertEqual(
            [r[2] for r in result], [None, "invalid_json", "non_object", "invalid_json"]
        )

    def test_nearest_rank(self):
        self.assertEqual(
            analyzer.quant([4, 1, 3, 2]),
            {"n": 4, "p50": 2, "p90": 4, "p95": 4, "max": 4},
        )
        self.assertIsNone(analyzer.quant([])["max"])

    def test_candidate_forms_are_not_semantics(self):
        self.assertEqual(analyzer.form('{"a":1}'), "json_object")
        self.assertEqual(analyzer.form("[1,2]"), "json_array")
        self.assertEqual(analyzer.form("# Example\nvalue"), "markdown_candidate")
        self.assertEqual(analyzer.form("literal"), "plain_candidate")
        self.assertEqual(analyzer.text_stats("中\na"), {"bytes": 5, "lines": 2})

    def test_explicit_risk_fields_distinct_from_content_blocks(self):
        flags, arrays, _ = analyzer.details_observations(
            {
                "truncation": {"truncated": False},
                "results": [{"exitCode": 1}],
                "fullOutputPath": "synthetic",
            }
        )
        self.assertNotIn("truncation_explicit", flags)
        self.assertIn("nonzero_exit_code", flags)
        self.assertIn("external_saved_output_reference", flags)
        self.assertEqual(arrays, [{"path": "results", "length": 1}])

    def test_snapshot_prefix_and_independent_totals(self):
        manifest = json.loads((DIRECTORY / "snapshot-manifest.json").read_text())
        statistics = json.loads((DIRECTORY / "statistics.json").read_text())
        independent = collections.defaultdict(collections.Counter)
        for item in manifest["files"]:
            if not item["included"]:
                continue
            with analyzer.source_path(item).open("rb") as handle:
                data = handle.read(item["fixed_bytes"])
            self.assertEqual(len(data), item["fixed_bytes"])
            self.assertEqual(hashlib.sha256(data).hexdigest(), item["sha256"])
            for line in data.splitlines():
                record = json.loads(line)
                timestamp = dt.datetime.fromisoformat(
                    record["timestamp"].replace("Z", "+00:00")
                )
                if not analyzer.START <= timestamp < analyzer.END:
                    continue
                source = item["source"]
                independent[source]["records"] += 1
                message = record.get("message", {})
                for block in (
                    message.get("content", [])
                    if isinstance(message.get("content"), list)
                    else []
                ):
                    if (
                        isinstance(block, dict)
                        and block.get("type") == "toolCall"
                        and (message.get("role") == "assistant")
                    ):
                        independent[source]["calls"] += 1
                if message.get("role") == "toolResult":
                    blocks = message["content"]
                    independent[source]["results"] += 1
                    independent[source]["multi"] += len(blocks) >= 2
                    independent[source]["blocks"] += len(blocks)
        for source, counts in independent.items():
            actual = statistics[source]
            self.assertEqual(counts["records"], sum(actual["entry_types"].values()))
            self.assertEqual(counts["calls"], actual["pairing"]["call_occurrences"])
            self.assertEqual(counts["results"], actual["pairing"]["result_records"])
            self.assertEqual(counts["multi"], actual["multi_block_results"])
            self.assertEqual(counts["blocks"], actual["all_result_blocks"])
            self.assertEqual(sum(t["calls"] for t in actual["tools"]), counts["calls"])
            self.assertEqual(
                sum(t["results"] for t in actual["tools"]), counts["results"]
            )


if __name__ == "__main__":
    unittest.main(verbosity=2)
