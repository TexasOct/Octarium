#!/usr/bin/env python3
"""Stdlib-only runner tests: fake diagnostics, never native UI or user data."""
import ctypes
import io
import json
import os
import signal
import time
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock

import scroll_memory as runner


def configuration(cycles=2):
    return {"schema": runner.SCHEMA, "event": "configuration", "messages": 10,
            "measured_cycles": cycles, "warmup_cycles": 2, "font": "Helvetica Neue", "viewport_points": [1180, 780]}


def records(cycles=2):
    values = [configuration(cycles)]
    phases = [("sample", "startup", 0), ("sample", "warmup", 0), ("sample", "warmup", 1)]
    phases += [("sample", "measured", cycle + 2) for cycle in range(cycles)]
    phases += [("summary", "finished", 0)]
    for index, (event, phase, cycle) in enumerate(phases):
        values.append({"schema": runner.SCHEMA, "event": event, "phase": phase, "cycle": cycle,
                       "elapsed_micros": index, "native_scroll_commands": index * 17,
                       "matched_scroll_observations": index * 17, "samples": index + 1,
                       "available_memory_samples": index + 1,
                       "memory": {"status": "available", "current_physical_footprint_bytes": 42,
                                  "current_resident_bytes": 84},
                       "min_current_physical_footprint_bytes": 42,
                       "max_current_physical_footprint_bytes": 42,
                       "fixture": {"message_count": 10, "source_text_bytes": 1055,
                                   "source_entry_id_bytes": 270, "source_raw_json_bytes": 1360,
                                   "checksum_fnv1a64": 123},
                       "projected": {"rows": 10, "sections": 10, "text_bytes_estimate": 1080}})
    return values + [{"event": "protocol_result", "complete": True}]


def encode(values):
    return b"".join(json.dumps(value).encode() + b"\n" for value in values)


class ScrollMemoryArgumentsTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.directory = Path(self.temporary.name).resolve()
        self.base = ["--binary", sys.executable, "--output", str(self.directory / "new")]

    def invalid(self, arguments):
        with mock.patch("sys.stderr", new=io.StringIO()), self.assertRaises(SystemExit) as error:
            runner.arguments(arguments)
        self.assertEqual(error.exception.code, 2)

    def test_required_explicit_binary_and_output(self):
        self.invalid([])
        self.invalid(["--output", str(self.directory / "new")])
        self.invalid(["--binary", "/no-such-executable", "--output", str(self.directory / "new")])
        plain = self.directory / "plain"
        plain.write_text("not executable")
        self.invalid(["--binary", str(plain), "--output", str(self.directory / "new")])

    def test_ranges_and_defaults(self):
        args = runner.arguments(self.base)
        self.assertEqual((args.messages, args.cycles, args.runs, args.timeout_seconds), (1000, 30, 1, 690))
        self.assertIsNone(args.stack_after_seconds)
        self.assertTrue(args.binary.is_absolute())
        for flag, maximum in (("--messages", 5000), ("--cycles", 30), ("--runs", 3),
                              ("--timeout-seconds", 720), ("--stack-after-seconds", 720)):
            for bad in ("0", str(maximum + 1), "1.5", "bad"):
                with self.subTest(flag=flag, bad=bad):
                    self.invalid(self.base + [flag, bad])
            for good in ("1", str(maximum)):
                runner.arguments(self.base + [flag, good])

    def test_existing_directory_file_and_dangling_symlink_refused(self):
        self.invalid(["--binary", sys.executable, "--output", str(self.directory)])
        path = self.directory / "new"
        path.write_text("keep")
        self.invalid(self.base)
        self.assertEqual(path.read_text(), "keep")
        path.unlink()
        path.symlink_to(self.directory / "absent")
        self.invalid(self.base)


