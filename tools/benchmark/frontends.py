"""Frontend registry: how to build one and how to run one scenario on one backend, as the common row.

Add a frontend by adding a `Frontend` to FRONTENDS; nothing else changes. A run returns a dict with the metrics it
can give (fps, frames, paint_median_ms, paint_worst_ms, cpu_percent, rss_mib); missing ones stay empty.
"""

import json
import pathlib
from dataclasses import dataclass, field
from typing import NotRequired, TypedDict

BATCH_ROW_FIELDS = 11

ROOT = pathlib.Path(__file__).resolve().parents[2]

# Common scenarios every frontend is asked for; the value is what to pass for each frontend kind.
COMMON = ["idle", "list_1m", "video_4x1080p60", "video_4x2160p30", "editor_5mb"]
SPIKE_ARGS = {
    "idle": ["--scenario", "idle"],
    "list_1m": ["--scenario", "list", "--rows", "1000000"],
    "video_4x1080p60": ["--scenario", "video", "--streams", "4", "--res", "1080", "--fps", "60"],
    "video_4x2160p30": ["--scenario", "video", "--streams", "4", "--res", "2160", "--fps", "30"],
    "editor_5mb": ["--scenario", "editor", "--text-bytes", "5000000"],
}
# The `ui` family: what changes every frame on a page of N widgets of one kind (spot: a counter, full: everything,
# progress: a bar, switch: the page flips), and the cost of each kind of widget; (mode, kind, count).
UI = {
    "ui_spot_100": ("spot", "button", 100),
    "ui_spot_1000": ("spot", "button", 1000),
    "ui_spot_5000": ("spot", "button", 5000),
    "ui_spot_20000": ("spot", "button", 20000),
    "ui_full_1000": ("full", "button", 1000),
    "ui_progress_1000": ("progress", "button", 1000),
    "ui_switch_200": ("switch", "button", 200),
    "cost_label": ("spot", "label", 1000),
    "cost_button": ("spot", "button", 1000),
    "cost_checkbox": ("spot", "checkbox", 1000),
    "cost_textedit": ("spot", "textedit", 1000),
    "cost_slider": ("spot", "slider", 1000),
    "cost_combo": ("spot", "combo", 1000),
    "cost_progress": ("spot", "progress", 1000),
    "cost_switch": ("spot", "switch", 1000),
    # Cards of 8 elements each where only a counter changes: what an immediate mode toolkit pays for every frame
    "card_spot_500": ("spot", "card", 500),
    "card_spot_2000": ("spot", "card", 2000),
    "card_full_500": ("full", "card", 500),
}
for _name, (_mode, _kind, _count) in UI.items():
    SPIKE_ARGS[_name] = ["--scenario", "ui", "--mode", _mode, "--kind", _kind, "--count", str(_count)]
COMMON += list(UI)
ZELAZO_COMMON = {
    "idle": "idle",
    "list_1m": "wheel_million",
    "video_4x1080p60": "video_1080p60",
    "video_4x2160p30": "video_2160p30",
    "editor_5mb": "editor_wheel",
    "ui_spot_1000": "buttons_spot",
    "cost_textedit": "cost_text_input",
    "cost_combo": "cost_dropdown",
}
ZELAZO_EXTRA = [
    "text_wall",
    "animation",
    "chart",
    "big_label",
    "table_wheel",
    "tree_wheel",
    "fade",
    "nested",
    "path_layout_boxes",
    "path_grid",
    "path_opacity_groups",
    "path_gradients",
    "path_scroll_nested",
    "ui_spot_memo_5000",
    "ui_spot_memo_20000",
    "card_spot_memo_2000",
    "ui_popup_5000",
    "two_windows",
    "editor_typing",
]


# Backend ids: how the process is told what to draw with. `display` is where it runs, `env` steers the graphics API,
# `zelazo` is what zelazo is told on top of that (its glow renderer and the level of OpenGL it draws at).
class Backend(TypedDict):
    display: str
    env: dict[str, str]
    arg: str
    what: str
    zelazo: NotRequired[dict[str, str]]


