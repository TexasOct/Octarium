#!/usr/bin/env python3
"""IB-STATS: bounded read-only JSONL analysis. Never persist or print message bodies."""

import argparse
import collections
import datetime as dt
import hashlib
import json
import math
import os
import re
import tempfile
from pathlib import Path

OUT: Path | None = None
INPUT = Path(os.environ.get("IB_STATS_INPUT", str(Path(__file__).parent)))
ROOT = Path(os.environ.get("IB_STATS_REPO", "/Users/texas/Workspace/octarium-ui"))
TOP = Path(
    os.environ.get(
        "IB_STATS_TOP",
        "/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-octarium-ui--",
    )
)
CREW = ROOT / ".crew/artifacts"
START = dt.datetime(2026, 10, 20, tzinfo=dt.UTC)
END = dt.datetime(2026, 10, 27, tzinfo=dt.UTC)


def stamp(v):
    try:
        if isinstance(v, (int, float)) and (not isinstance(v, bool)):
            return dt.datetime.fromtimestamp(
                v / 1000 if v > 100000000000 else v, dt.UTC
            )
        if isinstance(v, str):
            t = dt.datetime.fromisoformat(v.replace("Z", "+00:00"))
            return t.astimezone(dt.UTC) if t.tzinfo else None
    except (ValueError, TypeError, OverflowError, OSError):
        pass
    return None


def iso(v):
    return v.isoformat().replace("+00:00", "Z") if v else None


def dump(name, value):
    if OUT is None:
        raise RuntimeError("Output directory must be initialized by the CLI")
    (OUT / name).write_text(
        json.dumps(value, ensure_ascii=False, indent=2, sort_keys=True) + "\n"
    )


def source_path(f):
    return (TOP if f["source"] == "top" else CREW) / f["relative_path"]


def entries(data):
    for n, line in enumerate(data.splitlines(), 1):
        try:
            value = json.loads(line)
            if isinstance(value, dict):
                yield (n, value, None)
            else:
                yield (n, None, "non_object")
        except (ValueError, UnicodeDecodeError):
            yield (n, None, "invalid_json")


def record_time(x):
    # Persisted entry time precedes the optional message-time fallback.
    t = stamp(x.get("timestamp"))
    m = x.get("message")
    if t:
        return (t, "entry")
    if isinstance(m, dict):
        t = stamp(m.get("timestamp"))
        if t:
            return (t, "message_fallback")
    return (None, "missing_or_invalid")


def digest(value):
    return hashlib.sha256(
        json.dumps(
            value, ensure_ascii=False, sort_keys=True, separators=(",", ":")
        ).encode()
    ).hexdigest()


def quant(values):
    v = sorted(values)
    return {
        "n": len(v),
        **{
            key: v[max(0, math.ceil(len(v) * q) - 1)] if v else None
            for key, q in [("p50", 0.5), ("p90", 0.9), ("p95", 0.95), ("max", 1)]
        },
    }


def form(text):
    # Whole-block syntax candidates only; never a semantic adapter decision.
    try:
        v = json.loads(text)
        if isinstance(v, dict):
            return "json_object"
        if isinstance(v, list):
            return "json_array"
        return "json_scalar"
    except (ValueError, RecursionError):
        pass
    if re.search(
        "(?m)^(?: {0,3}(?:#{1,6} |```|~~~|> |[-*+] |\\d+[.)] )|\\|[^\\n]+\\|)", text
    ):
        return "markdown_candidate"
    return "plain_candidate"


def text_stats(text):
    return {"bytes": len(text.encode("utf-8")), "lines": len(text.splitlines())}


