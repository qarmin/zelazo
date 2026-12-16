"""Renders the screens of two revisions of zelazo and publishes them to data_storer as snapshots, which it compares
(tools/data_storer, README "Using data_storer from a repository").

compare_visuals.py CONFIG REF [REF2]            REF2 defaults to the working tree
compare_visuals.py CONFIG --previous-version TAG
compare_visuals.py CONFIG --dirs A B            two existing screenshot directories
compare_visuals.py CONFIG --report RUN          an existing report directory, sent as it is (with --upload)
compare_visuals.py CONFIG --fake                made-up screens, nothing built: checks the tool and a server
compare_visuals.py CONFIG --clean
  --upload [HOST:PORT]  publish to data_storer: $DATA_STORER, else 127.0.0.1:8787, else the docker gateway
  --project NAME   the data_storer project (default: "data_storer.project" of the config)
  --implementation NAME  which implementation these screens are of (default: none, one implementation)
  --implementations A B  with --dirs: the implementation of each directory, e.g. an original and its port, which
                   data_storer then compares as peers; --rev TEXT names the revision both are of
  --peer NAME      also compare with the screens of this implementation at the same revision, if it has them
  --force          render and send the sides data_storer already has
  --json           print one JSON line at the end: url, comparison and the counts of the headline
  --out DIR        default: <repo>/tmp/visual, or $VISUAL_OUT

A snapshot is the screens of one revision, named by its commit; data_storer is asked first and only the sides it
does not have are rendered and sent. A revision other than the working tree is exported with `git worktree` and built
with a shared target directory; its screenshots are cached by commit. The "after" side is rendered twice and a
screen that differs between the two renders is tagged `unstable`.
"""

import argparse
import datetime as dt
import hashlib
import itertools
import json
import os
import platform
import shutil
import struct
import subprocess
import sys
import time
import zlib
from argparse import Namespace
from pathlib import Path
from subprocess import CompletedProcess
from typing import Any, NoReturn, TypedDict

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ds_client
import reports

MAX_CHANGES_LISTED = 40
MIN_CHANGE = 0.01
PAIR = 2

REPO = str(Path(__file__).resolve().parents[2])
WORKING_TREE = "working-tree"
TREE_SUFFIX = ".tree.json"
ELEMENTS_SUFFIX = ".elements.json"
# What a screen may write next to its picture, kept and uploaded with it.
BESIDE = (TREE_SUFFIX, reports.STATS_SUFFIX, reports.TAPE_SUFFIX, ".poses.json")


def fail(message: str) -> NoReturn:
    print(f"error: {message}", file=sys.stderr)
    sys.exit(1)


def git(*args: str, cwd: str = REPO) -> str:
    return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True).stdout.strip()


def resolve(ref: Any) -> str:
    try:
        return git("rev-parse", "--verify", f"{ref}^{{commit}}")
    except subprocess.CalledProcessError:
        fail(f"{ref} is not a branch, tag or commit here")


class Screen(TypedDict):
    name: str
    group: str
    command: list[str]
    fields: dict[str, Any]
    optional_args: list[list[str]]
    tapes: list[dict[str, Any]]


def screen_list(config: Any, root: str, binary: str) -> list[Screen]:
    """Every screen of the config with its name, group and command line (the binary's path filled in)."""
    screens: list[Screen] = []
    for entry in config["screens"]:
        exe = str(Path(binary, entry["binary"]))
        axes = []
        for axis, spec in entry.get("each", {}).items():
            if isinstance(spec, dict):
                listed = subprocess.run([exe, *spec["list"]], cwd=root, check=True, capture_output=True, text=True)
                values = [line.strip() for line in listed.stdout.splitlines() if line.strip()]
            else:
                values = spec
            axes.append([(axis, value) for value in values])
        for combination in itertools.product(*axes) if axes else [()]:
            fields = dict(combination)
            name = entry["name"].format(**fields)
            screens.append(
                {
                    "name": name,
                    "group": entry["group"],
                    "command": [exe, *entry["args"]],
                    "fields": fields,
                    "optional_args": entry.get("optional_args", []),
                    "tapes": entry.get("tapes", []),
                }
            )
    return screens


