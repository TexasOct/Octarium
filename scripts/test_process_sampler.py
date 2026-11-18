#!/usr/bin/env python3
"""Portable stdlib tests; fake counters/clocks only, no native process access."""
import ctypes
import errno
import io
import json
import unittest
from unittest import mock

import process_sampler as sampler


class FakeClock:
    def __init__(self):
        self.now = 700000000000
        self.sleeps = []

    def __call__(self):
        return self.now

    def sleep(self, seconds):
        self.sleeps.append(seconds)
        self.now += round(seconds * 1e9)


class FakeReader:
    timebase = sampler.Timebase(125, 3)

    def __init__(self, values):
        self.values = {pid: iter(items) for pid, items in values.items()}
        self.calls = []

    def read(self, pid):
        self.calls.append(pid)
        value = next(self.values[pid])
        if isinstance(value, BaseException):
            raise value
        return value


def counters(user=0, system=0, footprint=100, resident=200, start=17, exit=0):
    return sampler.Counters(start, exit, user, system, footprint, resident)


class ProcessSamplerABIAndTimeTests(unittest.TestCase):
    def test_sdk_v0_size_alignment_and_every_offset(self):
        self.assertEqual(ctypes.sizeof(sampler.RusageInfoV0), 96)
        self.assertEqual(ctypes.alignment(sampler.RusageInfoV0), 8)
        self.assertEqual(sampler.RusageInfoV0.ri_uuid.offset, 0)
        for name, offset in (("ri_user_time", 16), ("ri_system_time", 24),
                             ("ri_pkg_idle_wkups", 32), ("ri_interrupt_wkups", 40),
                             ("ri_pageins", 48), ("ri_wired_size", 56),
                             ("ri_resident_size", 64), ("ri_phys_footprint", 72),
                             ("ri_proc_start_abstime", 80), ("ri_proc_exit_abstime", 88)):
            self.assertEqual(getattr(sampler.RusageInfoV0, name).offset, offset)
        self.assertEqual(ctypes.sizeof(sampler.MachTimebaseInfo), 8)
        self.assertEqual(sampler.MachTimebaseInfo.numer.offset, 0)
        self.assertEqual(sampler.MachTimebaseInfo.denom.offset, 4)

    def test_tick_conversion_host_ratio_identity_and_large_values(self):
        self.assertEqual(sampler.Timebase(125, 3).ticks_to_ns(24_000_000), 1_000_000_000)
        self.assertEqual(sampler.Timebase(125, 3).ticks_to_ns(1), 41)
        self.assertEqual(sampler.Timebase(1, 1).ticks_to_ns(123), 123)
        huge = 2**63 + 7
        self.assertEqual(sampler.Timebase(125, 3).ticks_to_ns(huge), huge * 125 // 3)
        for numer, denom in ((0, 3), (125, 0), (-1, 3)):
            with self.assertRaises(ValueError):
                sampler.Timebase(numer, denom)

    def test_native_binding_with_fake_libraries_no_native_dependency(self):
        proc = mock.Mock()
        system = mock.Mock()

        def timebase(pointer):
            info = ctypes.cast(pointer, ctypes.POINTER(sampler.MachTimebaseInfo)).contents
            info.numer, info.denom = 125, 3
            return 0

        def rusage(pid, flavor, pointer):
            self.assertEqual((pid, flavor), (123, 0))
            info = ctypes.cast(pointer, ctypes.POINTER(sampler.RusageInfoV0)).contents
            info.ri_proc_start_abstime = 17
            info.ri_user_time = 24000000
            info.ri_system_time = 12000000
            info.ri_phys_footprint = 100
            info.ri_resident_size = 200
            return 0

        system.mach_timebase_info.side_effect = timebase
        proc.proc_pid_rusage.side_effect = rusage
        with mock.patch.object(sampler.sys, "platform", "darwin"), \
                mock.patch.object(sampler.ctypes, "CDLL", side_effect=[proc, system]):
            reader = sampler.MacOSReader()
            self.assertEqual(reader.read(123), counters(24000000, 12000000))
            self.assertEqual(reader.timebase, sampler.Timebase(125, 3))
            self.assertEqual(reader.rusage.argtypes,
                             [ctypes.c_int, ctypes.c_int, ctypes.POINTER(ctypes.c_void_p)])
            proc.proc_pid_rusage.side_effect = lambda *args: (ctypes.set_errno(errno.EPERM) or -1)
            with self.assertRaises(OSError) as error:
                reader.read(123)
            self.assertEqual(error.exception.errno, errno.EPERM)

    def test_unsupported_platform_does_not_load_native_library(self):
        with mock.patch.object(sampler.sys, "platform", "linux"), \
                mock.patch.object(sampler.ctypes, "CDLL") as load:
            with self.assertRaises(RuntimeError):
                sampler.MacOSReader()
            load.assert_not_called()


class ProcessSamplerTrackingTests(unittest.TestCase):
    def setUp(self):
        self.clock = FakeClock()
        self.origin = self.clock()
        self.tracker = sampler.ProcessTracker(123)

    def read(self, reader):
        return self.tracker.sample(reader, self.clock, self.origin, reader.timebase)

    def test_actual_monotonic_delta_and_one_core_cpu_not_requested_interval(self):
        reader = FakeReader({123: [counters(5, 7), counters(24000005, 12000007)]})
        self.assertIsNone(self.read(reader)["cpu_interval"])
        self.clock.now += 2_000_000_000
        with mock.patch.object(sampler.time, "time", side_effect=AssertionError("wall clock used")):
            sample = self.read(reader)
        self.assertEqual(sample["cpu_user_ticks"], 24000005)
        self.assertEqual(sample["observed_offset_ns"], 2_000_000_000)
        self.assertEqual(sample["cpu_interval"], {
            "elapsed_ns": 2_000_000_000, "user_ticks": 24000000, "system_ticks": 12000000,
            "user_ns": 1_000_000_000, "system_ns": 500_000_000, "percent_one_core": 75.0})

    def test_delta_conversion_does_not_subtract_rounded_totals(self):
        reader = FakeReader({123: [counters(1), counters(2)]})
        self.read(reader)
        self.clock.now += 100
        self.assertEqual(self.read(reader)["cpu_interval"]["user_ns"], 41)

    def test_read_midpoints_and_read_duration(self):
        reader = FakeReader({123: [counters()]})
        sample = self.tracker.sample(reader, iter([1000, 1400]).__next__, 500, reader.timebase)
        self.assertEqual(sample["observed_offset_ns"], 700)
        self.assertEqual(sample["read_duration_ns"], 400)

    def test_dead_pid_never_attaches_to_future_replacement(self):
        reader = FakeReader({123: [OSError(errno.ESRCH, "private content"), counters(start=99)]})
        self.assertEqual(self.read(reader)["status"], "gone")
        self.assertEqual(self.read(reader)["status"], "gone")
        self.assertEqual(reader.calls, [123])

    def test_reused_pid_emits_no_replacement_counters_and_stops_reads(self):
        reader = FakeReader({123: [counters(), counters(start=99), counters(start=99)]})
        self.read(reader)
        reused = self.read(reader)
        self.assertEqual(reused["status"], "pid_reused")
        self.assertNotIn("physical_footprint_bytes", reused)
        self.assertNotIn("cpu_interval", reused)
        self.assertEqual(self.read(reader)["status"], "pid_reused")
        self.assertEqual(reader.calls, [123, 123])

    def test_exit_and_missing_identity_are_terminal(self):
        for value, expected in ((counters(exit=100), "exited"), (counters(start=0), "invalid_identity")):
            tracker = sampler.ProcessTracker(123)
            reader = FakeReader({123: [value]})
            self.assertEqual(tracker.sample(reader, self.clock, self.origin, reader.timebase)["status"], expected)
            self.assertEqual(tracker.sample(reader, self.clock, self.origin, reader.timebase)["status"], expected)
            self.assertEqual(len(reader.calls), 1)

    def test_permission_and_other_errors_recover_without_losing_identity(self):
        reader = FakeReader({123: [counters(), OSError(errno.EPERM, "secret"),
                                   OSError(errno.EIO, "secret"), counters(24000000)]})
        self.read(reader)
        self.clock.now += 1_000_000_000
        self.assertEqual(self.read(reader)["status"], "permission_denied")
        self.clock.now += 1_000_000_000
        self.assertEqual(self.read(reader)["status"], "read_error")
        self.clock.now += 1_000_000_000
        recovered = self.read(reader)
        self.assertEqual(recovered["cpu_interval"]["elapsed_ns"], 3_000_000_000)
        self.assertEqual(recovered["cpu_interval"]["user_ns"], 1_000_000_000)
        self.assertEqual(recovered["proc_start_abstime_ticks"], 17)

    def test_counter_regression_and_nonpositive_interval_are_not_negative_cpu(self):
        reader = FakeReader({123: [counters(10), counters(20), counters(5)]})
        self.read(reader)
        self.assertEqual(self.read(reader)["cpu_status"], "nonpositive_interval")
        self.clock.now += 1000
        regressed = self.read(reader)
        self.assertEqual(regressed["cpu_status"], "counter_regressed")
        self.assertIsNone(regressed["cpu_interval"])


class ProcessSamplerCollectionTests(unittest.TestCase):
    def collect(self, reader, duration=2, interval=1, pids=None, sleep=None):
        self.clock = FakeClock()
        return sampler.collect(pids or [123], duration, interval, reader,
                               clock=self.clock, sleep=sleep or self.clock.sleep)

    def test_multi_pid_samples_memory_summary_and_nondeduplicated_totals(self):
        reader = FakeReader({123: [counters(), counters(24000000, footprint=150),
                                   counters(48000000, footprint=130)],
                             456: [counters(start=18), counters(start=18), counters(start=18)]})
        report = self.collect(reader, pids=[123, 456])
        self.assertEqual(len(report["samples"]), 3)
        self.assertEqual(report["elapsed_ns"], 2_000_000_000)
        self.assertEqual(report["samples"][1]["aggregate"], {
            "non_deduplicated": True, "available_processes": 2, "complete": True,
            "physical_footprint_sum_bytes_non_deduplicated": 250})
        summary = report["summary"]["processes"][0]
        self.assertEqual(summary["physical_footprint"], {
            "first_bytes": 100, "last_bytes": 130, "min_bytes": 100, "max_bytes": 150,
            "mean_bytes": 380 / 3, "last_minus_first_bytes": 30})
        self.assertEqual(summary["cpu"], {"valid_intervals": 2, "covered_elapsed_ns": 2_000_000_000,
                                          "user_ns": 2_000_000_000, "system_ns": 0,
                                          "mean_percent_one_core": 100.0})
        self.assertEqual(report["summary"]["aggregate"]["complete_frames"], 3)
        self.assertEqual(report["timebase"]["numer"], 125)
        self.assertEqual(report["timebase"]["denom"], 3)

    def test_partial_aggregate_does_not_enter_complete_frame_summary(self):
        reader = FakeReader({123: [counters(), counters(), counters()],
                             456: [counters(start=18), OSError(errno.ESRCH, "secret")]})
        report = self.collect(reader, pids=[123, 456])
        self.assertFalse(report["samples"][1]["aggregate"]["complete"])
        self.assertEqual(report["samples"][1]["aggregate"]["available_processes"], 1)
        self.assertEqual(report["summary"]["aggregate"]["complete_frames"], 1)
        self.assertEqual(report["summary"]["aggregate"]["physical_footprint_sum"]["last_bytes"], 200)

    def test_all_dead_ends_early_and_has_null_memory_not_zero(self):
        report = self.collect(FakeReader({123: [OSError(errno.ESRCH, "secret")]}))
        self.assertEqual(len(report["samples"]), 1)
        self.assertEqual(self.clock.sleeps, [])
        self.assertIsNone(report["samples"][0]["aggregate"]["physical_footprint_sum_bytes_non_deduplicated"])
        self.assertIsNone(report["summary"]["processes"][0]["physical_footprint"])
        self.assertIsNone(report["summary"]["aggregate"]["physical_footprint_sum"])

    def test_nondivisible_duration_has_final_endpoint(self):
        report = self.collect(FakeReader({123: [counters()] * 4}), duration=2.5)
        self.assertEqual([f["started_offset_ns"] for f in report["samples"]],
                         [0, 1000000000, 2000000000, 2500000000])

    def test_missed_deadlines_are_skipped_not_caught_up(self):
        clock = FakeClock()
        reader = FakeReader({123: [counters()] * 4})
        original_read = reader.read

        def slow_read(pid):
            result = original_read(pid)
            clock.now += 1_500_000_000
            return result

        reader.read = slow_read
        report = sampler.collect([123], 5, 1, reader, clock, clock.sleep)
        self.assertEqual([f["started_offset_ns"] for f in report["samples"]],
                         [0, 2_000_000_000, 4_000_000_000, 5_500_000_000])
        self.assertEqual(clock.sleeps, [0.5, 0.5])

    def test_slow_first_frame_crossing_deadline_still_has_final_endpoint(self):
        clock = FakeClock()
        reader = FakeReader({123: [counters()] * 2, 456: [counters(start=18)] * 2})
        original_read = reader.read

        def slow_read(pid):
            result = original_read(pid)
            clock.now += 750_000_000
            return result

        reader.read = slow_read
        report = sampler.collect([123, 456], 1, 0.5, reader, clock, clock.sleep)
        self.assertEqual([f["started_offset_ns"] for f in report["samples"]],
                         [0, 1_500_000_000])
        self.assertEqual(clock.sleeps, [])
        self.assertTrue(all(sample["observed_offset_ns"] >= 1_000_000_000
                            for sample in report["samples"][-1]["processes"]))
        self.assertEqual([p["cpu"]["valid_intervals"] for p in report["summary"]["processes"]], [1, 1])

    def test_keyboard_interrupt_retains_complete_frames_and_summary(self):
        def interrupted_sleep(seconds):
            raise KeyboardInterrupt

        report = self.collect(FakeReader({123: [counters()]}), sleep=interrupted_sleep)
        self.assertEqual(report["status"], "interrupted")
        self.assertEqual(len(report["samples"]), 1)
        self.assertEqual(report["summary"]["processes"][0]["available_samples"], 1)
        report = self.collect(FakeReader({123: [KeyboardInterrupt()]}))
        self.assertEqual(report["status"], "interrupted")
        self.assertEqual(report["samples"], [])
        self.assertEqual(report["summary"]["processes"][0]["available_samples"], 0)

    def test_privacy_json_output_contains_only_counters_and_fixed_metadata(self):
        reader = FakeReader({123: [OSError(errno.EACCES, "SECRET_CMDLINE_ENV_TITLE_TRANSCRIPT"),
                                   counters(), counters()]})
        report = self.collect(reader)
        encoded = json.dumps(report, allow_nan=False)
        self.assertNotIn("SECRET", encoded)
        self.assertEqual(set(report), {"schema", "status", "configuration", "timebase", "clock",
                                       "elapsed_ns", "limits", "samples", "summary"})
        good = report["samples"][1]["processes"][0]
        self.assertEqual(set(good), {"pid", "observed_offset_ns", "read_duration_ns", "status",
                                     "proc_start_abstime_ticks", "physical_footprint_bytes", "resident_bytes",
                                     "cpu_user_ticks", "cpu_system_ticks", "cpu_user_ns", "cpu_system_ns",
                                     "cpu_interval", "cpu_status"})
        self.assertEqual(json.loads(encoded), report)


class ProcessSamplerCLITests(unittest.TestCase):
    def test_invalid_cli_never_initializes_native_reader(self):
        invalid = [[], ["--pid", "0"], ["--pid", "-1"], ["--pid", "2147483648"],
                   ["--pid", "abc"], ["--pid", "1", "--pid", "1"],
                   ["--pid", "1", "--unexpected", "secret"]]
        base = ["--pid", "123"]
        for flag, values in (("--duration", ["0", "-1", "nan", "inf", "86401", "bad"]),
                             ("--interval", ["0", "-1", "nan", "inf", "11", "bad"])):
            invalid.extend(base + [flag, value] for value in values)
        invalid.append(base + ["--duration", "86400", "--interval", "0.01"])
        invalid.append([arg for pid in range(1, 66) for arg in ("--pid", str(pid))])
        with mock.patch.object(sampler, "MacOSReader") as native:
            for argv in invalid:
                with self.subTest(argv=argv), mock.patch("sys.stderr", new=io.StringIO()), \
                        self.assertRaises(SystemExit) as error:
                    sampler.main(argv)
                self.assertEqual(error.exception.code, 2)
            native.assert_not_called()

    def test_valid_cli_defaults_and_multiple_pids(self):
        args = sampler.arguments(["--pid", "123", "--pid", "456"])
        self.assertEqual((args.pid, args.duration, args.interval), ([123, 456], 10.0, 1.0))
        args = sampler.arguments(["--pid", "1", "--duration", ".01", "--interval", ".01"])
        self.assertEqual(args.duration, .01)

    def run_main(self, reader, report=None):
        output = io.StringIO()
        with mock.patch.object(sampler, "MacOSReader", side_effect=reader if isinstance(reader, BaseException) else None,
                               return_value=reader), mock.patch("sys.stdout", output):
            if report is not None:
                with mock.patch.object(sampler, "collect", return_value=report):
                    code = sampler.main(["--pid", "123"])
            else:
                code = sampler.main(["--pid", "123"])
        return code, json.loads(output.getvalue())

    def test_main_exit_codes_and_json_for_setup_failure_and_interrupt(self):
        for error, code, status in ((OSError("SECRET"), 1, "unavailable"),
                                    (KeyboardInterrupt(), 130, "interrupted")):
            actual_code, report = self.run_main(error)
            self.assertEqual(actual_code, code)
            self.assertEqual(report["status"], status)
            self.assertNotIn("SECRET", json.dumps(report))

    def test_main_exit_codes_for_success_no_data_and_partial_interrupt(self):
        for status, available, expected in (("completed", 1, 0), ("completed", 0, 1),
                                            ("interrupted", 1, 130)):
            report = {"status": status, "summary": {"processes": [{"available_samples": available}]}}
            actual_code, decoded = self.run_main(FakeReader({}), report)
            self.assertEqual(actual_code, expected)
            self.assertEqual(decoded, report)


if __name__ == "__main__":
    unittest.main()
