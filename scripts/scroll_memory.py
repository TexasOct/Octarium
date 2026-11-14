#!/usr/bin/env python3
"""Run an explicit diagnostic binary in disposable homes; never build or attach.

Artifacts contain diagnostic stdout/stderr, external current-memory observations,
source fingerprints, and bounded summaries. Source snapshots are not build proof.
"""
import argparse
import ctypes
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import platform
import selectors
import signal
import stat
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
SCHEMA = "octarium-scroll-memory-s1-v1"
MAX_LINE = 65536
FOOTPRINT_LIMIT = 1 << 30
# Diagnostic artifacts should stay small even for a broken trusted binary. Sample
# writes directly via -file, so its size is polled (one poll of overshoot possible).
STREAM_LIMITS = {"stdout": 8 << 20, "stderr": 8 << 20, "memory": 2 << 20,
                 "sample": 16 << 20, "sample_stderr": 2 << 20}
TOTAL_DISK_LIMIT = 24 << 20
SNAPSHOT_SECONDS = 60
EXCLUDED = {"artifacts", "output", "__pycache__", ".pi", ".git"}


def bounded_integer(low, high):
    def parse(value):
        try:
            number = int(value)
        except ValueError:
            raise argparse.ArgumentTypeError("expected an integer") from None
        if not low <= number <= high:
            raise argparse.ArgumentTypeError(f"expected {low}..{high}")
        return number
    return parse