def build(root: str, target: str) -> str:
    packages = [arg for package in CONFIG["packages"] for arg in ("-p", package)]
    log = subprocess.run(
        ["cargo", "build", "--quiet", "--target-dir", target, *packages],
        cwd=root,
        capture_output=True,
        text=True,
        check=False,
    )
    if log.returncode != 0:
        fail(f"building {root} failed:\n{log.stderr[-4000:]}")
    return str(Path(target, "debug"))


def optional_groups(screen: Screen) -> list[Any]:
    """The options a screen is rendered with when its revision knows them: `tree_args` and `optional_args` of the
    config, then `optional_args` of its entry. Each may name `{tree}`, `{stats}`, `{tape}` (what the screen does by
    itself), `{strip}` (its pictures) and `{poses}` (the pose sheet's stem)."""
    groups = [CONFIG["tree_args"]] if CONFIG.get("tree_args") else []
    return groups + CONFIG.get("optional_args", []) + screen["optional_args"]


def run_logged(command: list[str], root: str, name: str, logs: str) -> CompletedProcess[str]:
    run = subprocess.run(command, cwd=root, capture_output=True, text=True, timeout=300, check=False)
    if run.returncode != 0:
        Path(logs).mkdir(parents=True, exist_ok=True)
        with Path(str(Path(logs, name + ".log"))).open("w") as file:
            file.write(f"$ {' '.join(command)}\n{run.stdout}\n{run.stderr}")
    return run


def render(root: str, binary: str, into: str, logs: str) -> dict[str, Any]:
    """Renders every screen into `into`, with what it writes beside its picture; returns the errors by screen name."""
    Path(into).mkdir(parents=True, exist_ok=True)
    errors = {}
    for screen in screen_list(CONFIG, root, binary):
        name = screen["name"]
        png = str(Path(into, name + ".png"))
        beside = {
            "tree": str(Path(into, name + TREE_SUFFIX)),
            "stats": str(Path(into, name + reports.STATS_SUFFIX)),
            "tape": str(Path(into, name + reports.TAPE_SUFFIX)),
            "strip": str(Path(into, name + ".strip.png")),
            "poses": str(Path(into, name + ".poses")),
        }
        plain = [part.format(png=png, **screen["fields"]) for part in screen["command"]]
        groups = optional_groups(screen)
        # A revision from before an option refuses it: the group it names is dropped (else the last) until it renders.
        while True:
            command = plain + [part.format(**beside) for group in groups for part in group]
            run = run_logged(command, root, name, logs)
            if run.returncode == 0 or not groups:
                break
            said = run.stderr + run.stdout
            named = [group for group in groups if any(f'"{part}"' in said for part in group if part.startswith("--"))]
            groups.remove(named[0] if named else groups[-1])
        if run.returncode != 0 or not Path(png).exists():
            errors[name] = (run.stderr or run.stdout or "no picture").strip()[-2000:]
            continue
        scratch = str(Path(into, ".scratch.png"))
        for tape in screen["tapes"]:
            if any(screen["fields"].get(field) != value for field, value in tape.get("only", {}).items()):
                continue
            command = [part.format(png=scratch, **screen["fields"]) for part in screen["command"]] + [
                "--tape",
                str(Path(into, f"{name}.{tape['name']}{reports.TAPE_SUFFIX}")),
                "--tape-strip",
                str(Path(into, f"{name}.{tape['name']}.strip.png")),
                "--tape-input",
                json.dumps(tape["input"]),
                "--tape-ms",
                str(tape.get("ms", 1000)),
            ]
            run_logged(command, root, f"{name}.{tape['name']}", logs)
        Path(scratch).unlink(missing_ok=True)
    return errors


