# data_storer

A small axum server that stores uploaded static content per project and serves it in the browser - HTML reports (visual comparison of an application), Storybook builds (a component suite), screenshots, diffs, any files. The user-facing description (upload format, `data_storer.json`, URLs, API, CI examples) is in `README.md`, which the server also serves at `/usage` - keep it in sync with every behaviour change.

## Decisions

- No authentication, ever - uploading, deleting and browsing stay open on the LAN. Do not add it and do not suggest it.
- Generic only: no per-project special cases or fixes. A project that needs something to be browsable (e.g. an `index.html`) adds it on its side.
- The sender sets the project's `mode`: `history` (default, uploads side by side, e.g. screen comparisons; `keep` may limit them) or `single` (one instance replaced by every upload, served at the stable `/p/<project>/`, e.g. Storybook from `develop`). The first upload fixes it in `project.json`, the server rejects an upload asking for the other mode.
- `/p/<project>` is the project for both modes (list of a `history` one, content of a `single` one); below it a segment that is an upload id or `latest` names an upload, anything else is a path inside a `single` project's upload. `/projects/<project>` is always the list with deleting.
- Everything describing an upload travels in the single upload request - `data_storer.json` inside the upload, form fields of the same request override it. No separate metadata endpoints.
- Templates (`template` in `data_storer.json`) generate the page of an upload from data, so shared viewing logic (image comparison first) lives here instead of in each project. A published template (name, version) only gains optional fields; a breaking change is a new version and the old one stays supported forever. Pages are rendered at view time from the stored input, never stored as `index.html`; expensive work (pixel comparison) runs once at upload and is stored in `template_results.json` next to `meta.json` with a format number - bump `RESULTS_FORMAT` when the computed results change, and older ones are recomputed from the upload's files on their next view.
- **Snapshots and comparisons** (manifest `"version": 2`, see README "Snapshots and comparisons"): the images of one revision are a snapshot, keyed by `(implementation, rev)`, replaced when sent again; a tag is a unique pointer that moves; `author`, `source` and `properties` are declared by the sender and never verified. A comparison is two snapshots run through the `image-comparison` engine: its directory holds a generated `data_storer.json` template and symlinks `before/` and `after/` to the snapshots' files, so the engine, the page and the serving code are the ones of the original format. Kind (`versions` or `peers`) and the sides' order follow from the data (date of the revision; alphabetical implementation for peers); screens are matched by name only - no aliases, no manual pairing. The UI deletes and favourites, it does not upload, retag or swap sides. `keep` never prunes tagged snapshots. An upload of the original format into a `history` project is converted into snapshots at once (`legacy.rs`), stored ones were migrated at start (`migrate.rs`, with a hard-link backup in `.backup/`); `single` projects are never converted.
- Uploaded content is served under `/p/<project>/<id>/`, so it must use relative links; `latest` as the id resolves to the newest upload.

