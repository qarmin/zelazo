"""What compare_visuals.py says about two sides beyond their pictures: how the animations of a screen changed (from
the `<name>[.<tape>].tape.json` tapes, `motion.md`, `motion.json`, `motion.html` with the curves of both sides) and
which screens cost more to build (from `<name>.stats.json`, `stats.md`, `stats.json`), also when no pixel changed.
"""

import base64
import html
import json
import subprocess
from pathlib import Path
from typing import Any, TypedDict

MIN_RANGE = 1e-6
RGBA_HEX_LENGTH = 9

TAPE_SUFFIX = ".tape.json"
STRIP_SUFFIX = ".strip.png"
STATS_SUFFIX = ".stats.json"
PNG = ".png"

# The numbers of stats.json that grow when a screen costs more to build, by a name a person reads.
COSTS = [
    (("nodes",), "nodes"),
    (("scene", "commands"), "commands"),
    (("drawn",), "drawn commands"),
    (("glyphs",), "glyphs"),
    (("kept", "solved_nodes"), "solved nodes"),
    (("kept", "placed_nodes"), "placed nodes"),
    (("errors",), "errors"),
    (("warnings",), "warnings"),
]

CHANNELS = ["x", "y", "width", "height"]
COLORS = ["fill", "border", "ink"]


def load(path: str) -> Any:
    try:
        with Path(path).open(encoding="utf-8") as file:
            return json.load(file)
    except (OSError, ValueError):
        return None


def named(directory: Path, suffix: str) -> set[str]:
    if not Path(directory).is_dir():
        return set()
    return {
        name[: -len(suffix)] for name in [entry.name for entry in Path(directory).iterdir()] if name.endswith(suffix)
    }


def same_bytes(a: str, b: str) -> bool:
    if not (Path(a).exists() and Path(b).exists()):
        return False
    with Path(a).open("rb") as first, Path(b).open("rb") as second:
        return first.read() == second.read()


def number_at(stats: Any, path: tuple[str] | tuple[str, str]) -> float | int | None:
    value = stats
    for part in path:
        value = value.get(part) if isinstance(value, dict) else None
    return value if isinstance(value, (int, float)) else None


class Move(TypedDict):
    number: str
    before: float
    after: float


class Change(TypedDict):
    grew: bool
    same_pixels: bool
    numbers: list[Move]


def stats_report(run: Any, before: Any, after: Any) -> None:
    """Screens whose build numbers grew or shrank, the ones that grew first; says when their pictures are the same."""
    names = sorted(named(before, STATS_SUFFIX) & named(after, STATS_SUFFIX))
    if not names:
        return
    changed: dict[str, Change] = {}
    for name in names:
        old, new = load(str(Path(before, name + STATS_SUFFIX))), load(str(Path(after, name + STATS_SUFFIX)))
        if old is None or new is None:
            continue
        moves: list[Move] = []
        for path, label in COSTS:
            a, b = number_at(old, path), number_at(new, path)
            if a is not None and b is not None and a != b:
                moves.append({"number": label, "before": a, "after": b})
        if moves:
            changed[name] = {
                "grew": any(move["after"] > move["before"] for move in moves),
                "same_pixels": same_bytes(str(Path(before, name + PNG)), str(Path(after, name + PNG))),
                "numbers": moves,
            }
    with Path(str(Path(run, "stats.json"))).open("w") as file:
        json.dump({"format": 1, "compared": len(names), "changed": changed}, file, indent=1)
    grew = [name for name, change in changed.items() if change["grew"]]
    lines = [f"# Frame numbers: {len(grew)} of {len(names)} screens cost more, {len(changed) - len(grew)} less", ""]
    for name in sorted(changed, key=lambda name: (not changed[name]["grew"], name)):
        change = changed[name]
        same = " (the same pixels)" if change["same_pixels"] else ""
        said = ", ".join(
            f"{move['number']} {move['before']} -> {move['after']} ({move['after'] - move['before']:+})"
            for move in change["numbers"]
        )
        lines.append(f"- {name}{same}: {said}")
    with Path(str(Path(run, "stats.md"))).open("w") as file:
        file.write("\n".join(lines) + "\n")
    print(f"frame numbers: {len(grew)} of {len(names)} screens cost more ({Path(run, 'stats.md')!s})")
    for name in grew[:5]:
        first = changed[name]["numbers"][0]
        print(f"  {name}: {first['number']} {first['before']} -> {first['after']}")


def tape_tool(repo: Any) -> str | None:
    built = subprocess.run(
        ["cargo", "build", "--quiet", "-p", "zelazo-test", "--example", "tape_diff"],
        cwd=repo,
        capture_output=True,
        text=True,
        check=False,
    )
    tool = str(Path(repo, "target", "debug", "examples", "tape_diff"))
    if built.returncode != 0 or not Path(tool).exists():
        print(f"motion: the tape_diff tool did not build, no report\n{built.stderr[-1000:]}")
        return None
    return tool