BACKENDS: dict[str, Backend] = {
    "cpu": {"display": "xvfb", "env": {}, "arg": "cpu", "what": "CPU renderer (tiny-skia or the frontend's own)"},
    "lavapipe": {
        "display": "xvfb",
        "env": {"WGPU_BACKEND": "vulkan", "VK_ICD_FILENAMES": "@lvp"},
        "arg": "gpu",
        "what": "Vulkan on llvmpipe/lavapipe (software GPU)",
    },
    "gl-software": {
        "display": "xvfb",
        "env": {"WGPU_BACKEND": "gl", "LIBGL_ALWAYS_SOFTWARE": "1"},
        "arg": "gpu",
        "what": "OpenGL on llvmpipe (software GPU)",
    },
    "vulkan": {"display": "real", "env": {"WGPU_BACKEND": "vulkan"}, "arg": "gpu", "what": "Vulkan on the real GPU"},
    "gl": {"display": "real", "env": {"WGPU_BACKEND": "gl"}, "arg": "gpu", "what": "OpenGL on the real GPU"},
    "glow-es3-software": {
        "display": "xvfb",
        "env": {"LIBGL_ALWAYS_SOFTWARE": "1"},
        "arg": "gpu",
        "zelazo": {"ZELAZO_RENDERER": "glow", "ZELAZO_GL_API": "gles3"},
        "what": "zelazo's glow renderer, OpenGL ES 3.0 on llvmpipe (software GPU)",
    },
    "glow-es2-software": {
        "display": "xvfb",
        "env": {"LIBGL_ALWAYS_SOFTWARE": "1"},
        "arg": "gpu",
        "zelazo": {"ZELAZO_RENDERER": "glow", "ZELAZO_GL_API": "gles2"},
        "what": "zelazo's glow renderer, OpenGL ES 2.0 on llvmpipe (software GPU)",
    },
    "glow-es3": {
        "display": "real",
        "env": {},
        "arg": "gpu",
        "zelazo": {"ZELAZO_RENDERER": "glow", "ZELAZO_GL_API": "gles3"},
        "what": "zelazo's glow renderer, OpenGL ES 3.0 on the real GPU",
    },
    "glow-es2": {
        "display": "real",
        "env": {},
        "arg": "gpu",
        "zelazo": {"ZELAZO_RENDERER": "glow", "ZELAZO_GL_API": "gles2"},
        "what": "zelazo's glow renderer, OpenGL ES 2.0 on the real GPU",
    },
}
# The glow renderer is zelazo's own: no other frontend is asked for these.
ZELAZO_ONLY = tuple(backend for backend, how in BACKENDS.items() if "zelazo" in how)


@dataclass
class Frontend:
    name: str
    version: str
    kind: str  # "zelazo" or "spike"
    directory: pathlib.Path
    package: str
    bin_name: str = ""
    scenarios: list = field(default_factory=lambda: list(COMMON))
    extra_scenarios: list = field(default_factory=list)
    no_backends: tuple = ()  # backends the frontend cannot do at all (no CPU renderer): never asked, not in the results
    features: tuple = ()  # cargo features of a zelazo variant, built into its own target directory

    @property
    def target(self) -> pathlib.Path:
        return self.directory / "target" / ("-".join(self.features) if self.features else "")

    @property
    def binary(self) -> pathlib.Path:
        return self.target / "release" / (self.bin_name or self.package)

    def build_command(self, profile: str = "release") -> list:
        if self.kind == "zelazo":
            variant = ["--features", ",".join(self.features), "--target-dir", str(self.target)] if self.features else []
            return ["cargo", "build", "--profile", profile, "-p", self.package, *variant]
        return ["cargo", "build", "--release", "--manifest-path", str(self.directory / "Cargo.toml")]

    def batch_command(self, scenarios: list, seconds: float) -> list:
        """One process for all the scenarios of a frontend that runs them in sequence (zelazo)."""
        only = [arg for name in scenarios for arg in ("--only", ZELAZO_COMMON.get(name, name))]
        return [str(self.binary), "--seconds", str(seconds), *only, "--csv"]

    def parse_batch(self, stdout: str, scenarios: list) -> dict:
        by_name = {ZELAZO_COMMON.get(name, name): name for name in scenarios}
        rows = {}
        for line in stdout.splitlines():
            parts = line.split(",", 10)
            if len(parts) == BATCH_ROW_FIELDS and parts[0] in by_name:
                rows[by_name[parts[0]]] = {
                    "fps": parts[1],
                    "frames": parts[2],
                    "paint_median_ms": parts[3],
                    "paint_worst_ms": parts[4],
                    "paint_p95_ms": parts[5],
                    "paint_p99_ms": parts[6],
                    "interval_p50_ms": parts[7],
                    "interval_p95_ms": parts[8],
                    "interval_max_ms": parts[9],
                    "graphics": parts[10],
                }
        return rows

    def parse_single(self, stdout: str, scenario: str) -> dict:
        return self.parse_batch(stdout, [scenario]).get(scenario, {})

    def command(self, scenario: str, backend: str, seconds: float, out: pathlib.Path) -> list:
        arg = BACKENDS[backend]["arg"]
        if self.kind == "zelazo":
            return self.batch_command([scenario], seconds)
        seconds = max(seconds * 2, 4.0) if scenario == "ui_switch_200" else seconds
        return [
            str(self.binary),
            *SPIKE_ARGS[scenario],
            "--duration-secs",
            str(seconds),
            "--backend",
            arg,
            "--out",
            str(out),
        ]

    def env(self, backend: str) -> dict:
        if self.kind == "zelazo":
            renderer = "cpu" if backend == "cpu" else "gpu"
            return {"ZELAZO_RENDERER": renderer, "ZELAZO_QUIET": "1", **BACKENDS[backend].get("zelazo", {})}
        if self.name == "egui" and backend in ("gl", "gl-software"):
            return {"SPIKE_EGUI_RENDERER": "glow"}
        return {}

    def parse(self, _stdout: str, out: pathlib.Path, scenario: str) -> dict:
        data = json.loads(out.read_text())
        phases = data.get("phases") or {}
        phase = (
            (phases.get("steady") if scenario == "ui_switch_200" else None)
            or max(phases.values(), key=lambda value: value.get("frames", 0) if value else 0, default=None)
            or {}
        )
        streams = data.get("streams") or []
        if scenario == "ui_switch_200":
            # What the toolkit measures of a frame differs, the interval between frames does not: the median is a
            # normal frame, the worst one includes the frame after a page flip.
            interval_stats = phase.get("frame_interval_ms") or {}
            phase = {
                **phase,
                "frame_cpu_ms": {"p50": interval_stats.get("p50", ""), "max": interval_stats.get("max", "")},
            }
        spacing = phase.get("frame_interval_ms") or {}
        cpu_ms = phase.get("frame_cpu_ms") or {}
        interval = spacing.get("p50")
        return {
            "paint_p95_ms": cpu_ms.get("p95", ""),
            "paint_p99_ms": cpu_ms.get("p99", ""),
            "interval_p50_ms": spacing.get("p50", ""),
            "interval_p95_ms": spacing.get("p95", ""),
            "interval_max_ms": spacing.get("max", ""),
            "threads": data.get("threads", ""),
            "cpu_secs": data.get("process_cpu_secs", ""),
            "fps": rate(data, interval, scenario),
            "frames": data.get("frames_total", ""),
            "paint_median_ms": (phase.get("frame_cpu_ms") or {}).get("p50", ""),
            "paint_worst_ms": (phase.get("frame_cpu_ms") or {}).get("max", ""),
            "cpu_percent": data.get("cpu_percent_of_one_core", ""),
            "rss_mib": data.get("peak_rss_mib", ""),
            "graphics": (data.get("notes") or {}).get("backend", ""),
            "streams": json.dumps(streams) if streams else "",
        }