def details_observations(value):
    # Broad structural counters, not authority for status/actions. Nested outcomes
    # may belong to a child; source-text keyword probes are separate candidates.
    found = set()
    arrays = []
    paths = collections.Counter()

    def walk(v, path=(), depth=0):
        if depth > 20:
            return
        if isinstance(v, dict):
            for k, w in v.items():
                if (
                    k
                    in [
                        "truncated",
                        "outputTruncated",
                        "matchLimitReached",
                        "resultLimitReached",
                        "linesTruncated",
                    ]
                    and w is True
                ):
                    found.add("truncation_explicit")
                if k == "truncatedCount" and isinstance(w, (int, float)) and (w > 0):
                    found.add("truncation_explicit")
                if k in ["fullOutputPath", "savedOutputPath", "outputReference"] and w:
                    found.add("external_saved_output_reference")
                if (
                    k
                    in [
                        "transcriptPath",
                        "jsonlPath",
                        "artifactPaths",
                        "artifactsRoot",
                        "workflowReceiptPath",
                    ]
                    and w
                ):
                    found.add("artifact_or_session_reference")
                if k == "cancelled" and w is True:
                    found.add("cancel_explicit")
                if k == "canceled" and w is True:
                    found.add("cancel_explicit")
                if (
                    k == "status"
                    and isinstance(w, str)
                    and (w.lower() in ["cancelled", "canceled", "aborted"])
                ):
                    found.add("cancel_status")
                if k == "errorCode" and w:
                    found.add("error_code_present")
                if k == "exitCode" and isinstance(w, (int, float)) and (w != 0):
                    found.add("nonzero_exit_code")
                if k == "results" and isinstance(w, list):
                    arrays.append({"path": ".".join(path + (k,)), "length": len(w)})
                if depth <= 1 and re.fullmatch("[A-Za-z_][A-Za-z0-9_-]{0,63}", k):
                    paths[".".join(path + (k,)) + ":" + type(w).__name__] += 1
                walk(w, path + (k,), depth + 1)
        elif isinstance(v, list):
            for w in v:
                walk(w, path + ("[]",), depth + 1)

    walk(value)
    return (sorted(found), arrays, dict(paths))