def compare_tapes(tool: str, names: list[str], before: Any, after: Any) -> tuple[dict, dict, dict]:
    changed, only, failed = {}, {}, {}
    for name in names:
        old, new = str(Path(before, name + TAPE_SUFFIX)), str(Path(after, name + TAPE_SUFFIX))
        if not (Path(old).exists() and Path(new).exists()):
            only[name] = "after" if Path(new).exists() else "before"
            continue
        result = subprocess.run([tool, old, new, "--json"], capture_output=True, text=True, check=False)
        if result.returncode == 1:
            changed[name] = json.loads(result.stdout)["changes"]
        elif result.returncode != 0:
            failed[name] = result.stderr.strip()
    return changed, only, failed


def motion_report(run: Any, before: Any, after: Any, repo: Any) -> None:
    """Every tape both sides wrote compared by `tape_diff`; the changed ones with their curves in motion.html."""
    names = sorted(named(before, TAPE_SUFFIX) | named(after, TAPE_SUFFIX))
    if not names:
        return
    tool = tape_tool(repo)
    if tool is None:
        return
    changed, only, failed = compare_tapes(tool, names, before, after)
    with Path(str(Path(run, "motion.json"))).open("w") as file:
        json.dump(
            {"format": 1, "compared": len(names) - len(only), "changed": changed, "only": only, "failed": failed},
            file,
            indent=1,
        )
    lines = [f"# Motion: {len(changed)} of {len(names) - len(only)} animation tapes changed", ""]
    for name, changes in changed.items():
        lines.append(f"## {name}")
        lines += [f"- {sentence(change)}" for change in changes[:40]]
        lines.append("")
    for name, side in only.items():
        lines += [f"## {name}", f"- only the {side} side has this tape", ""]
    for name, error in failed.items():
        lines += [f"## {name}", f"- not compared: {error}", ""]
    with Path(str(Path(run, "motion.md"))).open("w") as file:
        file.write("\n".join(lines))
    write_motion_html(str(Path(run, "motion.html")), changed, before, after)
    print(f"motion: {len(changed)} of {len(names) - len(only)} tapes changed ({Path(run, 'motion.html')!s})")
    for name, changes in list(changed.items())[:5]:
        print(f"  {name}: {sentence(changes[0])}" + (f" (+{len(changes) - 1})" if len(changes) > 1 else ""))


def settles_sentence(change: Any) -> str:
    old, new = change["before"], change["after"]
    if old is not None and new is not None:
        return f"the screen settles at {new} ms instead of {old} ms"
    if new is None:
        return f"nothing moves any more (it settled at {old} ms)"
    return f"something moves now, until {new} ms"


def span_text(pair: Any) -> str:
    return f"at {pair[0]} ms in one step" if pair[0] == pair[1] else f"{pair[0]}-{pair[1]} ms"


def node_sentence(change: Any) -> str:
    kind, node = change["kind"], change["node"]
    if kind == "started":
        return f"{node} animates now, {span_text(change['span'])}"
    if kind == "stopped":
        return f"{node} no longer animates (it moved {span_text(change['span'])})"
    if kind == "timing":
        return f"{node} moves {span_text(change['after'])} instead of {span_text(change['before'])}"
    if kind in ("starts", "ends"):
        return f"{node} {kind[:-1]}s with {change['channel']} {change['after']} instead of {change['before']}"
    return f"{node} {change['channel']} at {change['at_ms']} ms is {change['after']} instead of {change['before']}"


def sentence(change: Any) -> str:
    """One change of motion.json in words, as `TapeChange` prints itself."""
    kind = change["kind"]
    if kind == "moments":
        return "the tapes were taken at other moments"
    if kind == "settles":
        return settles_sentence(change)
    return node_sentence(change)


def track_value(look: Any, channel: str) -> Any:
    if look is None:
        return None
    if channel in COLORS or channel == "turn":
        return look.get(channel)
    drawn = look.get("drawn")
    return drawn[CHANNELS.index(channel)] if drawn else None


def plot(at_ms: Any, series: Any, width: float = 520, height: float = 120) -> str:
    """An SVG of numeric curves sharing one time axis: `series` is [(label, css color, dashed, values)]."""
    values = [v for _, _, _, vs in series for v in vs if v is not None]
    if not values or not at_ms:
        return ""
    low, high = min(values), max(values)
    if high - low < MIN_RANGE:
        low, high = low - 1, high + 1
    end = max(at_ms[-1], 1)
    pad = 28

    def point(ms: Any, value: Any) -> tuple[float, float]:
        return (pad + (width - pad - 6) * ms / end, 6 + (height - 24) * (1 - (value - low) / (high - low)))

    parts = [
        f'<svg width="{width}" height="{height}" class="plot">',
        f'<text x="2" y="12">{high:g}</text><text x="2" y="{height - 18}">{low:g}</text>',
        f'<text x="{pad}" y="{height - 4}">0</text><text x="{width - 50}" y="{height - 4}">{end} ms</text>',
    ]
    for _, color, dashed, vs in series:
        points = " ".join(
            f"{x:.1f},{y:.1f}" for x, y in (point(ms, v) for ms, v in zip(at_ms, vs, strict=False) if v is not None)
        )
        dash = ' stroke-dasharray="4 3"' if dashed else ""
        parts.append(f'<polyline points="{points}" fill="none" stroke="{color}" stroke-width="1.5"{dash}/>')
    parts.append("</svg>")
    return "".join(parts)