def side(ref: Any, out: Path, *, twice: Any = False) -> tuple[Any, ...]:
    """Screenshots of `ref` (None: the working tree): (directory, errors, label, commit, unstable names)."""
    if ref is None:
        target = str(Path(REPO, "target"))
        binary = build(REPO, target)
        shots = str(Path(out, "shots", WORKING_TREE))
        shutil.rmtree(shots, ignore_errors=True)
        commit = git("rev-parse", "HEAD") + ("+dirty" if git("status", "--porcelain") else "")
        root, label = REPO, WORKING_TREE
    else:
        commit = resolve(ref)
        shots = str(Path(out, "shots", commit))
        root, label = str(Path(out, "revs", commit)), ref
        done = str(Path(shots, ".done"))
        if Path(done).exists() and not twice:
            with Path(done).open() as file:
                return shots, json.load(file), label, commit, set()
        if not Path(root).exists():
            git("worktree", "add", "--detach", root, commit)
        binary = build(root, str(Path(out, "target")))
        shutil.rmtree(shots, ignore_errors=True)
    logs = str(Path(shots, ".logs"))
    errors = render(root, binary, shots, logs)
    unstable = set()
    if twice:
        again = shots + ".again"
        shutil.rmtree(again, ignore_errors=True)
        render(root, binary, again, logs)
        for name in [entry.name for entry in Path(shots).iterdir()]:
            other = str(Path(again, name))
            if name.endswith(".png") and Path(other).exists() and not same_file(str(Path(shots, name)), other):
                unstable.add(name[:-4])
        shutil.rmtree(again, ignore_errors=True)
    if ref is not None:
        with Path(str(Path(shots, ".done"))).open("w") as file:
            json.dump(errors, file)
    return shots, errors, label, commit, unstable


def flat_state(value: Any, prefix: str = "") -> dict[str, str]:
    """The state of a node as `name: text` pairs, nested values by a dotted name."""
    out = {}
    for name, inner in value.items():
        if isinstance(inner, dict):
            out.update(flat_state(inner, f"{prefix}{name}."))
        elif isinstance(inner, bool):
            if inner:
                out[prefix + name] = "true"
        elif inner is not None:
            out[prefix + name] = str(inner)
    return out


def write_elements(tree_path: str, elements_path: str) -> None:
    """The description of a screen data_storer compares in words (README "Elements of a screen"), from a tree.json:
    every visible node by its key with its role, text, rect, state and color tokens."""
    try:
        with Path(tree_path).open(encoding="utf-8") as file:
            nodes = json.load(file)["nodes"]
    except (OSError, ValueError, KeyError):
        return
    elements = []
    for node in nodes:
        if not node.get("visible", True):
            continue
        rect = node["rect"]
        attrs = flat_state(node.get("state", {}))
        for name in ("foreground", "background", "border", "opacity", "covered_by"):
            if node.get(name) is not None:
                attrs[name] = str(node[name])
        element = {
            "id": node["key"],
            "kind": node["role"],
            "rect": [rect["x"], rect["y"], rect["width"], rect["height"]],
        }
        text = node.get("text") or node.get("name")
        if text:
            element["text"] = text
        if attrs:
            element["attrs"] = attrs
        elements.append(element)
    with Path(elements_path).open("w", encoding="utf-8") as file:
        json.dump({"format": 1, "elements": elements}, file, ensure_ascii=False)


def structure_report(run: str, before: Any, after: Any) -> None:
    """Compares the trees the two sides wrote next to their pictures (tree_args of the config) and writes what
    changed in words to structure.md and structure.json of the run. Pixels say that a screen changed, this says what."""
    names = sorted(
        name[: -len(TREE_SUFFIX)]
        for name in [entry.name for entry in Path(before).iterdir()]
        if name.endswith(TREE_SUFFIX) and Path(str(Path(after, name))).exists()
    )
    if not names:
        return
    built = subprocess.run(
        ["cargo", "build", "--quiet", "-p", "zelazo-test", "--example", "tree_diff"],
        cwd=REPO,
        capture_output=True,
        text=True,
        check=False,
    )
    tool = str(Path(REPO, "target", "debug", "examples", "tree_diff"))
    if built.returncode != 0 or not Path(tool).exists():
        print(f"structure: the tree_diff tool did not build, no report\n{built.stderr[-1000:]}")
        return
    changed, failed = {}, {}
    for name in names:
        result = subprocess.run(
            [tool, str(Path(before, name + TREE_SUFFIX)), str(Path(after, name + TREE_SUFFIX)), "--json"],
            capture_output=True,
            text=True,
            check=False,
        )
        if result.returncode == 1:
            changed[name] = json.loads(result.stdout)["changes"]
        elif result.returncode != 0:
            failed[name] = result.stderr.strip()
    with Path(str(Path(run, "structure.json"))).open("w") as file:
        json.dump({"format": 1, "compared": len(names), "changed": changed, "failed": failed}, file, indent=1)
    lines = [f"# Structure: {len(changed)} of {len(names)} screens changed", ""]
    for name, changes in changed.items():
        lines.append(f"## {name}")
        lines += [f"- {sentence(change)}" for change in changes[:MAX_CHANGES_LISTED]]
        if len(changes) > MAX_CHANGES_LISTED:
            lines.append(f"- ... and {len(changes) - MAX_CHANGES_LISTED} more")
        lines.append("")
    for name, error in failed.items():
        lines += [f"## {name}", f"- not compared: {error}", ""]
    with Path(str(Path(run, "structure.md"))).open("w") as file:
        file.write("\n".join(lines))
    print(f"structure: {len(changed)} of {len(names)} screens changed ({Path(run, 'structure.md')!s})")
    for name, changes in list(changed.items())[:5]:
        print(f"  {name}: {sentence(changes[0])}" + (f" (+{len(changes) - 1})" if len(changes) > 1 else ""))