def arguments(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--messages", type=bounded_integer(1, 5000), default=1000)
    parser.add_argument("--cycles", type=bounded_integer(1, 30), default=30)
    parser.add_argument("--runs", type=bounded_integer(1, 3), default=1)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout-seconds", type=bounded_integer(1, 720), default=690)
    parser.add_argument("--stack-after-seconds", type=bounded_integer(1, 720))
    args = parser.parse_args(argv)
    args.binary = args.binary.resolve()
    args.output = Path(os.path.abspath(args.output))
    if not args.binary.is_file() or not os.access(args.binary, os.X_OK):
        parser.error("--binary must be an existing executable file")
    if os.path.lexists(args.output):
        parser.error("--output must be a new directory")
    return args


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def check_deadline(deadline):
    if time.monotonic() >= deadline:
        raise TimeoutError("fingerprint deadline exceeded")


def file_sha256(path, deadline=None):
    """Never follow symlinks or block opening a raced-in FIFO/device.

    Directory descriptors also prevent following intermediate symlink targets.
    Reads of regular files are deadline-checked between bounded chunks; this is
    not an OS sandbox or a guarantee against a stuck filesystem/kernel read.
    """
    deadline = time.monotonic() + SNAPSHOT_SECONDS if deadline is None else deadline
    path = Path(os.path.abspath(path))
    directory = os.open(path.anchor, os.O_RDONLY | os.O_DIRECTORY)
    descriptor = None
    try:
        for part in path.parts[1:-1]:
            check_deadline(deadline)
            following = os.open(part, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW,
                                dir_fd=directory)
            os.close(directory)
            directory = following
        check_deadline(deadline)
        metadata = os.stat(path.name, dir_fd=directory, follow_symlinks=False)
        if not stat.S_ISREG(metadata.st_mode):
            raise RuntimeError("fingerprint requires a regular non-symlink file")
        descriptor = os.open(path.name, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW,
                             dir_fd=directory)
        if not stat.S_ISREG(os.fstat(descriptor).st_mode):
            raise RuntimeError("fingerprint file changed type")
        digest = hashlib.sha256()
        while True:
            check_deadline(deadline)
            chunk = os.read(descriptor, 65536)
            if not chunk:
                break
            digest.update(chunk)
        check_deadline(deadline)
        return digest.hexdigest()
    finally:
        if descriptor is not None:
            os.close(descriptor)
        os.close(directory)


def git_chunks(arguments, deadline):
    """Own every git session; bound pipe reads, final wait and exception cleanup."""
    process = None
    try:
        check_deadline(deadline)
        process = subprocess.Popen(["git", *arguments], cwd=ROOT, stdout=subprocess.PIPE,
                                   stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL,
                                   start_new_session=True)
        with selectors.DefaultSelector() as selector:
            os.set_blocking(process.stdout.fileno(), False)
            selector.register(process.stdout, selectors.EVENT_READ)
            while selector.get_map():
                check_deadline(deadline)
                for key, _ in selector.select(timeout=min(0.05, max(0, deadline - time.monotonic()))):
                    chunk = os.read(key.fd, 65536)
                    if not chunk:
                        selector.unregister(key.fileobj)
                    else:
                        yield chunk
            check_deadline(deadline)
            if process.wait(timeout=max(0.001, deadline - time.monotonic())):
                raise RuntimeError("git fingerprint command failed")
            check_deadline(deadline)
    finally:
        if process is not None:
            try:
                stop(process)
            finally:
                process.stdout.close()


def source_snapshot(output):
    """Stream names and contents; non-atomic, not binary build provenance."""
    deadline = time.monotonic() + SNAPSHOT_SECONDS
    head = b""
    with closing(git_chunks(["rev-parse", "HEAD"], deadline)) as chunks:
        for chunk in chunks:
            head += chunk
            if len(head) > MAX_LINE:
                raise RuntimeError("git head exceeds bound")
    digest, count = hashlib.sha256(), 0
    pending = b""
    chunks = git_chunks(["ls-files", "--cached", "--others", "--exclude-standard", "-z"], deadline)
    try:
        for chunk in chunks:
            pending += chunk
            while b"\0" in pending:
                check_deadline(deadline)
                name, pending = pending.split(b"\0", 1)
                if not name or len(name) > MAX_LINE:
                    raise RuntimeError("source pathname exceeds bound")
                relative = Path(os.fsdecode(name))
                if relative.is_absolute() or ".." in relative.parts:
                    raise RuntimeError("unsafe source pathname")
                path = ROOT / relative
                if EXCLUDED.intersection(relative.parts) or path.is_relative_to(output):
                    continue
                # Hash only link text, never its target. Other nonregular paths
                # fail closed before open; file_sha256 rechecks after safe open.
                metadata = path.lstat()
                if stat.S_ISLNK(metadata.st_mode):
                    content_hash = hashlib.sha256(os.fsencode(os.readlink(path))).hexdigest()
                else:
                    content_hash = file_sha256(path, deadline)
                digest.update(name + b"\0" + content_hash.encode() + b"\0")
                count += 1
            if len(pending) > MAX_LINE:
                raise RuntimeError("source pathname exceeds bound")
        if pending:
            raise RuntimeError("git source enumeration failed")
    finally:
        chunks.close()
    status_hash, status_bytes = hashlib.sha256(), 0
    exclusions = [f":(exclude)**/{name}/**" for name in EXCLUDED]
    if output.is_relative_to(ROOT):
        exclusions.append(f":(exclude){output.relative_to(ROOT)}/**")
    with closing(git_chunks(["status", "--porcelain=v1", "-z", "--untracked-files=all",
                             "--", ".", *exclusions], deadline)) as chunks:
        for chunk in chunks:
            status_hash.update(chunk)
            status_bytes += len(chunk)
    check_deadline(deadline)
    return {"head": head.decode().strip(), "source_sha256": digest.hexdigest(), "files": count,
            "status_sha256": status_hash.hexdigest(), "status_bytes": status_bytes,
            "dirty": bool(status_bytes), "atomic": False, "build_proof": False,
            "excludes": sorted(EXCLUDED), "output_excluded": True}


class RusageInfoV0(ctypes.Structure):
    # Darwin resource.h: uuid[16], then ten uint64_t fields (size 96).
    _fields_ = [("ri_uuid", ctypes.c_uint8 * 16)] + [
        (name, ctypes.c_uint64) for name in (
            "ri_user_time", "ri_system_time", "ri_pkg_idle_wkups", "ri_interrupt_wkups",
            "ri_pageins", "ri_wired_size", "ri_resident_size", "ri_phys_footprint",
            "ri_proc_start_abstime", "ri_proc_exit_abstime")]


class CurrentMemory:
    def __init__(self):
        self.function = None
        self.reason = "unsupported_platform"
        if sys.platform == "darwin":
            try:
                library = ctypes.CDLL("/usr/lib/libproc.dylib", use_errno=True)
                self.function = library.proc_pid_rusage
                self.function.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_void_p]
                self.function.restype = ctypes.c_int
            except (OSError, AttributeError):
                self.reason = "libproc_unavailable"

    def sample(self, pid):
        if self.function is None:
            return {"status": "unavailable", "reason": self.reason}
        usage = RusageInfoV0()
        if self.function(pid, 0, ctypes.byref(usage)) != 0:
            return {"status": "unavailable", "reason": "os_error", "errno": ctypes.get_errno()}
        return {"status": "available", "current_physical_footprint_bytes": usage.ri_phys_footprint,
                "current_resident_bytes": usage.ri_resident_size}