def rate(data: dict, interval: float | None, scenario: str) -> str:
    """Frames a second: over the whole run for a still screen, else from the median frame interval of the busy phase."""
    if scenario == "idle":
        return f"{data.get('frames_total', 0) / max(data.get('wall_secs', 1), 0.001):.2f}"
    return f"{1000 / interval:.2f}" if interval else ""


def honors(backend: str, graphics: str) -> bool:
    """Whether the API the frontend reports is the one the backend asked for (some ignore WGPU_BACKEND)."""
    text = graphics.lower()
    if not text or backend == "cpu":
        return True
    if backend in ZELAZO_ONLY:
        level = "opengl es 2.0" if "es2" in backend else "opengl es 3.0"
        return f"{level} renderer" in text
    if backend in ("gl", "gl-software"):
        return "gl" in text and "vulkan" not in text and "renderer on" not in text
    return "vulkan" in text


def zelazo_frontend(name: str = "zelazo", features: tuple = ()) -> Frontend:
    return Frontend(
        name,
        "0.1.0",
        "zelazo",
        ROOT,
        "zelazo-example-benchmarks",
        "benchmarks",
        extra_scenarios=ZELAZO_EXTRA,
        features=features,
    )


def spike(name: str, version: str, scenarios: list | None = None, no_backends: tuple = ()) -> Frontend:
    return Frontend(
        name,
        version,
        "spike",
        ROOT / "spikes" / name,
        f"spike-{name}",
        scenarios=scenarios or list(COMMON),
        no_backends=(*no_backends, *ZELAZO_ONLY),
    )


FRONTENDS = {
    frontend.name: frontend
    for frontend in [
        zelazo_frontend(),
        # The same binary with mimalloc as the global allocator: BEST_PRACTICES.md recommends it, this keeps the gain measured
        zelazo_frontend("zelazo-mimalloc", ("mimalloc",)),
        spike("egui", "0.37", no_backends=("cpu",)),
        spike("iced", "0.14"),
        spike("slint", "1.19.1", ["idle", *UI]),
        spike(
            "gpui",
            "gpui-pre 0.3.14",
            ["idle", "list_1m", "video_4x1080p60", "video_4x2160p30", "editor_5mb"],
            ("cpu", "gl", "gl-software"),
        ),
        spike("rune", "git fca5ad7", no_backends=("cpu", "gl", "gl-software")),
    ]
}