def alpha(color: str) -> int | None:
    """The alpha of `#rrggbb[aa]` out of 255; `None` for no color."""
    if not color:
        return None
    return int(color[7:9], 16) if len(color) == RGBA_HEX_LENGTH else 255


def swatches(at_ms: Any, values: Any) -> str:
    cells = []
    for ms, value in zip(at_ms, values, strict=False):
        color = value or "transparent"
        cells.append(f'<span class="sw" title="{ms} ms: {html.escape(str(value))}" style="background:{color}"></span>')
    return "".join(cells)


def track_html(path: Path, old_tape: Any, new_tape: Any) -> str:
    tracks = [next((t for t in tape.get("tracks", []) if t["path"] == path), None) for tape in (old_tape, new_tape)]
    old, new = tracks
    at_ms = new_tape.get("at_ms", [])
    rows = []
    for channel in [*CHANNELS, "turn"]:
        series = []
        for label, color, dashed, track in (("before", "#9aa1ad", True, old), ("after", "#4f8cff", False, new)):
            if track:
                series.append((label, color, dashed, [track_value(look, channel) for look in track["looks"]]))
        if any(len(set(vs)) > 1 for _, _, _, vs in series) or len({tuple(vs) for _, _, _, vs in series}) > 1:
            rows.append(f"<div class='row'><b>{channel}</b>{plot(at_ms, series)}</div>")
    for channel in COLORS:
        strips = [
            (label, [track_value(look, channel) for look in track["looks"]])
            for label, track in (("before", old), ("after", new))
            if track
        ]
        if any(len(set(vs)) > 1 for _, vs in strips) or len({tuple(vs) for _, vs in strips}) > 1:
            rows.append(
                f"<div class='row'><b>{channel}</b><div>"
                + "".join(f"<div class='strip'><i>{label}</i>{swatches(at_ms, vs)}</div>" for label, vs in strips)
                + "</div></div>"
            )
            alphas = [
                (label, color, dashed, [alpha(value) for value in vs])
                for (label, vs), color, dashed in zip(strips, ("#9aa1ad", "#4f8cff"), (True, False), strict=False)
            ]
            if any(len(set(vs)) > 1 for _, _, _, vs in alphas):
                rows.append(f"<div class='row'><b>{channel} alpha</b>{plot(at_ms, alphas)}</div>")
    return "".join(rows)


def strips_html(name: str, before: Any, after: Any) -> str:
    """The strips of both sides next to each other, embedded so the page stands alone."""
    cells = []
    for label, side in (("before", before), ("after", after)):
        try:
            with Path(str(Path(side, name + STRIP_SUFFIX))).open("rb") as file:
                data = base64.b64encode(file.read()).decode("ascii")
        except OSError:
            cells.append(f"<figure><figcaption>{label}: no strip</figcaption></figure>")
            continue
        cells.append(f"<figure><figcaption>{label}</figcaption><img src='data:image/png;base64,{data}'></figure>")
    return f"<div class='strips'>{''.join(cells)}</div>"


def write_motion_html(target: str, changed: Any, before: Any, after: Any) -> None:
    """The changed tapes with every node they name: position curves of both sides on one plot (before dashed grey,
    after blue) and colors as a strip of swatches a moment each, before above after, and the picture strips of both sides next to each other."""
    body = []
    for name, changes in changed.items():
        old_tape = load(str(Path(before, name + TAPE_SUFFIX))) or {}
        new_tape = load(str(Path(after, name + TAPE_SUFFIX))) or {}
        body.append(f"<h2>{html.escape(name)}</h2><ul>")
        body += [f"<li>{html.escape(sentence(change))}</li>" for change in changes]
        body.append("</ul>")
        body.append(strips_html(name, before, after))
        paths = []
        for change in changes:
            if change.get("path") and change["path"] not in paths:
                paths.append(change["path"])
        for path in paths[:12]:
            node = next((c["node"] for c in changes if c.get("path") == path), path)
            body.append(f"<h3>{html.escape(node)}</h3>{track_html(path, old_tape, new_tape)}")
    style = (
        "body{font:14px sans-serif;background:#14161b;color:#dde}h2{margin-top:28px}.row{display:flex;gap:12px;"
        "align-items:center;margin:4px 0}.row b{width:60px}.plot{background:#1d2027}.plot text{fill:#889;"
        "font-size:10px}.strip{display:flex;align-items:center;height:16px}.strip i{width:50px;font-size:11px}"
        ".sw{display:inline-block;width:8px;height:14px}.strips{display:flex;gap:16px;align-items:flex-start}"
        ".strips figure{margin:0}.strips img{max-width:48vw}"
    )
    with Path(target).open("w", encoding="utf-8") as file:
        file.write(
            f"<!doctype html><meta charset='utf-8'><title>Motion</title><style>{style}</style>"
            f"<h1>Motion: {len(changed)} tapes changed</h1>{''.join(body)}"
        )