def unsigned(value):
    return type(value) is int and 0 <= value < (1 << 64)


def available_memory(record):
    return (isinstance(record, dict) and record.get("status") == "available"
            and all(unsigned(record.get(key)) for key in
                    ("current_physical_footprint_bytes", "current_resident_bytes")))


class Protocol:
    """Validate the emitter's sequence, not applied-command ACK/native idle."""
    def __init__(self, messages, cycles):
        self.messages, self.cycles = messages, cycles
        self.pending = b""
        self.records = self.measured = self.samples = 0
        self.configuration = self.final = self.summary = False
        self.previous = None
        self.minimum = self.maximum = None
        self.error = None
        self.display = {"host": "unavailable", "font": "unavailable", "viewport_points": "unavailable"}

    def accept(self, record):
        event = record.get("event")
        if self.final:
            raise ValueError("record after final protocol_result")
        if event in ("stage", "row_scopes"):
            if self.summary:
                raise ValueError("record between summary and final")
            return  # Bounded extension records are not completion evidence.
        if event == "configuration":
            if (self.configuration or self.samples or record.get("schema") != SCHEMA
                    or type(record.get("messages")) is not int
                    or record["messages"] != self.messages
                    or type(record.get("measured_cycles")) is not int
                    or record["measured_cycles"] != self.cycles
                    or type(record.get("warmup_cycles")) is not int
                    or record["warmup_cycles"] != 2):
                raise ValueError("configuration mismatch")
            font, viewport = record.get("font"), record.get("viewport_points")
            if not (isinstance(font, str) and 0 < len(font) <= 128
                    and isinstance(viewport, list) and len(viewport) == 2
                    and all(type(n) in (int, float) and 0 < n <= 100000 for n in viewport)):
                raise ValueError("invalid font/viewport metadata")
            # Historical AppKit traces predate the host field. Keep them
            # explicitly unlabelled instead of guessing a backend from a path.
            host = record.get("host", "legacy-unrecorded")
            if host not in ("appkit", "gpui", "legacy-unrecorded"):
                raise ValueError("invalid host metadata")
            self.display = {"host": host, "font": font, "viewport_points": viewport}
            self.configuration = True
            return
        if not self.configuration:
            raise ValueError("missing configuration")
        if event == "protocol_result":
            if not self.summary:
                raise ValueError("missing finished summary")
            if record.get("complete") is not True:
                raise ValueError("incomplete protocol_result")
            self.final = True
            return
        if event not in ("sample", "summary"):
            raise ValueError("unknown protocol event")
        if record.get("schema") != SCHEMA:
            raise ValueError("wrong protocol schema")
        if self.summary:
            raise ValueError("duplicate or misplaced summary/sample")
        if self.samples == 0:
            expected = ("sample", "startup", 0)
        elif self.samples <= 2:
            expected = ("sample", "warmup", self.samples - 1)
        elif self.samples < self.cycles + 3:
            expected = ("sample", "measured", self.samples - 1)
        else:
            expected = ("summary", "finished", 0)
        if ((event, record.get("phase"), record.get("cycle")) != expected
                or type(record.get("cycle")) is not int):
            raise ValueError("unexpected sample/summary order")
        if not available_memory(record.get("memory")):
            raise ValueError("protocol current memory unavailable or malformed")
        value = record["memory"]["current_physical_footprint_bytes"]
        if value >= FOOTPRINT_LIMIT:
            raise ValueError("protocol 1 GiB current physical footprint limit")
        minimum = value if self.minimum is None else min(self.minimum, value)
        maximum = value if self.maximum is None else max(self.maximum, value)
        counters = ("elapsed_micros", "native_scroll_commands", "matched_scroll_observations",
                    "samples", "available_memory_samples", "min_current_physical_footprint_bytes",
                    "max_current_physical_footprint_bytes")
        if (not all(unsigned(record.get(key)) for key in counters)
                or record["samples"] != self.samples + 1
                or record["available_memory_samples"] != self.samples + 1
                or record["min_current_physical_footprint_bytes"] != minimum
                or record["max_current_physical_footprint_bytes"] != maximum
                or record["matched_scroll_observations"] > record["native_scroll_commands"]):
            raise ValueError("inconsistent sample counters/extrema")
        for name, keys in (("fixture", ("message_count", "source_text_bytes", "source_entry_id_bytes",
                                        "source_raw_json_bytes", "checksum_fnv1a64")),
                           ("projected", ("rows", "sections", "text_bytes_estimate"))):
            counts = record.get(name)
            if not isinstance(counts, dict) or not all(unsigned(counts.get(key)) for key in keys):
                raise ValueError("invalid fixture/projected counts")
            if self.previous is not None and counts != self.previous[name]:
                raise ValueError("changed fixture/projected counts")
        if (record["fixture"]["message_count"] != self.messages
                or record["projected"]["rows"] != self.messages
                or record["projected"]["sections"] != self.messages):
            raise ValueError("fixture/projected message mismatch")
        if self.previous is None:
            if record["native_scroll_commands"] or record["matched_scroll_observations"]:
                raise ValueError("nonzero startup commands/observations")
        elif any(record[key] < self.previous[key] for key in counters[:3]):
            raise ValueError("regressed sample counters")
        elif event == "sample" and any(record[key] <= self.previous[key] for key in counters[1:3]):
            raise ValueError("cycle commands/observations did not advance")
        self.previous = record
        self.minimum, self.maximum = minimum, maximum
        self.samples += 1
        self.measured += expected[1] == "measured"
        self.summary = event == "summary"

    def feed(self, chunk):
        if self.error:
            return
        self.pending += chunk
        while b"\n" in self.pending and not self.error:
            line, self.pending = self.pending.split(b"\n", 1)
            if len(line) > MAX_LINE:
                self.error = "oversized protocol line"
                break
            try:
                record = json.loads(line)
                if not isinstance(record, dict):
                    raise ValueError()
            except (ValueError, UnicodeError, RecursionError):
                self.error = "malformed protocol record"
                break
            try:
                self.accept(record)
            except ValueError as error:
                self.error = str(error)
            else:
                self.records += 1  # Only validated records count.
        if len(self.pending) > MAX_LINE:
            self.error = "oversized protocol line"

    def finish(self):
        return (self.error or ("partial protocol line" if self.pending else None)
                or ("missing configuration" if not self.configuration else None)
                or ("missing finished summary" if not self.summary else None)
                or ("missing final protocol_result" if not self.final else None))