def sentence(change: Any) -> str:
    """One change of structure.json in words, as `TreeChange` prints itself."""
    kind, node = change["kind"], change["node"]
    if kind == "added":
        return f"{node} appeared"
    if kind == "removed":
        return f"{node} disappeared"
    if kind == "moved":
        ways = [
            f"{abs(change[axis]):g} px {names[change[axis] > 0]}"
            for axis, names in (("dx", ("left", "right")), ("dy", ("up", "down")))
            if abs(change[axis]) >= MIN_CHANGE
        ]
        inside = f" (with {change['inside']} nodes inside)" if change["inside"] else ""
        return f"{node} moved {' and '.join(ways)}{inside}"
    if kind == "resized":
        ways = [
            f"{abs(change[axis]):g} px {names[change[axis] > 0]}"
            for axis, names in (("dw", ("narrower", "wider")), ("dh", ("shorter", "taller")))
            if abs(change[axis]) >= MIN_CHANGE
        ]
        return f"{node} is {' and '.join(ways)}"
    return f"{node}: {change['field']} {change['before']} -> {change['after']}"


def same_file(a: str, b: str) -> bool:
    with Path(a).open("rb") as first, Path(b).open("rb") as second:
        return first.read() == second.read()


def pngs(directory: Path) -> set[str]:
    return (
        {name[:-4] for name in [entry.name for entry in Path(directory).iterdir()] if name.endswith(".png")}
        if Path(directory).is_dir()
        else set()
    )


def group_of(name: str) -> str:
    return name.split("__", 1)[0] if "__" in name else "examples"


def tags_at(commit: str) -> str | None:
    tags = git("tag", "--points-at", commit).split()
    versions = [tag for tag in tags if tag.lstrip("v")[:1].isdigit()]
    return (versions or tags or [None])[0]


def author() -> str | None:
    for name in ("GITHUB_ACTOR", "GITLAB_USER_LOGIN", "CI_COMMIT_AUTHOR"):
        if os.environ.get(name):
            return os.environ[name]
    try:
        return git("config", "user.name") or None
    except subprocess.CalledProcessError:
        return None


def dirty_digest() -> str:
    """A hash of everything that makes the working tree differ from HEAD, untracked files included."""
    digest = hashlib.sha1(git("diff", "HEAD").encode(), usedforsecurity=False)
    for name in git("ls-files", "--others", "--exclude-standard").splitlines():
        digest.update(name.encode())
        with Path(str(Path(REPO, name))).open("rb") as file:
            digest.update(file.read())
    return digest.hexdigest()[:8]


