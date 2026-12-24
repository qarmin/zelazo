"""End-to-end scenarios in parallel: each scenario starts its own application process in `--stdio` mode (headless,
no Xvfb, no socket shared with another), drives it through the control protocol and checks the answers. Workers take
scenarios from one queue, the slowest first by the median of their earlier runs, so a run with -j N ends close to
the longest scenario's time. Each scenario writes what it sent and got into its own directory; the outcome does not
depend on N or on the order, as no two scenarios share a process.

usage: python3 -I tools/e2e/run.py [-j N] [--out DIR] [SCENARIO.json ...]
  (default: every tools/e2e/scenarios/*.json; the binaries are built first with `cargo build`)

A scenario: {"format": 1, "name": "...", "package": "zelazo-example-gallery", "app": ["target/debug/gallery", "--stdio"],
 "steps": [{"call": "input", "params": {...}, "expect": {"/result/messages/0": "Pressed"}}, ...]}
`cargo_args` (optional) are more arguments of the build, e.g. ["--features", "mock"]; E2E_ROOT names the project root
of another repository, whose scenarios are in its `scenarios/` folder.
`expect` maps JSON pointers into the answer to the values they must hold; a step with "error": true must fail.
"""

import json
import os
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

# Another project runs its own scenarios with this tool by naming its root: E2E_ROOT=/path/to/project
ROOT = os.environ.get("E2E_ROOT") or str(Path(__file__).resolve().parents[2])
FORMAT = 1
ANSWER_WITHIN = 60.0
TIMES_KEPT = 9


def pointer(document: Any, path: str) -> Any:
    """The value at a JSON pointer, or KeyError."""
    value = document
    for raw_part in path.split("/")[1:]:
        part = raw_part.replace("~1", "/").replace("~0", "~")
        value = value[int(part)] if isinstance(value, list) else value[part]
    return value


def step_problems(number: int, step: dict[str, Any], answer: dict[str, Any]) -> list[str]:
    label = f"step {number} ({step['call']})"
    problems = []
    if ("error" in answer) != step.get("error", False):
        problems.append(f"{label}: {answer.get('error') or 'no error'}")
    for path_in, wanted in step.get("expect", {}).items():
        try:
            found = pointer(answer, path_in)
        except (KeyError, IndexError, ValueError, TypeError):
            problems.append(f"{label}: nothing at {path_in}")
            continue
        if found != wanted:
            problems.append(f"{label}: {path_in} is {found!r}, not {wanted!r}")
    return problems


def run_scenario(path: str, out: str) -> dict[str, Any]:
    started = time.monotonic()
    with Path(path).open() as file:
        scenario = json.load(file)
    name = scenario["name"]
    folder = str(Path(out, name))
    Path(folder).mkdir(parents=True, exist_ok=True)
    problems = []
    if scenario.get("format") != FORMAT:
        return {"name": name, "passed": False, "seconds": 0.0, "problems": [f"format {scenario.get('format')}"]}
    app = [str(Path(ROOT, scenario["app"][0])), *scenario["app"][1:]]
    with (
        Path(str(Path(folder, "stderr.log"))).open("w") as errors,
        Path(str(Path(folder, "exchange.jsonl"))).open("w") as log,
    ):
        process = subprocess.Popen(
            app, cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=errors, text=True
        )
        stdin, stdout = process.stdin, process.stdout
        if stdin is None or stdout is None:
            msg = f"{name}: the application was started without pipes"
            raise RuntimeError(msg)
        try:
            for number, step in enumerate(scenario["steps"], start=1):
                request = {"jsonrpc": "2.0", "id": number, "method": step["call"]}
                if "params" in step:
                    request["params"] = step["params"]
                stdin.write(json.dumps(request) + "\n")
                stdin.flush()
                line = stdout.readline()
                if not line:
                    problems.append(f"step {number} ({step['call']}): the application ended")
                    break
                answer = json.loads(line)
                log.write(json.dumps({"request": request, "answer": answer}) + "\n")
                problems += step_problems(number, step, answer)
        finally:
            stdin.close()
            try:
                process.wait(timeout=ANSWER_WITHIN)
            except subprocess.TimeoutExpired:
                process.kill()
                problems.append("the application did not end when its input did")
    seconds = time.monotonic() - started
    return {"name": name, "passed": not problems, "seconds": round(seconds, 3), "problems": problems}


def median(values: Any) -> float:
    ordered = sorted(values)
    return ordered[len(ordered) // 2] if ordered else 0.0


def main(arguments: list[str]) -> int:
    jobs, out, paths = os.cpu_count() or 1, str(Path(ROOT, "tmp", "e2e")), []
    rest = iter(arguments)
    for argument in rest:
        if argument == "-j":
            jobs = int(next(rest))
        elif argument == "--out":
            out = next(rest)
        else:
            paths.append(argument)
    if not paths:
        own = Path(ROOT, "tools", "e2e", "scenarios")
        folder = str(own if own.is_dir() else Path(ROOT, "scenarios"))
        paths = sorted(
            str(Path(folder, name))
            for name in [entry.name for entry in Path(folder).iterdir()]
            if name.endswith(".json")
        )
    scenarios = [json.loads(Path(path).read_text()) for path in paths]
    packages = sorted({scenario.get("package") for scenario in scenarios} - {None})
    extra = sorted({arg for scenario in scenarios for arg in scenario.get("cargo_args", [])})
    build = ["cargo", "build", "-q"] + [flag for package in packages for flag in ("-p", package)] + extra
    if subprocess.run(build, cwd=ROOT, check=False).returncode != 0:
        print("FAILED: the applications do not build")
        return 2
    times_file = str(Path(out, "times.json"))
    times = json.loads(Path(times_file).read_text()) if Path(times_file).exists() else {}
    name_of = {path: json.loads(Path(path).read_text())["name"] for path in paths}
    # The slowest first: the last one to start is then a short one, and the run ends near its longest scenario.
    paths.sort(key=lambda path: -median(times.get(name_of[path], [])))
    run = time.strftime("%Y%m%d-%H%M%S") + f"-{os.getpid()}"
    folder = str(Path(out, run))
    Path(folder).mkdir(parents=True, exist_ok=True)
    started = time.monotonic()
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        results = list(pool.map(lambda path: run_scenario(path, folder), paths))
    wall = time.monotonic() - started
    results.sort(key=lambda result: result["name"])
    for result in results:
        kept = [*times.get(result["name"], []), result["seconds"]]
        times[result["name"]] = kept[-TIMES_KEPT:]
    with Path(times_file).open("w") as file:
        json.dump(times, file, indent=2, sort_keys=True)
    report = {"format": FORMAT, "jobs": jobs, "seconds": round(wall, 3), "results": results}
    with Path(str(Path(folder, "report.json"))).open("w") as file:
        json.dump(report, file, indent=2)
    lines = [
        f"# e2e {run}: {sum(r['passed'] for r in results)} of {len(results)} passed, {wall:.1f} s with -j {jobs}",
        "",
    ]
    lines += ["| scenario | result | seconds |", "| --- | --- | --- |"]
    lines += [f"| {r['name']} | {'ok' if r['passed'] else 'FAILED'} | {r['seconds']} |" for r in results]
    for result in results:
        lines += [f"- {result['name']}: {problem}" for problem in result["problems"]]
    with Path(str(Path(folder, "report.md"))).open("w") as file:
        file.write("\n".join(lines) + "\n")
    print("\n".join(lines))
    print(f"report: {os.path.relpath(folder, ROOT)}/report.md")
    return 0 if all(result["passed"] for result in results) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