def isolated_environment(home):
    environment = {"PATH": "/usr/bin:/bin", "LANG": "en_US.UTF-8", "HOME": str(home)}
    for key, directory in (("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache"),
                           ("XDG_DATA_HOME", "data"), ("OCTARIUM_CLIENT_DATA_DIR", "client"),
                           ("TMPDIR", "tmp")):
        path = home / directory
        path.mkdir()
        environment[key] = str(path)
    return environment


def stop(process):
    """Only accepts sessions created here with start_new_session=True.

    Kill the owned group even after the leader exits: descendants may retain
    pipes. Never discover, attach to, or signal any pre-existing external PID.
    """
    if process is None or getattr(process, "_scroll_memory_stopped", False) is True:
        return
    try:
        os.killpg(process.pid, signal.SIGTERM)
    except ProcessLookupError:
        pass
    try:
        process.wait(timeout=1)
    except subprocess.TimeoutExpired:
        pass
    finally:
        # Even an interruption during the grace wait must escalate. Leader exit
        # does not prove descendant exit; target the same dedicated group once.
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        process.wait(timeout=2)
        process._scroll_memory_stopped = True


class DiskBudgetExceeded(RuntimeError):
    pass


class DiskBudget:
    def __init__(self):
        self.sizes = dict.fromkeys(STREAM_LIMITS, 0)

    def account(self, stream, size):
        self.sizes[stream] += size
        self.check()

    def check(self):
        if (any(self.sizes[key] > limit for key, limit in STREAM_LIMITS.items())
                or sum(self.sizes.values()) > TOTAL_DISK_LIMIT):
            raise DiskBudgetExceeded("diagnostic disk byte budget exceeded")

    def sample_size(self, path):
        try:
            self.sizes["sample"] = path.stat().st_size
        except FileNotFoundError:
            pass
        self.check()