def describe(ref: Any, implementation: str) -> dict[str, Any]:
    """What data_storer needs to know about the snapshot of `ref` (None: the working tree), without rendering it."""
    now = dt.datetime.now(dt.UTC).isoformat(timespec="seconds")
    if ref is None:
        head = git("rev-parse", "HEAD")
        dirty = bool(git("status", "--porcelain"))
        branch = git("rev-parse", "--abbrev-ref", "HEAD")
        desc: dict[str, Any] = {
            "rev": f"{head[:12]}-dirty-{dirty_digest()}" if dirty else head,
            "rev_date": now if dirty else git("log", "-1", "--format=%cI", head),
            "tag": None if dirty else tags_at(head),
            "branch": None if branch == "HEAD" else branch,
        }
    else:
        commit = resolve(ref)
        is_tag = git("tag", "--list", ref) != ""
        desc = {
            "rev": commit,
            "rev_date": git("log", "-1", "--format=%cI", commit),
            "tag": tags_at(commit),
            "branch": None if is_tag or ref == commit or commit.startswith(ref) else ref,
        }
    desc.update(
        {
            "author": author(),
            "source": "ci" if os.environ.get("CI") else "manual",
            "properties": {
                "system": f"{platform.system().lower()}-{platform.machine()}",
                "renderer": "cpu reference (tiny-skia), built-in fonts",
                "tool": "compare_visuals",
            },
        }
    )
    if implementation:
        desc["implementation"] = implementation
    return {key: value for key, value in desc.items() if value is not None}


def copy_screens(source: Path, run: str, folder: str) -> None:
    for name in pngs(source):
        target = str(Path(run, folder, group_of(name), name + ".png"))
        Path(target).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(str(Path(source, name + ".png")), target)
        tree = str(Path(source, name + TREE_SUFFIX))
        if Path(tree).exists():
            write_elements(tree, target[:-4] + ELEMENTS_SUFFIX)
        for file_name in [entry.name for entry in Path(source).iterdir()]:
            if file_name.startswith(name + ".") and file_name.endswith(BESIDE):
                shutil.copyfile(str(Path(source, file_name)), str(Path(target).parent / file_name))
        elements = str(Path(source, name + ELEMENTS_SUFFIX))
        if not Path(tree).exists() and Path(elements).exists():
            shutil.copyfile(elements, target[:-4] + ELEMENTS_SUFFIX)


def write_run(snapshots: Any, out: Path, auto_compare: Any) -> str:
    """Writes one directory per snapshot and a version 2 data_storer.json into a new run directory; returns it.

    A snapshot is `{"desc", "dir", "errors", "unstable"}`; its screens go to `<group>/<name>.png`."""
    run = str(Path(out, "compare", time.strftime("%Y%m%d-%H%M%S")))
    entries = []
    for index, snapshot in enumerate(snapshots):
        folder = f"snapshot{index}"
        info = {}
        copy_screens(snapshot["dir"], run, folder)
        for name, error in snapshot.get("errors", {}).items():
            info[f"{group_of(name)}/{name}"] = {"error": error}
        for name in snapshot.get("unstable", ()):
            info.setdefault(f"{group_of(name)}/{name}", {}).update(
                {"tags": ["unstable"], "note": "differs between two renders of the same revision"}
            )
        Path(str(Path(run, folder))).mkdir(parents=True, exist_ok=True)
        if info:
            with Path(str(Path(run, folder, "screens.json"))).open("w") as file:
                json.dump(info, file, indent=1)
        entries.append({"dir": folder, **snapshot["desc"]})
    with Path(str(Path(run, "data_storer.json"))).open("w") as file:
        json.dump({"version": 2, "auto_compare": auto_compare, "snapshots": entries}, file, indent=1)
    shots = sum(len(pngs(snapshot["dir"])) for snapshot in snapshots)
    print(f"report: {run} ({len(snapshots)} snapshots, {shots} screens)")
    if len(snapshots) == PAIR:
        before, after = snapshots[0]["dir"], snapshots[1]["dir"]
        structure_report(run, before, after)
        reports.stats_report(run, before, after)
        reports.motion_report(run, before, after, REPO)
    return run