class ScrollMemoryProtocolTests(unittest.TestCase):
    def parse(self, values):
        protocol = runner.Protocol(10, 2)
        protocol.feed(encode(values))
        return protocol

    def test_streaming_chunks_and_unknown_events(self):
        protocol = runner.Protocol(10, 2)
        data = encode([{"event": "stage"}] + records())
        for byte in data:
            protocol.feed(bytes([byte]))
        self.assertIsNone(protocol.finish())
        self.assertEqual(protocol.measured, 2)
        self.assertEqual(protocol.display["font"], "Helvetica Neue")

    def test_host_metadata_distinguishes_backends_without_guessing_old_traces(self):
        for host in ("appkit", "gpui"):
            values = records()
            values[0]["host"] = host
            protocol = self.parse(values)
            self.assertIsNone(protocol.finish())
            self.assertEqual(protocol.display["host"], host)
        protocol = self.parse(records())
        self.assertIsNone(protocol.finish())
        self.assertEqual(protocol.display["host"], "legacy-unrecorded")
        for host in ("unknown", None, True, [], {}):
            values = records()
            values[0]["host"] = host
            self.assertEqual(self.parse(values).finish(), "invalid host metadata")

    def test_partial_malformed_missing_final_and_count(self):
        protocol = runner.Protocol(10, 2)
        protocol.feed(encode(records())[:-1])
        self.assertEqual(protocol.finish(), "partial protocol line")
        for bad in (b"oops\n", b"[]\n", b"\xff\n", b"\n"):
            protocol = runner.Protocol(10, 2)
            protocol.feed(bad)
            self.assertEqual(protocol.finish(), "malformed protocol record")
        self.assertEqual(self.parse(records()[:-1]).finish(), "missing final protocol_result")
        self.assertEqual(self.parse([configuration(), records()[1], records()[-1]]).finish(),
                         "missing finished summary")
        self.assertEqual(self.parse([records()[-1]]).finish(), "missing configuration")

    def test_invalid_schema_cycle_duplicates_final_and_configuration(self):
        for values in ([configuration(), records()[2], records()[-1]],
                       records() + [records()[-1]],
                       [configuration(), configuration()] + records()[1:],
                       [dict(configuration(), schema="other")] + records()[1:],
                       [dict(configuration(), messages=11)] + records()[1:],
                       records()[:-1] + [{"event": "protocol_result", "complete": False}],
                       [dict(configuration(), font="x" * 129)] + records()[1:]):
            with self.subTest(values=values):
                self.assertIsNotNone(self.parse(values).finish())

    def test_line_bound(self):
        protocol = runner.Protocol(10, 2)
        protocol.feed(b"x" * (runner.MAX_LINE + 1))
        self.assertEqual(protocol.finish(), "oversized protocol line")
        protocol.feed(b"x" * 1000000)
        self.assertLessEqual(len(protocol.pending), runner.MAX_LINE + 1)

    def test_required_records_cannot_be_missing_duplicated_or_reordered(self):
        valid = records()
        for index in range(len(valid)):
            for variant in (valid[:index] + valid[index + 1:],
                            valid[:index] + [valid[index]] + valid[index:],
                            valid[:index] + list(reversed(valid[index:index + 2])) + valid[index + 2:]):
                if variant == valid:
                    continue
                with self.subTest(index=index):
                    self.assertIsNotNone(self.parse(variant).finish())

    def test_rejects_bad_fields_before_incrementing_record_counts(self):
        for field, value in (("samples", 2), ("samples", True), ("available_memory_samples", 0),
                             ("elapsed_micros", -1), ("native_scroll_commands", 1),
                             ("min_current_physical_footprint_bytes", 41),
                             ("max_current_physical_footprint_bytes", 43),
                             ("fixture", {}), ("projected", {}),
                             ("memory", {"status": "unavailable", "reason": {"kind": "os_error"}}),
                             ("memory", {"status": "available", "current_physical_footprint_bytes": 42})):
            values = records()
            values[1][field] = value
            parsed = self.parse(values)
            self.assertIsNotNone(parsed.finish(), field)
            self.assertEqual(parsed.records, 1, field)
        for field in ("fixture", "projected"):
            values = records()
            values[2][field] = dict(values[2][field], **{
                "source_text_bytes" if field == "fixture" else "text_bytes_estimate": 1})
            self.assertIsNotNone(self.parse(values).finish())
        for event in ("aborted", "incomplete", "surprise"):
            self.assertIsNotNone(self.parse([{"event": event}] + records()).finish())

    def test_cycle_counters_must_advance_but_summary_can_remain_unchanged(self):
        for index in range(2, 6):
            for field in ("native_scroll_commands", "matched_scroll_observations"):
                values = records()
                values[index][field] = values[index - 1][field]
                with self.subTest(index=index, field=field):
                    self.assertIsNotNone(self.parse(values).finish())
        values = records()
        for field in ("native_scroll_commands", "matched_scroll_observations"):
            values[-2][field] = values[-3][field]
        self.assertIsNone(self.parse(values).finish())

    def test_real_shaped_varied_memory_extrema_and_extensions(self):
        values = records()
        minimum = maximum = None
        for index, value in enumerate(values[1:-1]):
            footprint = [50, 30, 60, 40, 55, 20][index]
            minimum = footprint if minimum is None else min(minimum, footprint)
            maximum = footprint if maximum is None else max(maximum, footprint)
            value["memory"]["current_physical_footprint_bytes"] = footprint
            value["min_current_physical_footprint_bytes"] = minimum
            value["max_current_physical_footprint_bytes"] = maximum
        values.insert(0, {"event": "stage", "stage": "future bounded stage"})
        values.insert(4, {"event": "row_scopes", "future": [1, 2]})
        self.assertIsNone(self.parse(values).finish())


class ScrollMemoryExecutionTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.directory = Path(self.temporary.name).resolve()
        self.binary = self.directory / "fake diagnostic"
        self.output = self.directory / "output with spaces"
        self.output.mkdir()
        self.args = SimpleNamespace(binary=self.binary, output=self.output, messages=10,
                                    cycles=2, timeout_seconds=2, stack_after_seconds=None, runs=1)
        self.children = []
        self.memory = mock.patch.object(runner.CurrentMemory, "sample", return_value={
            "status": "available", "current_physical_footprint_bytes": 42,
            "current_resident_bytes": 84})
        self.memory.start()
        self.addCleanup(self.memory.stop)
        real_popen = subprocess.Popen

        def popen(*args, **kwargs):
            child = real_popen(*args, **kwargs)
            self.children.append((child, kwargs))
            return child
        self.popen = mock.patch.object(runner.subprocess, "Popen", side_effect=popen)
        self.popen.start()
        self.addCleanup(self.popen.stop)

    def fake(self, suffix="", values=None):
        self.binary.write_text(f"#!{sys.executable}\nimport sys, time\n"
                               f"sys.stdout.write({encode(records() if values is None else values).decode()!r})\n"
                               "sys.stdout.flush()\n" + suffix)
        self.binary.chmod(0o700)

    def assert_clean(self):
        self.assertTrue(self.children)
        for child, kwargs in self.children:
            self.assertIsNotNone(child.poll())
            self.assertFalse(Path(kwargs["env"]["HOME"]).exists())
            self.assertEqual(kwargs["cwd"], runner.ROOT)
            self.assertNotIn("shell", kwargs)
            for key in ("XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "OCTARIUM_CLIENT_DATA_DIR"):
                self.assertTrue(Path(kwargs["env"][key]).is_relative_to(kwargs["env"]["HOME"]))
            self.assertNotIn("SECRET_TEST_TOKEN", kwargs["env"])

    def test_artifact_paths_and_fresh_isolation_per_run(self):
        self.fake("sys.stderr.write('diagnostic stderr\\n')\n")
        with mock.patch.dict(os.environ, {"SECRET_TEST_TOKEN": "never-inherit"}):
            for number in (1, 2):
                self.assertTrue(runner.run_once(self.args, number)["complete"])
        self.assertNotEqual(self.children[0][1]["env"]["HOME"], self.children[1][1]["env"]["HOME"])
        self.assert_clean()
        for number in (1, 2):
            for suffix in ("ndjson", "stderr", "memory.ndjson", "summary.json"):
                self.assertTrue((self.output / f"run-{number}.{suffix}").is_file())
        self.assertEqual((self.output / "run-1.ndjson").read_bytes(), encode(records()))

    def test_nonzero_exit_and_protocol_failure(self):
        self.fake("sys.exit(7)\n")
        self.assertEqual(runner.run_once(self.args, 1)["error"], "nonzero child exit")
        self.fake(values=records()[:-1])
        self.assertEqual(runner.run_once(self.args, 2)["error"], "missing final protocol_result")
        self.assert_clean()

    def test_deadline_cleanup_and_persisted_incomplete_summary(self):
        self.fake("time.sleep(20)\n", values=[])
        self.args.timeout_seconds = 0.15
        result = runner.run_once(self.args, 1)
        self.assertEqual(result["error"], "external deadline exceeded")
        self.assertFalse(json.loads((self.output / "run-1.summary.json").read_text())["complete"])
        self.assert_clean()

    def test_footprint_limit_terminates_owned_child(self):
        self.fake("time.sleep(20)\n", values=[])
        with mock.patch.object(runner.CurrentMemory, "sample", return_value={
                "status": "available", "current_physical_footprint_bytes": 1 << 30,
                "current_resident_bytes": 1}):
            result = runner.run_once(self.args, 1)
        self.assertIn("1 GiB", result["error"])
        self.assertEqual(result["max_current_physical_footprint_bytes"], 1 << 30)
        self.assert_clean()

    def fake_sampler(self, body="time.sleep(20)"):
        path = self.directory / "fake-sampler"
        path.write_text(f"#!{sys.executable}\nimport sys, time\n" + body + "\n")
        path.chmod(0o700)
        real_popen = runner.subprocess.Popen
        calls = []

        def popen(command, **kwargs):
            if command[0] == "/usr/bin/sample":
                calls.append((command, kwargs))
                return real_popen([str(path), *command[1:]], **kwargs)
            return real_popen(command, **kwargs)
        return mock.patch.object(runner.subprocess, "Popen", side_effect=popen), calls

    def test_owned_sampler_argv_timeout_and_cleanup(self):
        self.fake("time.sleep(20)\n", values=[])
        self.args.timeout_seconds = 0.25
        self.args.stack_after_seconds = 0
        patch, calls = self.fake_sampler()
        with patch, mock.patch.object(sys, "platform", "darwin"), \
                mock.patch.object(runner.Path, "is_file", return_value=True):
            runner.run_once(self.args, 1)
        command, kwargs = calls[0]
        self.assertEqual(command[:3], ["/usr/bin/sample", str(self.children[0][0].pid), "3"])
        self.assertEqual(command[3:], ["-file", str(self.output / "run-1.sample.txt")])
        self.assertEqual(kwargs["env"]["HOME"], self.children[0][1]["env"]["HOME"])
        self.assertTrue(kwargs["start_new_session"])
        self.assert_clean()

    def test_sampler_has_ten_second_deadline(self):
        self.fake("time.sleep(20)\n", values=[])
        self.args.timeout_seconds = 30
        self.args.stack_after_seconds = 1
        patch, _ = self.fake_sampler()
        clock = iter((0, 2, 13, 31, 32))
        with patch, mock.patch.object(sys, "platform", "darwin"), \
                mock.patch.object(runner.Path, "is_file", return_value=True), \
                mock.patch.object(runner.time, "monotonic", side_effect=lambda: next(clock)):
            result = runner.run_once(self.args, 1)
        self.assertEqual(result["stack"], "timeout")
        self.assert_clean()

    def test_exception_and_keyboard_interrupt_cleanup(self):
        for number, error in enumerate((KeyboardInterrupt(), RuntimeError("private detail")), 1):
            self.fake("time.sleep(20)\n", values=[])
            with mock.patch.object(runner.CurrentMemory, "sample", side_effect=error):
                with self.assertRaises(type(error)):
                    runner.run_once(self.args, number)
            persisted = (self.output / f"run-{number}.summary.json").read_text()
            self.assertFalse(json.loads(persisted)["complete"])
            self.assertNotIn("private detail", persisted)
        self.assert_clean()

    def test_main_stop_first_failure_manifest_hashes_and_absolute_output(self):
        self.fake(values=[])
        self.output.rmdir()
        with mock.patch.object(runner, "source_snapshot", return_value={"atomic": False, "build_proof": False}), \
                mock.patch.object(runner.platform, "platform", return_value="test-os"), \
                mock.patch.object(runner.platform, "processor", return_value="test-cpu"), \
                mock.patch("sys.stdout", new=io.StringIO()):
            status = runner.main(["--binary", str(self.binary), "--output", str(self.output),
                                  "--messages", "10", "--cycles", "2", "--runs", "3"])
        self.assertEqual(status, 1)
        self.assertEqual(len(self.children), 1)
        manifest = json.loads((self.output / "manifest.json").read_text())
        self.assertEqual(manifest["binary_sha256_before"], manifest["binary_sha256_after"])
        self.assertEqual(len(manifest["binary_sha256_before"]), 64)
        self.assertFalse((self.output / "run-2.ndjson").exists())
        self.assert_clean()

    def test_external_memory_unavailable_while_live_and_zero_observations_fail(self):
        self.fake("time.sleep(20)\n")
        with mock.patch.object(runner.CurrentMemory, "sample", return_value={"status": "unavailable"}):
            result = runner.run_once(self.args, 1)
        self.assertIn("unavailable/unverified", result["error"])
        self.fake()
        original = subprocess.Popen
        def exited(*args, **kwargs):
            child = original(*args, **kwargs)
            child.wait(timeout=2)
            return child
        with mock.patch.object(runner.subprocess, "Popen", side_effect=exited):
            result = runner.run_once(self.args, 2)
        self.assertIn("no external current memory observations", result["error"])
        self.assertFalse(result["complete"])
        self.assert_clean()

    def test_output_floods_fail_and_stop_owned_process(self):
        limits = {key: 4096 for key in runner.STREAM_LIMITS}
        for number, (stream, body) in enumerate((
                ("stdout", "while True: sys.stdout.write('x' * 4096 + '\\n'); sys.stdout.flush()"),
                ("stderr", "while True: sys.stderr.write('x' * 4096); sys.stderr.flush()"),
                ("memory", "time.sleep(20)")), 1):
            self.fake(body + "\n", values=[])
            current_limits = dict(limits, memory=1 if stream == "memory" else 4096)
            with mock.patch.object(runner, "STREAM_LIMITS", current_limits):
                result = runner.run_once(self.args, number)
            self.assertIn("disk byte budget", result["error"], stream)
            self.assertFalse(result["complete"])
        self.assert_clean()

    def test_sampler_file_and_stderr_floods_fail(self):
        self.fake("time.sleep(20)\n", values=[])
        self.args.stack_after_seconds = 0
        for number, body in enumerate((
                "with open(sys.argv[-1], 'wb') as f: f.write(b'x' * 8192)\ntime.sleep(20)",
                "while True: sys.stderr.write('x' * 8192); sys.stderr.flush()"), 1):
            patch, _ = self.fake_sampler(body)
            with patch, mock.patch.object(sys, "platform", "darwin"), \
                    mock.patch.object(runner.Path, "is_file", return_value=True), \
                    mock.patch.object(runner, "STREAM_LIMITS", {key: 4096 for key in runner.STREAM_LIMITS}):
                result = runner.run_once(self.args, number)
            self.assertIn("disk byte budget", result["error"])
        self.assert_clean()

    def test_total_disk_budget(self):
        budget = runner.DiskBudget()
        with mock.patch.object(runner, "TOTAL_DISK_LIMIT", 10):
            budget.account("stdout", 6)
            with self.assertRaises(runner.DiskBudgetExceeded):
                budget.account("stderr", 5)

    def test_owned_descendant_ignores_term_and_holds_pipes(self):
        pidfile = self.directory / "descendant.pid"
        self.fake("import os, signal\n"
                  "pid = os.fork()\n"
                  "if pid == 0:\n"
                  " signal.signal(signal.SIGTERM, signal.SIG_IGN)\n"
                  f" open({str(pidfile)!r}, 'w').write(str(os.getpid()))\n"
                  " time.sleep(20)\n"
                  "else:\n"
                  " time.sleep(.1)\n", values=records())
        start = time.monotonic()
        result = runner.run_once(self.args, 1)
        self.assertLess(time.monotonic() - start, 3)
        self.assertTrue(result["complete"])
        pid = int(pidfile.read_text())
        for _ in range(100):
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                break
            time.sleep(.01)
        else:
            self.fail("owned descendant survived cleanup")
        self.assert_clean()

    def test_exit_race_only_allows_unavailable_after_child_is_gone(self):
        self.fake("time.sleep(.05)\n")
        count = 0
        def memory(pid):
            nonlocal count
            count += 1
            if count == 1:
                return {"status": "available", "current_physical_footprint_bytes": 42,
                        "current_resident_bytes": 84}
            self.children[0][0].wait(timeout=1)
            return {"status": "unavailable"}
        # Force a second observation before process exit; let it exit within
        # that observation so only the post-sample liveness check permits it.
        clock = iter((0, 0, .3))
        def now():
            return next(clock, .4)
        with mock.patch.object(runner.CurrentMemory, "sample", side_effect=memory), \
                mock.patch.object(runner.time, "monotonic", side_effect=now):
            result = runner.run_once(self.args, 1)
        self.assertTrue(result["complete"])
        self.assertEqual(count, 2)
        self.assertEqual(result["available_memory_samples"], 1)
        self.assert_clean()

    def test_changed_binary_fails_main(self):
        self.fake()
        self.output.rmdir()
        def run(args, number):
            self.binary.write_text("changed executable")
            return {"complete": True, "display": {}}
        with mock.patch.object(runner, "source_snapshot", return_value={}), \
                mock.patch.object(runner, "run_once", side_effect=run), \
                mock.patch("sys.stdout", new=io.StringIO()):
            status = runner.main(["--binary", str(self.binary), "--output", str(self.output)])
        self.assertEqual(status, 1)
        self.assertEqual(json.loads((self.output / "summary.json").read_text())["error"], "binary changed")


class ScrollMemoryMeasurementTests(unittest.TestCase):
    def test_darwin_v0_abi(self):
        self.assertEqual(ctypes.sizeof(runner.RusageInfoV0), 96)
        self.assertEqual(runner.RusageInfoV0.ri_resident_size.offset, 64)
        self.assertEqual(runner.RusageInfoV0.ri_phys_footprint.offset, 72)
        self.assertEqual(runner.RusageInfoV0.ri_proc_exit_abstime.offset, 88)

    def test_unavailable_is_explicit_not_zero(self):
        with mock.patch.object(sys, "platform", "not-darwin"):
            observation = runner.CurrentMemory().sample(123)
        self.assertEqual(observation, {"status": "unavailable", "reason": "unsupported_platform"})

    def test_os_error_and_available_memory(self):
        memory = runner.CurrentMemory()
        memory.function = mock.Mock(return_value=-1)
        with mock.patch.object(ctypes, "get_errno", return_value=3):
            self.assertEqual(memory.sample(123)["errno"], 3)
        def fill(pid, version, pointer):
            self.assertEqual((pid, version), (123, 0))
            pointer._obj.ri_phys_footprint = 42
            pointer._obj.ri_resident_size = 84
            return 0
        memory.function = fill
        self.assertEqual(memory.sample(123)["current_physical_footprint_bytes"], 42)

    def test_stop_uses_terminate_then_kill_with_bounded_grace(self):
        process = mock.Mock()
        process.pid = 999999
        process.wait.side_effect = [subprocess.TimeoutExpired("fake", 1), 0]
        with mock.patch.object(runner.os, "killpg") as killpg:
            runner.stop(process)
        self.assertEqual(killpg.call_args_list, [mock.call(999999, signal.SIGTERM),
                                               mock.call(999999, signal.SIGKILL)])
        self.assertEqual(process.wait.call_args_list, [mock.call(timeout=1), mock.call(timeout=2)])

    def test_stop_interrupt_during_grace_still_kills_owned_group(self):
        process = mock.Mock(pid=999999)
        process.wait.side_effect = [KeyboardInterrupt(), 0]
        with mock.patch.object(runner.os, "killpg") as killpg, self.assertRaises(KeyboardInterrupt):
            runner.stop(process)
        self.assertEqual(killpg.call_args_list, [mock.call(999999, signal.SIGTERM),
                                               mock.call(999999, signal.SIGKILL)])
        self.assertEqual(process.wait.call_args_list, [mock.call(timeout=1), mock.call(timeout=2)])

    def test_source_snapshot_streams_excludes_and_fingerprints_dirty_status(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            (root / "source.py").write_text("source content")
            (root / "new.py").write_text("new content")
            output = root / "custom-output"
            output.mkdir()
            listing = b"source.py\0new.py\0artifacts/skip\0custom-output/skip\0.pi/skip\0"
            status = b"?? new.py\0"
            with mock.patch.object(runner, "ROOT", root), \
                    mock.patch.object(runner, "git_chunks", side_effect=(
                        (v for v in [b"head\n"]), (v for v in [listing]), (v for v in [status]))):
                result = runner.source_snapshot(output)
            self.assertEqual(result["files"], 2)
            self.assertTrue(result["dirty"])
            self.assertFalse(result["atomic"])
            self.assertFalse(result["build_proof"])
            self.assertEqual(result["status_bytes"], len(status))
            self.assertNotIn("source content", json.dumps(result))

    def test_hash_refuses_fifo_directory_and_symlink_targets(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            fifo = root / "fifo"
            os.mkfifo(fifo)
            link = root / "link"
            link.symlink_to(fifo)
            for path in (fifo, link, root):
                with self.subTest(path=path), self.assertRaises(RuntimeError):
                    runner.file_sha256(path)
            target = root / "target"
            target.mkdir()
            (target / "file").write_text("must not open")
            directory_link = root / "directory-link"
            directory_link.symlink_to(target)
            with self.assertRaises(OSError):
                runner.file_sha256(directory_link / "file")

    def test_hash_raced_fifo_is_opened_nonblocking_then_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary).resolve() / "file"
            path.write_text("regular before open")
            real_open = os.open
            flags_seen = []
            def open_file(name, flags, **kwargs):
                if name == path.name:
                    path.unlink()
                    os.mkfifo(path)
                    flags_seen.append(flags)
                return real_open(name, flags, **kwargs)
            with mock.patch.object(runner.os, "open", side_effect=open_file), \
                    self.assertRaisesRegex(RuntimeError, "changed type"):
                runner.file_sha256(path)
            self.assertTrue(flags_seen[0] & os.O_NONBLOCK)
            self.assertTrue(flags_seen[0] & os.O_NOFOLLOW)

    def test_hash_deadline_including_chunk_reads(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary).resolve() / "file"
            path.write_bytes(b"x" * 100000)
            with self.assertRaises(TimeoutError):
                runner.file_sha256(path, time.monotonic() - 1)
            real_read = os.read
            def slow_read(*args):
                time.sleep(.02)
                return real_read(*args)
            with mock.patch.object(runner.os, "read", side_effect=slow_read), \
                    self.assertRaises(TimeoutError):
                runner.file_sha256(path, time.monotonic() + .01)

    def fake_git_snapshot(self, body, action):
        """Intercept only our owned git children; no native binary is run."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            fake = root / "fake-git.py"
            fake.write_text("import os, sys, time, signal\n" + body + "\n")
            children = []
            real_popen = subprocess.Popen
            def popen(command, **kwargs):
                self.assertEqual(command[0], "git")
                child = real_popen([sys.executable, str(fake), *command[1:]], **kwargs)
                children.append((child, kwargs))
                return child
            try:
                with mock.patch.object(runner, "ROOT", root), \
                        mock.patch.object(runner.subprocess, "Popen", side_effect=popen):
                    action(root)
            finally:
                self.assertTrue(children)
                for child, kwargs in children:
                    self.assertIsNotNone(child.poll())
                    self.assertTrue(kwargs["start_new_session"])
                    self.assertTrue(child.stdout.closed)

    def test_git_deadlines_cover_head_enumeration_status_and_final_wait(self):
        for phase in ("rev-parse", "ls-files", "status"):
            for close_pipe in (False, True):
                body = (f"if sys.argv[1] == {phase!r}:\n"
                        + (" os.close(1)\n" if close_pipe else "")
                        + " signal.signal(signal.SIGTERM, signal.SIG_IGN)\n time.sleep(20)\n"
                        "elif sys.argv[1] == 'rev-parse': print('head', flush=True)\n")
                def action(root):
                    with mock.patch.object(runner, "SNAPSHOT_SECONDS", .15), \
                            self.assertRaises((TimeoutError, subprocess.TimeoutExpired)):
                        runner.source_snapshot(root / "output")
                with self.subTest(phase=phase, close_pipe=close_pipe):
                    self.fake_git_snapshot(body, action)

    def test_snapshot_fifo_hash_exception_and_interrupt_reap_git(self):
        body = ("if sys.argv[1] == 'rev-parse': print('head', flush=True)\n"
                "elif sys.argv[1] == 'ls-files':\n"
                " os.write(1, b'file\\0')\n time.sleep(20)\n")
        for error in (None, RuntimeError("hash failed"), KeyboardInterrupt()):
            def action(root):
                if error is None:
                    os.mkfifo(root / "file")
                    with self.assertRaisesRegex(RuntimeError, "regular"):
                        runner.source_snapshot(root / "output")
                else:
                    (root / "file").write_text("regular")
                    with mock.patch.object(runner, "file_sha256", side_effect=error), \
                            self.assertRaises(type(error)):
                        runner.source_snapshot(root / "output")
            with self.subTest(error=type(error).__name__):
                self.fake_git_snapshot(body, action)

    def test_git_read_exception_and_keyboard_interrupt_cleanup(self):
        body = "os.write(1, b'head\\n')\ntime.sleep(20)"
        for error in (OSError("read failed"), KeyboardInterrupt()):
            def action(root):
                real_read = os.read
                def read(fd, size):
                    if size == 65536:
                        raise error
                    return real_read(fd, size)
                with mock.patch.object(runner.os, "read", side_effect=read), \
                        self.assertRaises(type(error)):
                    runner.source_snapshot(root / "output")
            self.fake_git_snapshot(body, action)


if __name__ == "__main__":
    unittest.main()