def run_once(args, number):
    prefix = args.output / f"run-{number}"
    protocol = Protocol(args.messages, args.cycles)
    summary = {"complete": False, "error": "interrupted", "memory_samples": 0,
               "available_memory_samples": 0, "min_current_physical_footprint_bytes": None,
               "max_current_physical_footprint_bytes": None, "stack": "disabled"}
    child = sampler = None
    budget = DiskBudget()
    sample_path = Path(f"{prefix}.sample.txt")
    start = time.monotonic()
    next_memory = start
    sampler_start = None
    child_stopped = False
    try:
        with tempfile.TemporaryDirectory(prefix="octarium-scroll-memory-") as temporary, \
                selectors.DefaultSelector() as selector, \
                open(f"{prefix}.ndjson", "wb") as stdout, \
                open(f"{prefix}.stderr", "wb") as stderr, \
                open(f"{prefix}.memory.ndjson", "w", encoding="utf-8") as memory_file, \
                open(f"{prefix}.sample.stderr", "wb") as sample_stderr:
            environment = isolated_environment(Path(temporary))
            try:
                child = subprocess.Popen([str(args.binary), "--scroll-memory", "--messages",
                                          str(args.messages), "--cycles", str(args.cycles)],
                                         cwd=ROOT, env=environment, stdin=subprocess.DEVNULL,
                                         stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                         start_new_session=True)
                for pipe, destination in ((child.stdout, stdout), (child.stderr, stderr)):
                    os.set_blocking(pipe.fileno(), False)
                    selector.register(pipe, selectors.EVENT_READ,
                                      (destination, "stdout" if pipe is child.stdout else "stderr"))
                memory = CurrentMemory()
                summary["error"] = None
                while selector.get_map() or child.poll() is None:
                    now = time.monotonic()
                    budget.sample_size(sample_path)
                    if child.poll() is not None and not child_stopped:
                        stop(child)  # Reap descendants holding inherited pipes.
                        child_stopped = True
                    if now - start >= args.timeout_seconds:
                        summary["error"] = "external deadline exceeded"
                        break
                    if child.poll() is None and now >= next_memory:
                        observation = memory.sample(child.pid)
                        memory_line = json.dumps({"elapsed_seconds": now - start, **observation}) + "\n"
                        budget.account("memory", len(memory_line.encode("utf-8")))
                        memory_file.write(memory_line)
                        memory_file.flush()
                        summary["memory_samples"] += 1
                        if not available_memory(observation):
                            if child.poll() is None:
                                summary["error"] = "external current memory unavailable/unverified"
                                break
                        else:
                            value = observation["current_physical_footprint_bytes"]
                            summary["available_memory_samples"] += 1
                            for key, operation in (("min", min), ("max", max)):
                                field = f"{key}_current_physical_footprint_bytes"
                                previous = summary[field]
                                summary[field] = value if previous is None else operation(previous, value)
                            if value >= FOOTPRINT_LIMIT:
                                summary["error"] = "1 GiB current physical footprint limit"
                                break
                        next_memory = now + 0.25
                    if (args.stack_after_seconds is not None and sampler_start is None
                            and now - start >= args.stack_after_seconds and child.poll() is None):
                        sampler_start = now
                        if sys.platform == "darwin" and Path("/usr/bin/sample").is_file():
                            sampler = subprocess.Popen(["/usr/bin/sample", str(child.pid), "3", "-file",
                                                        f"{prefix}.sample.txt"], stdin=subprocess.DEVNULL,
                                                       stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                                                       env=environment, cwd=ROOT,
                                                       start_new_session=True)
                            os.set_blocking(sampler.stderr.fileno(), False)
                            selector.register(sampler.stderr, selectors.EVENT_READ,
                                              (sample_stderr, "sample_stderr"))
                            summary["stack"] = "running"
                        else:
                            summary["stack"] = "unavailable"
                    if sampler is not None and summary["stack"] == "running":
                        if sampler.poll() is not None:
                            summary["stack"] = "complete" if sampler.returncode == 0 else "failed"
                        elif now - sampler_start >= 10:
                            stop(sampler)
                            summary["stack"] = "timeout"
                    for key, _ in selector.select(timeout=0.05):
                        chunk = os.read(key.fd, 65536)
                        if not chunk:
                            selector.unregister(key.fileobj)
                            continue
                        destination, stream = key.data
                        budget.account(stream, len(chunk))
                        destination.write(chunk)
                        if key.fileobj is child.stdout:
                            protocol.feed(chunk)
                    if protocol.error:
                        summary["error"] = protocol.error
                        break
                if not summary["error"]:
                    summary["error"] = protocol.finish()
                    if child.wait(timeout=1) != 0:
                        summary["error"] = summary["error"] or "nonzero child exit"
                if not summary["available_memory_samples"]:
                    summary["error"] = summary["error"] or "no external current memory observations; unverified"
                budget.sample_size(sample_path)
                summary["complete"] = summary["error"] is None
            finally:
                try:
                    stop(sampler)
                    if sampler is not None:
                        sampler.stderr.close()
                finally:
                    try:
                        stop(child)
                    finally:
                        if child is not None:
                            child.stdout.close()
                            child.stderr.close()
            budget.sample_size(sample_path)  # Include final writes before sampler termination.
    except DiskBudgetExceeded as error:
        summary.update(complete=False, error=str(error))
    except BaseException as error:
        summary.update(complete=False, error="interrupted" if isinstance(error, KeyboardInterrupt)
                       else type(error).__name__)
        raise
    finally:
        summary.update(exit_code=child.returncode if child else None,
                       elapsed_seconds=time.monotonic() - start, measured_samples=protocol.measured,
                       protocol_records=protocol.records, display=protocol.display)
        if summary["stack"] == "running":
            summary["stack"] = "interrupted"
        write_json(Path(f"{prefix}.summary.json"), summary)
    return summary