def publish(descs: Any, snapshots: Any, found: Any, server: str, project: str, args: Namespace) -> tuple[Any, ...]:
    """Sends the snapshots the server lacks, makes sure the two sides are compared; returns the comparison."""
    ids = [snapshot["id"] if snapshot else None for snapshot in found]
    if snapshots:
        run = write_run(snapshots, args.out, auto_compare=len(snapshots) == PAIR)
        stored = ds_client.upload(server, project, run)
        sent = iter(stored["snapshots"])
        ids = [identifier or next(sent)["id"] for identifier in ids]
        if len(snapshots) == PAIR and stored["comparisons"]:
            return stored["comparisons"][0], ids
    if ids[0] == ids[1]:
        fail(f"nothing to compare: both sides are {descs[0]['rev']}")
    return ds_client.compare(server, project, ids[0], ids[1]), ids


def finish(comparison: Any, server: str, args: Namespace) -> None:
    url = f"http://{server}{comparison.get('url') or '/p/' + args.project + '/compare/' + comparison['id'] + '/'}"
    print(f"compared: {url}")
    if args.json:
        print(json.dumps({"url": url, "comparison": comparison["id"], **(comparison.get("headline") or {})}))


def fake_png(
    path: str,
    width: int,
    height: int,
    color: tuple[int, int, int],
    square: tuple[int, int, int, tuple[int, int, int]] | None = None,
) -> None:
    """A solid picture, optionally with a square of another color: enough to exercise a comparison."""
    rows = []
    for y in range(height):
        row = bytearray([0])
        for x in range(width):
            fill = color
            if square is not None and square[0] <= x < square[0] + square[2] and square[1] <= y < square[1] + square[2]:
                fill = square[3]
            row += bytes(fill)
        rows.append(bytes(row))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    with Path(path).open("wb") as file:
        file.write(
            b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(b"".join(rows)))
            + chunk(b"IEND", b"")
        )


def fake(out: Path) -> tuple[str, str, dict[str, str]]:
    before, after = str(Path(out, "fake", "before")), str(Path(out, "fake", "after"))
    for directory in (before, after):
        shutil.rmtree(directory, ignore_errors=True)
        Path(directory).mkdir(parents=True)
    gray = (40, 42, 50)
    fake_png(str(Path(before, "fake__identical.png")), 120, 80, gray)
    fake_png(str(Path(after, "fake__identical.png")), 120, 80, gray)
    fake_png(str(Path(before, "fake__changed.png")), 120, 80, gray)
    fake_png(str(Path(after, "fake__changed.png")), 120, 80, gray, (30, 20, 24, (79, 140, 255)))
    fake_png(str(Path(before, "fake__removed.png")), 120, 80, gray)
    fake_png(str(Path(after, "fake__added.png")), 120, 80, (79, 140, 255))
    errors = {"fake__failed": "made up: the screen could not be rendered"}
    return before, after, errors


def parse_arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("config")
    parser.add_argument("refs", nargs="*")
    parser.add_argument("--previous-version")
    parser.add_argument("--dirs", nargs=2)
    parser.add_argument("--report")
    parser.add_argument("--fake", action="store_true")
    parser.add_argument("--clean", action="store_true")
    parser.add_argument("--upload", nargs="?", const="")
    parser.add_argument("--project")
    parser.add_argument("--implementation")
    parser.add_argument("--implementations", nargs=2)
    parser.add_argument("--rev")
    parser.add_argument("--peer")
    parser.add_argument("--force", action="store_true")
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--out", default=os.environ.get("VISUAL_OUT", str(Path(REPO, "tmp", "visual"))))
    return parser.parse_args()


def clean(out: Path) -> None:
    revs = str(Path(out, "revs"))
    for name in [entry.name for entry in Path(revs).iterdir()] if Path(revs).is_dir() else []:
        git("worktree", "remove", "--force", str(Path(revs, name)))
    for name in ("revs", "target", "shots", "fake"):
        shutil.rmtree(str(Path(out, name)), ignore_errors=True)
    git("worktree", "prune")
    print(f"cleaned {out} (reports in {Path(out, 'compare')!s} stay)")


def upload_report(args: argparse.Namespace, out: Path, server: str | None) -> None:
    run = args.report if Path(args.report).is_dir() else str(Path(out, "compare", args.report))
    if not (Path(run) / "data_storer.json").is_file():
        fail(f"{run} is not a report")
    if server is None:
        fail("--report needs --upload")
    stored = ds_client.upload(server, args.project, run)
    finish(stored["comparisons"][0] if stored.get("comparisons") else {"id": "", "url": stored["url"]}, server, args)


