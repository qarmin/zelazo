"""Sends the films of `--film` (tmp/films/<script>/<variant>.mp4) to data_storer as plain videos, listed by script.

The server is $DATA_STORER (host:port), see tools/visual/ds_client.py. Nothing is compared: every run is one upload
of the `films` template, whose page plays the films one by one.
"""

import argparse
import json
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "visual"))
import ds_client

DEFAULT_FILMS = Path("tmp/films")
DEFAULT_PROJECT = "zelazo-films"
STAGING = Path("tmp/films_upload")
VIDEO_SUFFIXES = {".mp4", ".webm"}
TEMPLATE_NAME = "films"
TEMPLATE_VERSION = 1


def find_films(root: Path) -> list[dict[str, str]]:
    """One entry per video in `root/<script>/`: the script is the directory, the variant the file name."""
    films = []
    for script in sorted(path for path in root.iterdir() if path.is_dir()):
        videos = (video for video in sorted(script.iterdir()) if video.suffix.lower() in VIDEO_SUFFIXES)
        films.extend(
            {"script": script.name, "variant": video.stem, "file": f"{script.name}/{video.name}"} for video in videos
        )
    return films


def stage(root: Path, films: list[dict[str, str]], staging: Path) -> None:
    """The directory to send: the videos and the `data_storer.json` that names them."""
    shutil.rmtree(staging, ignore_errors=True)
    for film in films:
        target = staging / film["file"]
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(root / film["file"], target)
    manifest = {"template": {"name": TEMPLATE_NAME, "version": TEMPLATE_VERSION, "films": films}}
    (staging / "data_storer.json").write_text(json.dumps(manifest, indent=2))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--films", type=Path, default=DEFAULT_FILMS, help="where --film wrote its files")
    parser.add_argument("--project", default=DEFAULT_PROJECT)
    parser.add_argument("--server", help="host:port, default $DATA_STORER")
    parser.add_argument("--dry-run", action="store_true", help="prepare the directory to send and stop")
    args = parser.parse_args()
    films = find_films(args.films)
    if not films:
        sys.exit(f"error: no films under {args.films}; make them with `app --film script.toml`")
    stage(args.films, films, STAGING)
    print(f"{len(films)} films prepared in {STAGING}")
    if args.dry_run:
        return
    server = ds_client.resolve_server(args.server)
    answer = ds_client.upload(server, args.project, STAGING)
    print(f"uploaded: http://{server}{answer.get('url', f'/p/{args.project}/')}")


if __name__ == "__main__":
    main()
