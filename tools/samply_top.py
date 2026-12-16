#!/usr/bin/env python3
"""The heaviest functions of a samply profile, without a browser: self time and total (inclusive) time per function.

Record with symbols saved beside the profile, then read it:
    samply record --save-only --unstable-presymbolicate -o tmp/app.json.gz -- target/debugfull/app ARGS
    python3 tools/samply_top.py tmp/app.json.gz [--thread NAME] [--top N] [--filter TEXT]

`--filter` keeps only the stacks that pass through a function whose name contains TEXT (e.g. a crate name).
"""

import argparse
import bisect
import collections
import gzip
import json
import re
from collections.abc import Callable
from pathlib import Path
from typing import Any

MAX_NAME_LENGTH = 140
ELLIPSIS = "..."


def symbolizer(syms_path: Path) -> Any:
    data = json.loads(Path(syms_path).read_text())
    strings = data["string_table"]
    tables = {}
    for lib in data["data"]:
        rows = sorted((entry["rva"], entry["size"], strings[entry["symbol"]]) for entry in lib["symbol_table"])
        tables[lib["debug_name"]] = ([row[0] for row in rows], rows)
    return tables


def short(name: str) -> str:
    name = re.sub(r"::h[0-9a-f]{16}$", "", name)
    return name if len(name) < MAX_NAME_LENGTH else name[: MAX_NAME_LENGTH - len(ELLIPSIS)] + ELLIPSIS


def tally(
    thread: dict[str, Any], stacks: dict[str, Any], frame_name: Callable[[Any], str], needle: str | None
) -> tuple[collections.Counter, collections.Counter, int]:
    names: dict[Any, str] = {}
    self_time, total_time = collections.Counter(), collections.Counter()
    samples = thread["samples"]
    weights = samples.get("weight") or [1] * samples["length"]
    counted = 0
    for sample_stack, sample_weight in zip(samples["stack"], weights, strict=False):
        weight = sample_weight or 1
        stack = sample_stack
        chain = []
        while stack is not None:
            frame = stacks["frame"][stack]
            if frame not in names:
                names[frame] = frame_name(frame)
            chain.append(names[frame])
            stack = stacks["prefix"][stack]
        if needle and not any(needle in name for name in chain):
            continue
        counted += weight
        if chain:
            self_time[chain[0]] += weight
        for name in set(chain):
            total_time[name] += weight
    return self_time, total_time, counted


def print_report(
    thread: dict[str, Any], counted: int, self_time: collections.Counter, total_time: collections.Counter, top: int
) -> None:
    print(f"thread {thread.get('name')}: {counted} samples")
    print("\nself:")
    for name, weight in self_time.most_common(top):
        print(f"  {100 * weight / max(counted, 1):5.1f}%  {name}")
    print("\ntotal:")
    for name, weight in total_time.most_common(top):
        print(f"  {100 * weight / max(counted, 1):5.1f}%  {name}")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("profile")
    parser.add_argument("--thread", default=None, help="thread or process name, the busiest one by default")
    parser.add_argument("--top", type=int, default=30)
    parser.add_argument("--filter", default=None)
    args = parser.parse_args()
    profile = json.loads(gzip.decompress(Path(args.profile).read_bytes()))
    tables = symbolizer(args.profile.removesuffix(".gz").removesuffix(".json") + ".json.syms.json")
    libs = profile["libs"]
    threads = profile["threads"]
    if args.thread:
        threads = [t for t in threads if args.thread in (t.get("name"), t.get("processName"))]
    thread = max(threads, key=lambda t: t["samples"]["length"])
    frames, stacks = thread["frameTable"], thread["stackTable"]
    funcs = thread["funcTable"]

    def frame_name(frame: Any) -> str:
        func = frames["func"][frame]
        resource = funcs["resource"][func]
        address = frames["address"][frame]
        lib_index = thread["resourceTable"]["lib"][resource] if resource is not None and resource >= 0 else None
        if lib_index is not None and address >= 0:
            lib = libs[lib_index]["debugName"]
            starts, rows = tables.get(lib, ([], []))
            at = bisect.bisect_right(starts, address) - 1
            if at >= 0 and rows[at][0] <= address < rows[at][0] + max(rows[at][1], 1):
                return short(rows[at][2])
            return f"{lib}+{address:#x}"
        return thread["stringArray"][funcs["name"][func]]

    self_time, total_time, counted = tally(thread, stacks, frame_name, args.filter)
    print_report(thread, counted, self_time, total_time, args.top)


if __name__ == "__main__":
    main()