def find_stored(descs: list, server: str, args: argparse.Namespace) -> list:
    return [
        None
        if args.force
        else ds_client.find_snapshot(server, args.project, d["rev"], d.get("implementation", "default"))
        for d in descs
    ]


def compare_directories(args: argparse.Namespace, out: Path, server: str | None) -> None:
    if args.fake:
        before, after, errors = fake(out)
        names, error_sets = ["fake-before", "fake-after"], [{}, errors]
    else:
        before, after = args.dirs
        names, error_sets = [Path(d).resolve().name for d in args.dirs], [{}, {}]
    sides = args.implementations or [args.implementation, args.implementation]
    if args.implementations:
        names = [args.rev or time.strftime("%Y%m%d-%H%M%S")] * 2
    snapshots = [
        {
            "desc": {
                "rev": name,
                "source": "manual",
                "author": author() or "unknown",
                **({"implementation": implementation} if implementation else {}),
            },
            "dir": directory,
            "errors": errors_of,
        }
        for name, directory, errors_of, implementation in zip(names, (before, after), error_sets, sides, strict=False)
    ]
    descs = [snapshot["desc"] for snapshot in snapshots]
    if not server:
        write_run(snapshots, out, auto_compare=True)
        return
    found = find_stored(descs, server, args)
    snapshots = [snapshot for snapshot, stored in zip(snapshots, found, strict=False) if not stored]
    comparison, _ = publish(descs, snapshots, found, server, args.project, args)
    finish(comparison, server, args)


def pick_refs(args: argparse.Namespace) -> list:
    if args.previous_version:
        after_ref = args.previous_version
        return [git("describe", "--tags", "--abbrev=0", f"{resolve(after_ref)}^"), after_ref]
    if args.refs and len(args.refs) <= PAIR:
        return [args.refs[0], args.refs[1] if len(args.refs) == PAIR else None]
    fail("give REF [REF2], --previous-version TAG, --dirs A B, --report RUN, --fake or --clean")
    return []


def compare_refs(args: argparse.Namespace, out: Path, server: str | None) -> None:
    refs = pick_refs(args)
    descs = [describe(ref, args.implementation) for ref in refs]
    found = [None, None]
    if server:
        found = find_stored(descs, server, args)
        for ref, stored in zip(refs, found, strict=False):
            if stored:
                print(f"data_storer already has {stored['id']} ({ref or WORKING_TREE}), not rendering it")
    snapshots = []
    for index, (ref, desc) in enumerate(zip(refs, descs, strict=False)):
        if found[index]:
            continue
        shots, errors, _, _, unstable = side(ref, out, twice=index == 1)
        snapshots.append({"desc": desc, "dir": shots, "errors": errors, "unstable": unstable})
    if not server:
        write_run(snapshots, out, auto_compare=True)
        return
    comparison, ids = publish(descs, snapshots, found, server, args.project, args)
    finish(comparison, server, args)
    if args.peer:
        peer = ds_client.find_snapshot(server, args.project, descs[1]["rev"], args.peer)
        if peer:
            finish(ds_client.compare(server, args.project, ids[1], peer["id"]), server, args)
        else:
            print(f"no snapshot of {args.peer} at {descs[1]['rev']} on data_storer yet")


def main() -> None:
    args = parse_arguments()
    with Path(args.config).open() as file:
        CONFIG.update(json.load(file))
    if CONFIG.get("format") != 1:
        fail(f"{args.config}: unknown format {CONFIG.get('format')}, this tool reads format 1")
    args.out = str(Path(args.out).resolve())
    args.project = args.project or CONFIG.get("data_storer", {}).get("project")
    out = Path(args.out)
    if args.clean:
        clean(out)
        return
    server = None
    if args.upload is not None:
        if not args.project:
            fail("no project: give --project or set data_storer.project in the config")
        server = ds_client.resolve_server(args.upload)
    if args.report:
        upload_report(args, out, server)
    elif args.fake or args.dirs:
        compare_directories(args, out, server)
    else:
        compare_refs(args, out, server)


CONFIG = {}

if __name__ == "__main__":
    main()