def analyze():
    try:
        manifest = json.loads((INPUT / "snapshot-manifest.json").read_text())
    except (OSError, ValueError) as error:
        raise SystemExit("Cannot read frozen manifest: " + str(error)) from error
    rows = []
    message_rows = []
    file_rows = []
    identities = []
    dedup_inputs = []
    entry_samples = collections.defaultdict(list)
    payload_schemas = collections.Counter()
    custom_by_entry = collections.Counter()
    batch_shapes = collections.Counter()
    batch_commands = collections.Counter()
    batch_queries = collections.Counter()
    role_block_profiles = collections.Counter()
    details_status = collections.Counter()
    for f in manifest["files"]:
        if not f["included"]:
            continue
        with source_path(f).open("rb") as handle:
            data = handle.read(f["fixed_bytes"])
        if (
            len(data) != f["fixed_bytes"]
            or hashlib.sha256(data).hexdigest() != f["sha256"]
        ):
            raise ValueError("Input prefix changed: " + f["relative_path"])
        label = f["source"] + ":" + f["relative_path"]
        calls = []
        results = []
        allhash = []
        messagehash = []
        entryids = collections.Counter()
        responseids = collections.Counter()
        entry_types = collections.Counter()
        custom = collections.Counter()
        body_hashes = collections.Counter()
        content_hashes = collections.Counter()
        roles = collections.Counter()
        block_counts = collections.Counter()
        stop = collections.Counter()
        for n, x, error in entries(data):
            if error or x is None:
                continue
            t, origin = record_time(x)
            if not t or not START <= t < END:
                continue
            typ = str(x.get("type", "<missing>"))
            entry_types[typ] += 1
            if "customType" in x:
                custom[str(x["customType"])] += 1
                custom_by_entry[f["source"], typ, str(x["customType"])] += 1
            for field in ["data", "details"]:
                if field in x:
                    value = x[field]
                    payload_schemas[
                        f["source"],
                        typ,
                        str(x.get("customType", "")),
                        field,
                        ",".join(sorted(value))
                        if isinstance(value, dict)
                        else type(value).__name__,
                    ] += 1
            if x.get("id"):
                entryids[digest(x["id"])] += 1
            record_hash = digest(x)
            allhash.append(record_hash)
            if typ != "session":
                body_hashes[record_hash] += 1
            if len(entry_samples[typ]) < 3:
                entry_samples[typ].append(
                    {
                        "file": label,
                        "line": n,
                        "record_sha256": record_hash,
                        "keys": sorted(x),
                    }
                )
            if typ != "message" or not isinstance(x.get("message"), dict):
                continue
            m = x["message"]
            role = str(m.get("role", "<missing>"))
            roles[role] += 1
            mh = digest(m)
            messagehash.append(mh)
            content_hashes[mh] += 1
            if m.get("responseId"):
                responseids[digest(m["responseId"])] += 1
            content = m.get("content")
            blocks = content if isinstance(content, list) else []
            texts = []
            types = collections.Counter()
            images = 0
            resources = 0
            nonobject = 0
            for bi, b in enumerate(blocks):
                if not isinstance(b, dict):
                    nonobject += 1
                    continue
                bt = str(b.get("type", "<missing>"))
                types[bt] += 1
                if bt == "text" and isinstance(b.get("text"), str):
                    texts.append(b["text"])
                if bt == "image":
                    images += 1
                if bt in [
                    "resource",
                    "resource_link",
                    "embedded_resource",
                    "file",
                    "audio",
                    "video",
                ]:
                    resources += 1
                if role == "assistant" and bt == "toolCall":
                    call = {
                        "file": label,
                        "line": n,
                        "block_index": bi,
                        "tool": str(b.get("name", "<missing>")),
                        "id_sha256": digest(b["id"])
                        if isinstance(b.get("id"), str) and b["id"]
                        else None,
                        "arguments_sha256": digest(b.get("arguments")),
                        "record_sha256": record_hash,
                    }
                    calls.append(call)
                    if b.get("name") == "ctx_batch_execute":
                        av = b.get("arguments")
                        if isinstance(av, dict):
                            batch_shapes[f["source"], ",".join(sorted(av))] += 1
                            if isinstance(av.get("commands"), list):
                                batch_commands[f["source"], len(av["commands"])] += 1
                            if isinstance(av.get("queries"), list):
                                batch_queries[f["source"], len(av["queries"])] += 1
            role_block_profiles[f["source"], role, ",".join(sorted(types))] += 1
            if isinstance(content, str):
                texts = [content]
            if role == "assistant":
                stop[str(m.get("stopReason", "<missing>"))] += 1
            block_counts.update(types)
            mr = {
                "file": label,
                "source": f["source"],
                "line": n,
                "role": role,
                "timestamp": iso(t),
                "record_sha256": record_hash,
                "message_sha256": mh,
                "content_kind": type(content).__name__,
                "block_count": len(blocks),
                "block_types": dict(types),
                "text_blocks": len(texts),
                "text_bytes": sum(text_stats(s)["bytes"] for s in texts),
                "text_lines": sum(text_stats(s)["lines"] for s in texts),
                "image_blocks": images,
                "resource_blocks": resources,
                "stop_reason": str(m.get("stopReason"))
                if role == "assistant"
                else None,
            }
            message_rows.append(mr)
            if role != "toolResult":
                continue
            observations, arrays, schema = details_observations(m.get("details"))
            details = m.get("details")
            if isinstance(details, dict):
                for key in ["status", "lifecycleStatus", "outputState"]:
                    value = details.get(key)
                    if isinstance(value, str) and re.fullmatch(
                        "[A-Za-z_-]{1,32}", value
                    ):
                        details_status[
                            f["source"], str(m.get("toolName", "<missing>")), key, value
                        ] += 1
            joined = "\n".join(texts)
            if re.search(
                "(?i)(truncat(?:ed|ion)|output (?:omitted|clipped)|"
                "showing (?:first|last) \\d+|output is too long)",
                joined,
            ):
                observations.append("truncation_text_candidate")
            if re.search(
                "(?i)(?:full output (?:saved|written)|output saved to|"
                "savedoutputpath|fulloutputpath|outputreference)",
                joined,
            ):
                observations.append("external_saved_reference_text_candidate")
            if re.search("(?i)\\b(?:cancelled|canceled|aborted)\\b", joined):
                observations.append("cancel_text_candidate")
            if re.search("(?i)\\b(?:error|failed|exception)\\b", joined):
                observations.append("error_text_candidate")
            rr = {
                **mr,
                "tool": str(m.get("toolName", "<missing>")),
                "id_sha256": digest(m["toolCallId"])
                if isinstance(m.get("toolCallId"), str) and m["toolCallId"]
                else None,
                "nonobject_blocks": nonobject,
                "text_block_stats": [{**text_stats(s), "form": form(s)} for s in texts],
                "block_key_signatures": dict(
                    collections.Counter(
                        ",".join(sorted(b)) for b in blocks if isinstance(b, dict)
                    )
                ),
                "details_kind": type(m["details"]).__name__
                if "details" in m
                else "absent",
                "details_key_signature": ",".join(sorted(m["details"]))
                if isinstance(m.get("details"), dict)
                else None,
                "details_shallow_typed_paths": schema,
                "details_results_arrays": arrays,
                "is_error_true": m.get("isError") is True,
                "is_error_false": m.get("isError") is False,
                "observations": sorted(set(observations)),
                "image_mime_counts": dict(
                    collections.Counter(
                        str(b.get("mimeType", "<missing>"))
                        for b in blocks
                        if isinstance(b, dict) and b.get("type") == "image"
                    )
                ),
            }
            results.append(rr)
            rows.append(rr)
        ci = collections.defaultdict(list)
        ri = collections.defaultdict(list)
        for c in calls:
            if c["id_sha256"]:
                ci[c["id_sha256"]].append(c)
        for r in results:
            if r["id_sha256"]:
                ri[r["id_sha256"]].append(r)
        pair = collections.Counter(
            {
                "call_occurrences": len(calls),
                "result_records": len(results),
                "calls_missing_id": sum(c["id_sha256"] is None for c in calls),
                "results_missing_id": sum(r["id_sha256"] is None for r in results),
                "unique_call_ids": len(ci),
                "unique_result_ids": len(ri),
                "call_ids_with_result": len(ci.keys() & ri.keys()),
                "call_ids_without_result": len(ci.keys() - ri.keys()),
                "result_ids_without_call": len(ri.keys() - ci.keys()),
                "duplicate_call_id_groups": sum(len(v) > 1 for v in ci.values()),
                "duplicate_call_id_extra_occurrences": sum(
                    max(0, len(v) - 1) for v in ci.values()
                ),
                "duplicate_result_id_groups": sum(len(v) > 1 for v in ri.values()),
                "duplicate_result_id_extra_occurrences": sum(
                    max(0, len(v) - 1) for v in ri.values()
                ),
            }
        )
        issues = []
        for key in sorted(ci.keys() | ri.keys()):
            cc = ci.get(key, [])
            rr = ri.get(key, [])
            if cc and rr:
                pair["matched_call_occurrences"] += len(cc)
                pair["matched_result_records"] += len(rr)
                if any(c["tool"] != r["tool"] for c in cc for r in rr):
                    pair["matched_ids_with_tool_name_mismatch"] += 1
                if min(r["line"] for r in rr) < min(c["line"] for c in cc):
                    pair["matched_ids_result_precedes_call"] += 1
            if len(cc) != 1 or len(rr) != 1:
                issues.append(
                    {
                        "id_sha256": key,
                        "call_lines": [c["line"] for c in cc],
                        "result_lines": [r["line"] for r in rr],
                        "call_tools": [c["tool"] for c in cc],
                        "result_tools": [r["tool"] for r in rr],
                    }
                )
        identities.extend(
            (
                {"source": f["source"], "file": label, "kind": kind, "id_sha256": key}
                for kind, index in [("call", ci), ("result", ri)]
                for key in index
            )
        )
        dedup_inputs.append(
            {
                "source": f["source"],
                "file": label,
                "header_id": f["header_id"],
                "file_sha256": f["sha256"],
                "nonheader_records_sha256": digest(allhash[1:]),
                "message_sequence_sha256": digest(messagehash),
                "message_hashes": set(messagehash),
                "record_hashes": set(body_hashes),
                "message_content_hashes": content_hashes,
            }
        )
        fr = {
            "file": label,
            "source": f["source"],
            "entry_types": dict(entry_types),
            "custom_types": dict(custom),
            "roles": dict(roles),
            "block_types": dict(block_counts),
            "stop_reasons": dict(stop),
            "tool_calls_by_name": dict(collections.Counter(c["tool"] for c in calls)),
            "tool_results_by_name": dict(
                collections.Counter(r["tool"] for r in results)
            ),
            "pairing": dict(pair),
            "pairing_issues": issues,
            "duplicate_entry_ids": {k: v for k, v in entryids.items() if v > 1},
            "duplicate_response_ids": {k: v for k, v in responseids.items() if v > 1},
            "duplicate_exact_messages": sum(
                v - 1 for v in content_hashes.values() if v > 1
            ),
            "assistant_multi_tool_call_messages": 0,
        }
        counts = collections.Counter(c["line"] for c in calls)
        fr["assistant_multi_tool_call_messages"] = sum(v >= 2 for v in counts.values())
        fr["assistant_tool_call_count_distribution"] = dict(
            collections.Counter(counts.values())
        )
        fr["call_records"] = calls
        file_rows.append(fr)
    aggregate = {}
    for source in ["top", "crew"]:
        fs = [f for f in file_rows if f["source"] == source]
        rs = [r for r in rows if r["source"] == source]
        ms = [m for m in message_rows if m["source"] == source]

        def total(key, records=fs):
            c = collections.Counter()
            for f in records:
                c.update(f[key])
            return dict(c)

        tools = []
        callnames = total("tool_calls_by_name")
        resultnames = total("tool_results_by_name")
        for name in sorted(
            set(callnames) | set(resultnames), key=lambda n: (-callnames.get(n, 0), n)
        ):
            toolrs = [r for r in rs if r["tool"] == name]
            tb = [b for r in toolrs for b in r["text_block_stats"]]

            def ct(key, records=toolrs):
                return dict(collections.Counter(str(r[key]) for r in records))

            def flatcount(key, records=toolrs):
                c = collections.Counter()
                for r in records:
                    c.update(r[key])
                return dict(c)

            tools.append(
                {
                    "tool": name,
                    "calls": callnames.get(name, 0),
                    "results": len(toolrs),
                    "result_block_count_distribution": ct("block_count"),
                    "result_block_types": flatcount("block_types"),
                    "multi_block_results": sum(r["block_count"] >= 2 for r in toolrs),
                    "multi_text_block_results": sum(
                        r["text_blocks"] >= 2 for r in toolrs
                    ),
                    "result_text_bytes": quant([r["text_bytes"] for r in toolrs]),
                    "result_text_lines": quant([r["text_lines"] for r in toolrs]),
                    "text_block_bytes": quant([b["bytes"] for b in tb]),
                    "text_block_lines": quant([b["lines"] for b in tb]),
                    "text_forms": dict(collections.Counter(b["form"] for b in tb)),
                    "details_kind_counts": ct("details_kind"),
                    "details_key_signatures": dict(
                        collections.Counter(
                            r["details_key_signature"]
                            for r in toolrs
                            if r["details_key_signature"] is not None
                        )
                    ),
                    "observations": dict(
                        collections.Counter(
                            o for r in toolrs for o in r["observations"]
                        )
                    ),
                    "is_error_true": sum(r["is_error_true"] for r in toolrs),
                    "image_blocks": sum(r["image_blocks"] for r in toolrs),
                    "resource_blocks": sum(r["resource_blocks"] for r in toolrs),
                    "details_results_array_cardinality": dict(
                        collections.Counter(
                            str(a["length"])
                            for r in toolrs
                            for a in r["details_results_arrays"]
                        )
                    ),
                    "samples": [
                        {
                            "file": r["file"],
                            "line": r["line"],
                            "record_sha256": r["record_sha256"],
                        }
                        for r in sorted(
                            toolrs,
                            key=lambda r: (-r["text_bytes"], r["file"], r["line"]),
                        )[:3]
                    ],
                }
            )
        aggregate[source] = {
            "files": len(fs),
            "pairing": total("pairing"),
            "entry_types": total("entry_types"),
            "custom_types": total("custom_types"),
            "message_roles": total("roles"),
            "all_message_block_types": total("block_types"),
            "stop_reasons": total("stop_reasons"),
            "assistant_multi_tool_call_messages": sum(
                f["assistant_multi_tool_call_messages"] for f in fs
            ),
            "duplicate_entry_id_groups": sum(len(f["duplicate_entry_ids"]) for f in fs),
            "duplicate_response_id_groups": sum(
                len(f["duplicate_response_ids"]) for f in fs
            ),
            "duplicate_exact_messages": sum(f["duplicate_exact_messages"] for f in fs),
            "all_result_blocks": sum(r["block_count"] for r in rs),
            "result_block_types": dict(
                sum(
                    (collections.Counter(r["block_types"]) for r in rs),
                    collections.Counter(),
                )
            ),
            "multi_block_results": sum(r["block_count"] >= 2 for r in rs),
            "multi_text_block_results": sum(r["text_blocks"] >= 2 for r in rs),
            "result_text_bytes": quant([r["text_bytes"] for r in rs]),
            "result_text_lines": quant([r["text_lines"] for r in rs]),
            "text_block_bytes": quant(
                [b["bytes"] for r in rs for b in r["text_block_stats"]]
            ),
            "text_forms": dict(
                collections.Counter(
                    b["form"] for r in rs for b in r["text_block_stats"]
                )
            ),
            "observations": dict(
                collections.Counter(o for r in rs for o in r["observations"])
            ),
            "is_error_true": sum(r["is_error_true"] for r in rs),
            "image_result_records": sum(r["image_blocks"] > 0 for r in rs),
            "image_blocks": sum(r["image_blocks"] for r in rs),
            "resource_blocks": sum(r["resource_blocks"] for r in rs),
            "all_role_text_bytes": quant([m["text_bytes"] for m in ms]),
            "message_role_text_sizes": {
                role: {
                    "bytes": quant([m["text_bytes"] for m in ms if m["role"] == role]),
                    "lines": quant([m["text_lines"] for m in ms if m["role"] == role]),
                }
                for role in sorted({m["role"] for m in ms})
            },
            "tools": tools,
        }
    overlaps = []
    for i, left in enumerate(dedup_inputs):
        for right in dedup_inputs[i + 1 :]:
            sharedm = len(left["message_hashes"] & right["message_hashes"])
            sharedr = len(left["record_hashes"] & right["record_hashes"])
            equal = [
                k
                for k in [
                    "header_id",
                    "file_sha256",
                    "nonheader_records_sha256",
                    "message_sequence_sha256",
                ]
                if left[k] == right[k]
            ]
            if equal or sharedm or sharedr:
                overlaps.append(
                    {
                        "left": left["file"],
                        "right": right["file"],
                        "cross_source": left["source"] != right["source"],
                        "equal_fields": equal,
                        "shared_exact_message_hashes": sharedm,
                        "shared_exact_nonheader_record_hashes": sharedr,
                    }
                )
    cross = [p for p in overlaps if p["cross_source"]]
    crossids = []
    for kind in ["call", "result"]:
        groups = collections.defaultdict(list)
        for item in identities:
            if item["kind"] == kind:
                groups[item["id_sha256"]].append(item)
        repeated = [
            {"id_sha256": key, "files": [i["file"] for i in items]}
            for key, items in groups.items()
            if len(items) > 1
        ]
        crossids.append(
            {
                "kind": kind,
                "repeated_across_file_groups": len(repeated),
                "cross_source_groups": sum(
                    len({i.split(":", 1)[0] for i in g["files"]}) > 1 for g in repeated
                ),
                "groups": repeated,
            }
        )
    duplicate_summary = {
        "file_pairs_with_overlap": len(overlaps),
        "cross_source_file_pairs_with_overlap": len(cross),
        "cross_source_equal_header_id_pairs": sum(
            "header_id" in p["equal_fields"] for p in cross
        ),
        "cross_source_equal_file_hash_pairs": sum(
            "file_sha256" in p["equal_fields"] for p in cross
        ),
        "cross_source_equal_message_sequence_pairs": sum(
            "message_sequence_sha256" in p["equal_fields"] for p in cross
        ),
        "same_source_equal_header_id_pairs": sum(
            not p["cross_source"] and "header_id" in p["equal_fields"] for p in overlaps
        ),
        "same_source_exact_file_pairs": sum(
            not p["cross_source"] and "file_sha256" in p["equal_fields"]
            for p in overlaps
        ),
        "same_source_equal_message_sequence_pairs": sum(
            not p["cross_source"] and "message_sequence_sha256" in p["equal_fields"]
            for p in overlaps
        ),
        "overlap_pairs": overlaps,
        "cross_file_tool_ids": crossids,
    }
    extra = {
        "entry_payload_schemas": [
            {
                "source": k[0],
                "entry_type": k[1],
                "custom_type": k[2],
                "field": k[3],
                "key_signature": k[4],
                "count": v,
            }
            for k, v in payload_schemas.items()
        ],
        "custom_names_by_entry_type": [
            {"source": k[0], "entry_type": k[1], "custom_type": k[2], "count": v}
            for k, v in custom_by_entry.items()
        ],
        "ctx_batch_argument_shapes": [
            {"source": k[0], "key_signature": k[1], "count": v}
            for k, v in batch_shapes.items()
        ],
        "ctx_batch_command_cardinality": [
            {"source": k[0], "length": k[1], "count": v}
            for k, v in batch_commands.items()
        ],
        "ctx_batch_query_cardinality": [
            {"source": k[0], "length": k[1], "count": v}
            for k, v in batch_queries.items()
        ],
        "message_role_block_profiles": [
            {"source": k[0], "role": k[1], "types": k[2], "count": v}
            for k, v in role_block_profiles.items()
        ],
        "top_level_details_status_values": [
            {"source": k[0], "tool": k[1], "field": k[2], "value": k[3], "count": v}
            for k, v in details_status.items()
        ],
    }
    dump("supplementary-structures.json", extra)
    dump("file-statistics.json", file_rows)
    dump("tool-result-metadata.json", rows)
    dump("message-metadata.json", message_rows)
    dump("statistics.json", aggregate)
    dump("deduplication.json", duplicate_summary)
    dump("entry-samples-metadata.json", dict(entry_samples))
    print(
        json.dumps(
            {
                "prefix_hashes_verified": len(file_rows),
                "aggregate": {
                    s: {k: v for k, v in a.items() if k != "tools"}
                    for s, a in aggregate.items()
                },
                "deduplication": {
                    k: v
                    for k, v in duplicate_summary.items()
                    if k not in ["overlap_pairs", "cross_file_tool_ids"]
                },
            },
            ensure_ascii=False,
        )
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("phase", choices=["analyze"])
    args = parser.parse_args()
    output = os.environ.get("IB_STATS_OUTPUT")
    OUT = (
        Path(output)
        if output
        else Path(tempfile.mkdtemp(prefix="octarium-information-bodies-"))
    )
    if OUT.resolve() == INPUT.resolve():
        parser.error("output must not overwrite the frozen input directory")
    OUT.mkdir(parents=True, exist_ok=True)
    print("Derived output directory: " + str(OUT))
    analyze()
