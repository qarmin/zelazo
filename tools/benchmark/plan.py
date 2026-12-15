"""The plan a benchmark run prints before it starts and the durations it quotes."""

import os

from frontends import BACKENDS, FRONTENDS

SECONDS_PER_MINUTE = 60
MINUTES_PER_HOUR = 60
SPARE_SECONDS_PER_RUN = 3
MIN_SECONDS_OVERHEAD = 0.8


def clock(seconds: float) -> str:
    minutes = int(seconds // SECONDS_PER_MINUTE)
    return (
        f"{minutes // MINUTES_PER_HOUR} h {minutes % MINUTES_PER_HOUR:02} min"
        if minutes >= MINUTES_PER_HOUR
        else f"{minutes} min {int(seconds % SECONDS_PER_MINUTE):02} s"
    )


def print_backends(backends: list[str], *, real: bool) -> None:
    print("backends:")
    for backend in backends:
        skipped = BACKENDS[backend]["display"] == "real" and not real
        where_it_runs = "your display" if BACKENDS[backend]["display"] == "real" else "private Xvfb"
        print(
            f"  {backend:12} {BACKENDS[backend]['what']} ({where_it_runs})"
            + ("  SKIPPED, no DISPLAY" if skipped else "")
        )


def print_frontends(chosen: list[str], buildable: list[str], pairs: dict, scenario_counts: dict) -> None:
    print("frontends (scenarios | backends it will be measured on):")
    for name in chosen:
        if name in buildable:
            state = f"{scenario_counts[name]:>3} scenarios | {' '.join(pairs[name]) or 'nothing'}"
        else:
            state = "build failed, not run"
        print(f"  {name:8} {FRONTENDS[name].version:10} {state}")


def print_plan(
    *,
    where: str,
    real: bool,
    seconds: float,
    repeat: int,
    backends: list[str],
    chosen: list[str],
    buildable: list[str],
    pairs: dict,
    scenario_counts: dict,
    verified: dict,
    refused: dict,
    total: int,
) -> None:
    per_run = seconds + SPARE_SECONDS_PER_RUN
    print(f"\nPlan: {where}")
    print(
        f"display: {'DISPLAY=' + os.environ['DISPLAY'] if real else 'none (software backends only)'}; "
        f"{seconds:g} s a run, {repeat} repeat(s), a run costs about {per_run:g} s with start and exit"
    )
    print_backends(backends, real=real)
    print_frontends(chosen, buildable, pairs, scenario_counts)
    if verified:
        print("what each pair draws with (checked before the runs):")
        for (name, backend), graphics in verified.items():
            print(f"  {name:8} {backend:12} {graphics}")
    if refused:
        print("left out (checked before the runs, not an error):")
        for (name, backend), reason in refused.items():
            print(f"  {name:8} {backend:12} {reason}")
    print(
        f"total {total} runs, {clock(total * (seconds + MIN_SECONDS_OVERHEAD))} to {clock(total * per_run)} "
        "(less when a scenario times out and is skipped on the repeats)\n",
        flush=True,
    )