def main(argv=None):
    args = arguments(argv)
    args.output.mkdir(parents=True, exist_ok=False)
    manifest = {"schema": SCHEMA, "binary": str(args.binary), "messages": args.messages,
                "cycles": args.cycles, "runs": args.runs, "timeout_seconds": args.timeout_seconds,
                "stack_after_seconds": args.stack_after_seconds,
                "os": platform.platform(), "hardware": {"machine": platform.machine(),
                "processor": platform.processor(), "logical_cpus": os.cpu_count()},
                "display": {"host": "unavailable until configuration",
                            "font": "unavailable until configuration",
                            "viewport_points": "unavailable until configuration"},
                "snapshot_note": "Non-atomic source snapshot, not evidence of binary build provenance",
                "footprint_limit_bytes": FOOTPRINT_LIMIT, "memory_interval_seconds": 0.25,
                "disk_stream_limits_bytes": STREAM_LIMITS, "disk_total_limit_bytes": TOTAL_DISK_LIMIT,
                "snapshot_deadline_seconds": SNAPSHOT_SECONDS}
    summary = {"complete": False, "completed_runs": 0, "error": "interrupted"}
    try:
        manifest["binary_sha256_before"] = file_sha256(args.binary)
        manifest["source_before"] = source_snapshot(args.output)
        write_json(args.output / "manifest.json", manifest)
        for number in range(1, args.runs + 1):
            result = run_once(args, number)
            manifest["display"] = result["display"]
            if not result["complete"]:
                summary["error"] = result["error"]
                break
            summary["completed_runs"] += 1
        else:
            summary.update(complete=True, error=None)
    except KeyboardInterrupt:
        summary["error"] = "interrupted"
    except Exception as error:
        summary["error"] = type(error).__name__
    finally:
        try:
            manifest["binary_sha256_after"] = file_sha256(args.binary)
            manifest["source_after"] = source_snapshot(args.output)
            if manifest.get("binary_sha256_before") != manifest["binary_sha256_after"]:
                summary.update(complete=False, error="binary changed")
        except (Exception, KeyboardInterrupt) as error:
            summary.update(complete=False, error=f"final fingerprint failed: {type(error).__name__}")
        write_json(args.output / "manifest.json", manifest)
        write_json(args.output / "summary.json", summary)
    print(f"{'PASS' if summary['complete'] else 'FAIL'}: {args.output}")
    return 0 if summary["complete"] else 1


if __name__ == "__main__":
    sys.exit(main())