- `README.md` also defines how other repositories publish here (section "Using data_storer from a repository": `DATA_STORER`, project names, the `compare_screens*` / `storybook_upload` recipes, the comparison tool's CLI, CI) - the same commands in every repository, so change it deliberately.

## Layout

| file | what |
| --- | --- |
| `src/app.rs` | router, `AppState` |
| `src/snapshot.rs` | `SnapshotSpec` (manifest) and `SnapshotMeta`, the id of a snapshot from `(implementation, rev)` |
| `src/elements.rs` | `<screen>.elements.json` of a snapshot (ids, kinds, texts, rects, attrs) and the sentences saying what changed between two of them (`items[].changes` of the generated comparison) |
| `src/tapes.rs` | `<screen>[.<name>].tape.json` of a snapshot (what the moving elements look like at moments of the clock) and the sentences saying how an animation changed between two of them (`items[].motion` of the generated comparison); `src/tapes/curves.rs` the numbers behind them for plots (`items[].motion_curves`, drawn by `src/templates/curves.rs`) |
| `src/screens.rs` | the screens of a snapshot (images by name without extension, `screens.json` with tags, note, error, links and `filters`, which become selects of the comparison page) |
| `src/ingest.rs` | storing snapshots: replacing, moving tags, the comparisons an upload brings (explicit, pair, previous of its kind), `keep` |
| `src/comparison.rs` | `ComparisonMeta`, kind and order of the sides, creating a comparison (symlinks + generated template) |
| `src/snapshot_store.rs` | reading and deleting snapshots and comparisons, favourites |
| `src/legacy.rs`, `src/migrate.rs` | the original format as two snapshots; moving stored uploads of it at start |
| `src/snapshot_pages.rs` | the snapshot and comparison part of the project page (tabs, filters, rows) |
| `src/upload.rs` | multipart upload: zip extraction, single-directory hoisting, `data_storer.json` manifest, thumbnail, `mode` and `keep` |
| `src/storage.rs` | on-disk storage: staging, commit (atomic rename), listing, `latest`, prune; `Description` / `Thumbnail` / `UploadMeta` |
| `src/files.rs` | resolving `/p/...` by the project's mode, serving upload content (`ServeDir`), directory redirects keeping the prefix, directory listings, plain-text content types, thumbnails |
| `src/pages.rs` | HTML pages (maud): project grid, project page, directory listing; CSS and JS in `src/assets/` |
| `src/api.rs` | JSON list/delete endpoints, `/usage` |
| `src/manifest.rs` | `data_storer.json` parsing |
| `src/templates/mod.rs` | `Template` (versioned dispatch on `name` + `version`), preparing at upload, rendering at view time |
| `src/templates/image_comparison.rs` | `image-comparison` v1: validation, parallel pixel comparison, statistics, page; viewer in `src/assets/comparison.{css,js}` |
| `src/templates/films.rs` | `films` v1: plain videos grouped by script, nothing computed or compared; `tests/api_films.rs` |
| `src/thumbnail.rs` | shrinking a large raster thumbnail into `thumbnail.webp` (fits 800x800) |
| `src/extract.rs` | zip extraction with the size limit (zip bomb safe) |
| `src/names.rs` | project/upload name validation, slugs, safe relative paths |
| `tests/api.rs` | integration tests through the router (no network) |

## On disk

```
<data-dir>/
  .staging/                 uploads being received, wiped on start
  <project>/project.json    the project's mode, written by its first upload
  <project>/snapshots/<id>/   snapshot.json, screens.json (optional), files/   - snapshots of a `history` project
  <project>/comparisons/<id>/ comparison.json, template_results.json, files/{data_storer.json, before -> snapshot, after -> snapshot}
  .backup/<time>/<project>/   hard-link copy made before a migration
  <project>/<id>/
    meta.json               UploadMeta: title, summary, thumbnail, created_at, size_bytes
    template_results.json   computed results of the template, if the upload uses one
    thumbnail.<ext>         a thumbnail sent as a form file, or thumbnail.webp - the shrunk preview of any large one
    files/                  the served content
```

An upload is received into `.staging/`, then renamed into `<project>/<id>/` in one step, so a half-written upload is never visible. The id is `YYYYMMDD-HHMMSS[-<title slug>][-N]`.

## Commands

- `just run` - local server on `127.0.0.1:8787`, data in `./data`, opened in the browser a second after the build; `just demo` - the same with sample projects in a temporary dir; `just open [project] [host]` - opens the page with xdg-open, the local server by default.
- `just test`, `just fix` (nightly fmt + clippy --fix), `just upgrade` (cargo upgrade -i + cargo update), `just doctor` / `just setup` (check / install the tools the recipes need).
- `just test_upload <project> <host>` - uploads a generated sample.
- `just install [ip]` - installs data_storer as the `data_storer` systemd service (`data_storer.service`, binary and data in `/home/<user>/data_storer`), on this machine by default or over ssh, e.g. `just install data-storer.example` (cargo-zigbuild, glibc 2.28); `just status [ip]`, `just logs [ip]`.

## Checking pages in a browser

Headless Chromium (`/opt/ms-playwright/chromium-*/chrome-linux64/chrome --headless --screenshot`) never finishes a screenshot of a page with `loading="lazy"` images - strip the attribute in a copy of the page when taking screenshots. It is not a problem in a normal browser.

## Adding a template

A new module in `src/templates/` with a `SpecV1` (serde, `deny_unknown_fields`), `prepare` (validate, compute, defaults for title/summary/thumbnail) and `render`; a variant in `Template` and its `(name, version)` arm in `Template::deserialize`; a section in `README.md`. A new version of an existing template is another variant - never change a published spec incompatibly. `tools/demo_comparison.py` feeds `just demo` with a sample comparison.
