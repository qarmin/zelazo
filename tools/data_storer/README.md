# data_storer

Stores uploaded static content (HTML reports, Storybook builds, screenshots, diffs, any files) per project and serves it in the browser. Runs at `http://data-storer.example:8787`, open to everyone on the LAN, no authentication.

This file is also served by the running server at `/usage` (`curl http://data-storer.example:8787/usage`).

## Upload

One `POST` per upload, multipart form, to `/api/projects/<project>/uploads`. The project is created by its first upload; its name uses `[A-Za-z0-9._-]`, at most 100 characters, not starting with a dot.

```sh
curl -F file=@report.zip http://data-storer.example:8787/api/projects/app-gui/uploads
```

- `file` - a `.zip` (extracted) or a plain file; repeat the field for more files. A plain file keeps the path given in its file name (`-F 'file=@a.png;filename=shots/a.png'`).
- A zip whose only top-level entry is one directory (`zip -r out.zip report/`) is served from inside that directory.
- A directory with `index.html` is served as a website, any other directory as a file listing. Text files (markdown, source code, diffs, logs, files without an extension) open in the browser as plain text instead of downloading.
- Links inside the uploaded content must be relative (`img/a.png`, `./ui/`), because the upload is served under `/p/<project>/<id>/`.
- The default size limit is 500 MB per upload (`--max-upload-mb`).

The response (`201 Created`) describes the stored upload:

```json
{
  "project": "app-gui",
  "id": "20261029-121206-fix-x-develop-21-06-2026",
  "title": "fix-x -> develop (21-06-2026)",
  "summary": "10% diff (2/3 screens)",
  "thumbnail": { "source": "in_upload", "path": "changed/001.png" },
  "created_at": "2026-10-29T12:12:06.342051567Z",
  "size_bytes": 768765,
  "url": "/p/app-gui/20261029-121206-fix-x-develop-21-06-2026/",
  "pruned": []
}
```

Errors return a 4xx status with `{"error": "..."}`; nothing is stored then.

## Describing an upload - `data_storer.json`

Put `data_storer.json` in the root of the upload (next to `index.html`, or inside the single wrapping directory of a zip). Every field is optional, unknown fields are rejected:

```json
{
  "title": "fix-x -> develop (21-06-2026)",
  "summary": "10% diff (2/3 screens)",
  "thumbnail": "changed/001.png",
  "tags": ["app", "egui"],
  "mode": "history"
}
```

| field | meaning |
| --- | --- |
| `template` | generate the page from data instead of an own `index.html` - see Templates below. |
| `title` | shown instead of the upload id, also part of the id; at most 200 characters. Examples: `branch fix-x -> develop (21-06-2026)`, `tag 1.1.1 -> 1.1.2`, `develop @ 3f2a91c`. |
| `summary` | one line visible on the project list and the project page without opening the upload; at most 500 characters. |
| `thumbnail` | path of an image inside the upload (`png`, `jpg`, `jpeg`, `webp`, `gif`, `svg`, `avif`), shown as the upload preview and as the project cover, whole whatever its aspect ratio. A `png`/`jpg`/`webp`/`gif` larger than 800 px is shrunk at upload into a preview fitting 800x800 (lossless WebP); the original file stays in the upload. |
| `tags` | labels like `app`, `egui`, `storybook` (`[a-z0-9._-]`, lowercased, at most 20); the project list shows them on every project and can be filtered by them. As a form field: `-F 'tags=app,egui'`. |
| `mode` | what the project is, set by the sender: `history` (default) - every upload stays, side by side, e.g. screen comparisons; `single` - one instance that every upload replaces, served at the stable address `/p/<project>/`, e.g. a Storybook built from `develop`. The first upload fixes the mode of its project; an upload asking for the other mode is rejected (delete the project to change it), an upload without `mode` takes the project's. |
| `keep` | only for `history`: keep the newest N uploads after storing this one, older ones are deleted. |

The same names also work as form fields of the same request (`-F 'title=...'`) and take precedence over the file. A `thumbnail` form field may also be an image file (`-F thumbnail=@cover.png`) that is stored next to the upload instead of inside it.

## Templates - a page generated from data

Instead of its own `index.html`, an upload can name a template in `data_storer.json`; data_storer then builds the page from the data, so the viewing logic lives in one place for every project. An upload has either its own `index.html` or a template, never both. No `index.html` is stored for a template: the page is rendered from `data_storer.json` every time it is viewed, so any change of the page (layout, viewer, CSS, JS) reaches old uploads without sending them again. What is expensive to compute (the pixel comparison) is computed at upload and stored with a format number; when a new data_storer computes more or differently, an upload with an older format is computed again from its own files the first time it is viewed. `?files` (`/p/<project>/<id>/?files`) still lists the raw files.

Compatibility: a template is chosen by `name` and `version`. A published version only ever gains optional fields - anything that would break existing data becomes a new version next to the old one, which keeps working. Unknown fields are rejected, so typos fail at upload instead of silently doing nothing.

### `films` (version 1)

Videos shown for information, not compared: no synchronised playback, no revisions, no matching between uploads. The page lists the films grouped by script, one player each, and starting one pauses the others.

```json
{"template": {"name": "films", "version": 1, "films": [
  {"script": "button_states", "variant": "v1_dim", "file": "button_states/v1_dim.mp4", "note": "optional"},
  {"script": "spinner", "file": "spinner/spinner.mp4"}
]}}
```

`script` and `file` are required (`file` is an `.mp4` or `.webm` inside the upload), `variant` and `note` optional; an upload naming a file it does not contain is refused. A zelazo repository sends `tmp/films/<script>/*.mp4` with `just films_upload` (`tools/films/upload_films.py`, project `zelazo-films`, `--dry-run` only prepares the directory).

### `image-comparison`, version 1

Pairs of images (screenshots of two versions, renders, plots). data_storer compares every pair at upload and computes the statistics, then serves a page with a one-line summary, a Details section (properties, links, totals) and one toolbar: the difference shown (compensated or raw, see below), the view mode (blink by default - the two versions alternate in place, the clearest view of a difference - side by side, swipe, highlight of changed pixels; onion skin and diff only under View; keys 1-6) with its one setting next to it (blink speed, swipe split or onion opacity), the statuses as toggles with counts (identical ones are off by default), the item tags, a Groups menu with checkboxes, a name filter and the pager. View also holds the image size, images per page (10 by default, only the images on the page are downloaded), the order, "region boxes" (outlines around the changed regions in highlight and diff only, off by default) and "advanced stats" - by default a card shows only how much of the image changed. In the single-image modes the cards sit two or three in a row.

```json
{
  "template": {
    "name": "image-comparison",
    "version": 1,
    "before_label": "1.1.1",
    "after_label": "1.1.2",
    "tolerance": 8,
    "default_view": "compensated",
    "properties": [{ "name": "commit", "value": "3f2a91c", "href": "https://gitlab.example/<group>/<repo>/-/commit/3f2a91c" }],
    "links": [{ "label": "raw report", "href": "report.md" }],
    "items": [
      { "name": "settings__network__dark", "group": "settings", "before": "before/network.png", "after": "after/network.png" },
      { "name": "exam__report__dark", "group": "exam", "after": "after/report.png" },
      { "name": "home__legacy", "before": "before/legacy.png", "tags": ["unstable"], "note": "differs between two renders" }
    ]
  }
}
```

| field | meaning |
| --- | --- |
| `before_label`, `after_label` | names of the two sides, e.g. versions, branches or commits. |
| `tolerance` | optional, default 8: a pixel differs when one of its channels differs by more than this (0-255). |
| `comparison` | optional, default `versions`: what the two sides are. `versions` - two revisions of one thing (branches, tags, commits of one app): statuses changed, resized, added (only `after`), removed (only `before`), with `before -> after` wording. `peers` - two implementations of the same thing compared against each other (the same screens rendered by egui and by Svelte), where nothing is added or removed: statuses `different` (changed or resized), `only in <before_label>` and `only in <after_label>`, the sides named by their labels (`svelte vs egui`) without an order. Only the words change; filters, statistics and the stored results are the same. |
| `default_view` | optional, default `compensated`: the difference the page opens with, `compensated` or `raw`; the toolbar switches. `raw` suits two revisions of one renderer (every pixel matters), `compensated` two renderers of the same thing (e.g. a port against its original), where fonts and antialiasing never match exactly. |
| `properties` | optional `name`/`value` pairs in the page's Details (commit, renderer, machine, ...); an optional `href` makes the value a link, e.g. the commit in GitLab. |
| `links` | optional `label`/`href` links, http(s) or a path inside the upload. |
| `items[].name` | unique name of the image. |
| `items[].before`, `items[].after` | paths of `png`/`jpg`/`jpeg`/`webp`/`gif` files inside the upload; only `after` = added, only `before` = removed, neither = failed (needs `error`). |
| `items[].group` | optional group, summarized in a table and searchable. |
| `items[].tags` | optional tags (`[A-Za-z0-9_-]`), each one becomes a filter, e.g. `unstable`, `failed`. |
| `items[].filters` | optional `key: value` pairs (same rules as `filters` in `screens.json`); the toolbar gets one select per key. |
| `items[].note` | optional text shown with the image. |
| `items[].changes` | optional list of sentences (up to 200) saying what changed in the item besides its pixels, shown as a list with the image. A comparison of two snapshots fills it from their elements files (see "Elements of a screen"). |
| `items[].motion` | optional list of sentences (up to 200) saying how the item's animations changed, shown under "Motion" with the image; the toolbar's `motion changed` chip shows these items whatever their pixels. A comparison of two snapshots fills it from their tapes (see "Animation tapes of a screen"). |
| `items[].error` | optional error, e.g. why the image could not be produced; an item with only `error` (no images) is shown as `failed`, otherwise it is also tagged `failed`. |
| `items[].links` | optional `label`/`href` links of the item, e.g. its log. |

Two differences are computed for every pair. The raw one counts every pixel over the tolerance. The compensated one leaves out a changed pixel whose color, channel by channel, lies within the range of the other image's pixels around it (3x3, widened by the tolerance) - both ways - which removes antialiasing, glyphs rendered a little bolder, sub-pixel shifts and lines 1px thicker, but keeps a changed flat color, a missing or moved line and anything larger; groups of fewer than 4 changed pixels left over are dropped as noise. The compensated view shows its own shares, counts, order, regions and highlight mask; a pair the compensation clears completely is `similar` there (off by default, like `identical`), and `changed` in the raw view.

Computed for every pair: status (identical, changed, resized, added, removed - in `peers`: identical, different, only in one side), share and number of differing pixels, largest and mean channel difference of the changed pixels, mean error over the whole image, bounding box of all changes and its share of the image, and the separate regions of change. The page also shows the totals, the largest and mean change, the image with the biggest change and the counts per group. Without `title`, `summary` and `thumbnail` the upload gets `<before> -> <after>`, a summary like `2 changed (max 2.00%), 1 added, 0 removed of 150 images` and the most changed image as its thumbnail; in `peers` `<before> vs <after>` and `18 different (max 8.90%), 18 only in egui of 150 images`.

## Snapshots and comparisons

The original way to compare (two sides in one upload, below) still works. The newer way sends **snapshots** - the screens of one revision - and data_storer compares them: a snapshot is stored once and compared with any other, so sending a revision again is never needed to compare it with something new. A comparison page is the `image-comparison` page below, generated from two snapshots.

One request still: a zip with a `data_storer.json` of `"version": 2` and a directory per snapshot, whose images (`png`, `jpg`, `jpeg`, `webp`, `gif`) are the screens.

```json
{
  "version": 2,
  "snapshots": [
    { "dir": "v1.1.1", "rev": "abc123", "tag": "v1.1.1", "implementation": "egui", "author": "alice", "source": "ci",
      "rev_date": "2026-11-01T10:00:00+01:00", "properties": { "scale": "1" } },
    { "dir": "v1.1.2", "rev": "def456", "tag": "v1.1.2" }
  ],
  "comparisons": [ { "before": "v1.1.1", "after": "v1.1.2" } ],
  "auto_compare": true,
  "keep": 20
}
```

| field of a snapshot | |
| --- | --- |
| `dir` | the directory of the upload with its images (`.` for the root). The path of an image without its extension is its **screen name**: `home/main.png` is `home/main`, shown in the group `home`. Two snapshots are matched by screen name; a name on one side only is added or removed (`only in <side>` for peers). |
| `rev` | the revision, normally the commit hash; with `implementation` it is the **key** of the snapshot: sending the same key again replaces the snapshot (its comparisons are computed again, favourites kept). Without `rev` the server names it `manual-<date>` and marks it "no commit". |
| `implementation` | which implementation of the screens it is (`egui`, `svelte`); default: one common one. |
| `tag` | a release name. A tag is unique in a project and implementation: sending a tag that is on another snapshot **moves** it (the response lists `moved_tags`), the old snapshot stays as a plain commit. |
| `branch` | informative only (a branch moves, so it never identifies a snapshot). |
| `author`, `source` (`ci`, `manual`, `agent`) | declared by the sender and not verified (there is no authentication); shown and filterable. |
| `rev_date` | RFC 3339 date of the commit; orders the snapshots. Without it the moment of upload, and the order in the manifest breaks ties. |
| `modes` | free-form `key: value` pairs that are part of the snapshot's identity: the same `rev` sent with `{"theme": "dark"}` and with `{"theme": "light"}` gives two snapshots (ids get a `--theme-dark` suffix), each pairs, moves tags and is pruned only among snapshots with the same modes. They are also listed in `properties`. Without `modes` nothing changes. |
| `properties` | any `key: value` (system, renderer, scale, theme, merge request); shown on the comparison, filterable by `key` or `key:value`. A comparison warns when a key the two sides share has different values. |

An optional `screens.json` inside a snapshot's directory describes screens: `{"home/main": {"tags": ["unstable"], "note": "...", "error": "...", "links": [["log", "https://..."]]}}` - `filters` is `{"theme": "dark"}`: any `key: value` pairs (at most 10, `[A-Za-z0-9._-]`), and the comparison page shows one select ("all" or a value) per key present, combined with the other filters and remembered by the browser. Dark and light (or green, neon, a scale, a language) of one screen are therefore sent as separate screens of the **same** snapshot, e.g. `home/main--dark.png` and `home/main--light.png` with `filters.theme`; the sender defines the keys, the server knows none, so the first look can be a single theme and the others are one select away. Use `modes` only for what really makes another snapshot - `error` marks a screen that could not be rendered (it may have no image).

**Elements of a screen.** Next to an image a snapshot may carry a description of what the screen is made of, in a file with the image's name and `.elements.json` instead of its extension (`home/main.png` and `home/main.elements.json`); any toolkit with an accessibility or widget tree can write it:

```json
{ "format": 1, "elements": [
  { "id": "save", "kind": "button", "text": "Save", "rect": [10, 20, 100, 40], "attrs": { "disabled": "true", "fill": "#5a94ff" } }
] }
```

`id` is unique in the file and stable between revisions (elements are matched by it); `kind`, `text`, `rect` (x, y, width, height in pixels of the image) and `attrs` (any `name: text`, e.g. state and colors) are optional; unknown fields are refused. When both snapshots of a comparison describe a screen, its card lists what changed in words, whether or not a pixel changed: `button "Save" (save) moved by (+2, 0) px`, `8 elements moved by (0, +40) px: ...`, `title changed text: "Settings" -> "Options"`, `label "Old" (old) disappeared`, `save changed disabled: "true" -> none` (at most 30 sentences a screen). An elements file is not a screen and costs nothing when the other side has none; a file that does not parse is reported in the card instead of failing the comparison. The sentences are computed when the comparison is created.

**Animation tapes of a screen.** A picture shows one moment; a tape shows what the moving parts of a screen do over time, so a transition that got longer, eased otherwise, ends elsewhere or no longer runs is found even when the screenshot is the same. A tape sits next to the image with the image's name and `.tape.json` (what the screen does by itself, `home/main.tape.json`) or `.<name>.tape.json` (after an input, `home/main.switch.tape.json`; it belongs to the longest screen name the file starts with):

```json
{ "format": 2, "at_ms": [0, 16, 32], "animating": [true, true, false], "tracks": [
  { "path": "root/toggle", "node": "switch (toggle)",
    "rest": { "drawn": [10, 20, 40, 20], "fill": "#202020" },
    "looks": [ { "drawn": [10, 20, 40, 20], "fill": "#404040" }, { "drawn": [10, 20, 40, 20], "fill": "#606060" }, null ] }
] }
```

`at_ms` are the moments (milliseconds of the application's clock after the input, the same in both snapshots for a comparison), `animating` (optional) whether something still wanted frames after each; a track is one element that changed: `path` pairs it between snapshots, `node` is how it is named in sentences, `rest` its look before the input and `looks` one per moment (`null` where it is not drawn). A look has `drawn` (`[x, y, width, height]` around what it draws, pixels), the colors `fill`, `border`, `ink` (`#rrggbb` or `#rrggbbaa`) and since format 2 `turn` (degrees a spinning line is turned by, so a spinner whose box stays the same still shows), each optional; unknown fields are refused, format 1 is still read. When both snapshots carry a tape of a screen, its card lists under "Motion" what changed beyond half a pixel, half a degree and 2 levels of a color channel, the tape named in front: `after switch: the screen settles at 176 ms instead of 112 ms`, `after switch: label "Note" (note) moves 16-176 ms instead of 16-112 ms`, `by itself: spinner (busy) no longer animates (it moved 0-992 ms)`, `after open: menu (menu) ends with y 40 px instead of 48 px`, `after open: menu (menu) y at 48 ms is 30 px instead of 38.4 px` (same start, end and timing, another curve: the moment it strays furthest), `after open: item (a) and 4 more nodes starts with fill #ffffff80 instead of #ffffff`; a tape only one side has is `no tape any more` or `a new tape`, at most 30 sentences a screen. Under the sentences the card plots every channel that differs (a position or size in pixels, the turn in degrees, a color's alpha or, with equal alphas, its brightness) for both sides on one time axis, before dashed grey and after blue, at most 8 plots a screen; in the generated comparison they are `items[].motion_curves` (`{title, at_ms, before, after}`, one value or `null` a side per moment, optional). zelazo's screen sweep writes these tapes (`zelazo_test::Tape`); any toolkit that can tell where an element is drawn frame by frame can.

**Which comparisons are made** (unless `comparisons` lists them, or `"auto_compare": false`): two snapshots in one upload are compared with each other; one snapshot is compared with the previous one of its kind - the newest older snapshot of the same implementation, a tag with the previous tag and a commit with the previous commit (on the same branch if it names one); more than two make none by themselves. The comparison is computed when it is created and stored; its address is `/p/<project>/compare/<before>..<after>/`.

**The kind of a comparison follows from the data**: the same implementation and another `rev` are `versions` (changed, added, removed; the older snapshot is the "before" side), another implementation are `peers` (different, only in one side; the sides in alphabetical order of the implementation, a warning when the revision differs too). Versions open in the raw view, peers in the compensated one.

`keep` limits the snapshots **without a tag** per implementation after an upload; tagged snapshots are never pruned automatically. `mode` must be `history`.

The project page opens with the comparisons as tiles (favourites first), each with a picture of the screen that changed most, its counts, a star and delete. Below, in a folded section, the snapshots are listed in **Releases** (with a tag) and **Commits**, with filters (author, source, implementation, branch, screens, one select per property key present in the snapshots (`?prop.theme=dark`), property, text) and `group_by` a property; select two and **Compare**; and deleting a snapshot deletes the comparisons that use it (the page lists them first).

An upload of the original format (the `image-comparison` template below) into a `history` project is converted at once into two snapshots (`before` and `after` labels as their `rev`, a version-like label also as `tag`) and their comparison; the stored uploads of the original format were migrated at server start into snapshots (a hard-link backup of the project is in `<data-dir>/.backup/<time>/`), and their old addresses redirect to the comparison. `single` projects are never touched.

## Viewing

| URL | what |
| --- | --- |
| `/` | all projects, newest upload first |
| `/p/<project>` | the project: a `history` project lists its uploads (50 per page, `?page=2`), a `single` project redirects to its content |
| `/p/<project>/` | the content of a `single` project, a stable address (also every path below it, `/p/<project>/ui/`) |
| `/p/<project>/<id>/` | the content of one upload |
| `/p/<project>/latest/` | the newest upload of a project |
| `/p/<project>/compare/<before>..<after>/` | a comparison of two snapshots |
| `/p/<project>/snapshot/<id>/?files` | the files of a snapshot |
| `/projects/<project>` | the project page: snapshots (Releases, Commits, filters), comparisons, uploads of the original format, with deleting |

## API

| method and path | what |
| --- | --- |
| `POST /api/projects/<project>/uploads` | upload (above) |
| `GET /api/projects` | projects with their newest upload and cover |
| `GET /api/projects/<project>/uploads` | uploads of a project, newest first |
| `GET /api/projects/<project>/uploads/<id or latest>/thumbnail` | the upload thumbnail |
| `DELETE /api/projects/<project>/uploads/<id>` | delete an upload |
| `GET /api/projects/<project>/snapshots` | snapshots, newest first; filters `rev`, `implementation`, `tag` (a name, `any` or `none`), `branch`, `author`, `source`, `min_screens`, `property=key:value`, `prop.<key>=<value>` (any number, all must match; an empty value means "has the key"), `q` (text); `group_by=<key>` answers `{value: [snapshots]}` instead of a list. `?rev=<hash>&implementation=default` is how a tool asks whether a snapshot is already here |
| `DELETE /api/projects/<project>/snapshots/<id>` | delete a snapshot and the comparisons that use it (`deleted_comparisons`) |
| `GET /api/projects/<project>/comparisons` | comparisons, newest first, with `headline` (counts and `max_percent`) and `thumbnail` (a picture below the comparison's address; comparisons made before it have none until computed again) |
| `POST /api/projects/<project>/comparisons` | `{"before": "<id>", "after": "<id>"}` compares two stored snapshots (the older one becomes the "before" side); answers the comparison with its `url` |
| `DELETE /api/projects/<project>/comparisons/<id>` | delete a comparison, the snapshots stay |
| `PUT /api/projects/<project>/comparisons/<id>/favourite` | `{"favourite": true}` |
| `DELETE /api/projects/<project>` | delete a project with all its uploads, snapshots and comparisons |
| `GET /api/version` | `version`, `commit` and `commit_date` the running server was built from, `dirty` when the tree had uncommitted changes - `curl <host>/api/version` tells whether a server runs the latest commit (also `data_storer --version`) |
| `GET /usage` | this file |

## Using data_storer from a repository

Every repository publishes to data_storer with the same commands, so a person (or an agent) who knows one repository knows them all. The rules below are the contract; the comparison tool itself lives in each repository (`tools/visual/compare_visuals.py` or similar) and only has to keep the CLI described here.

### Variables

At the top of the justfile that holds the recipes:

```just
base_branch := "develop"
```

`DATA_STORER` (`host:port`) is the same variable in every repository - one `export DATA_STORER=127.0.0.1:8787` points all of them at one server. The comparison tool reads it itself; without it, it tries `127.0.0.1:8787` and then the docker gateway (inside a container `localhost` is the container), and prints which one answered. No address is kept in a repository. The project name is `data_storer.project` in the tool's config (`--project` overrides it).

### Project names

`<repo>-<app>-<kind>`, lowercase with `-`: `app-egui-screens`, `kit-egui-screens`, `suite-capture-screens`, `suite-viewer-screens`, `suite-storybook`. `<kind>` is `screens` for an `image-comparison`, `storybook` for a Storybook build, `report` for any other page. Uploads that only test the pipeline go to `<project>-test`.

### Recipes

Snake case, in a `[group('data_storer')]`, each one prints where the result is (a local path or the uploaded URL):

| recipe | what it does |
| --- | --- |
| `compare_screens ref ref2="" *args` | renders the screens of `ref` (branch, tag or commit) and of `ref2` (default: the working tree), compares them, writes the report to `tmp/visual/compare/<run>/`; uploads nothing |
| `compare_screens_upload ref=base_branch ref2="" *args` | the same, then sends the snapshots data_storer does not have yet and prints the address of the comparison - one command from two revisions to a page on data_storer; `just screens` (an alias) is the everyday "how does my work look against develop" |
| `compare_screens_release tag *args` | the previous release tag against `tag`, uploaded; what the CI job of a release tag runs |
| `compare_screens_send run *args` | sends an existing report again, e.g. one made while the server was down |
| `compare_screens_test project="<project>-test" *args` | fake screens (identical, changed, added, removed, failed) without building anything, to check the tool and a server |
| `compare_screens_clean` | deletes the exported revisions, their builds and the cached screenshots; reports stay |
| `storybook_upload` | builds the Storybook and uploads it with `"mode": "single"`, so it is one current instance at `/p/<project>/`; it replaces any other publication of the same Storybook (one place, not two) |

The everyday case is one short command with no arguments - the working tree (uncommitted changes included) against the development branch, uploaded, the URL printed:

```just
base_branch := "develop"

alias screens := compare_screens_upload
```

```sh
just screens                          # develop -> working tree
just screens develop my_branch        # develop -> my_branch
just screens 1.10.3 1.10.4            # two tags
```

The first revision is always the "before" side, the second the "after" side.

Recipes that take a `ref` start with `-GIT_TERMINAL_PROMPT=0 timeout 30 git fetch --quiet --tags origin`, so branches and tags behind `origin` resolve without a manual fetch.

### When to run it

Before merging an update of anything the UI is drawn or built with - the toolkit (egui/eframe, Svelte, Slint, Qt, ...), a component library, fonts, the build tooling, the renderer - or a refactor of shared UI code with no intended visual change, run `just screens` (or the merge request job) and go through the report: every changed screen must be an intended change. Put the link in the merge request. A release tag gets its report from CI (`compare_screens_release`) without asking.

### Compensated or raw difference

- On the page: the toolbar's first switch, **Compensated** / **Raw**. Compensated hides antialiasing, bolder glyphs, sub-pixel shifts and lines 1px thicker; a screen with only such changes is `similar` (turn the `similar` toggle on to see it). Raw counts every pixel over the tolerance.
- The page opens in `default_view` of the upload: compensated unless the sender sets `"default_view": "raw"` in the `image-comparison` template.
- Which one: two revisions of the same app and renderer (`just screens` of one app) - `raw`, every pixel is a real change; two renderers of the same screens (a port against its original, egui against Svelte) - leave the default.
- In a repository it is a setting of the upload's project, e.g. `default_view = "raw"` in the `[[projects]]` entry of the comparison tool's config (e.g. `tools/visual/<app>.toml`).

### Several apps in one repository

- The recipes live in the justfile next to the app's tooling (e.g. `eye-expert/justfile`), not in copies in the root justfile.
- A justfile serving one app uses the names above as they are. A justfile serving several apps prefixes them with the app: `capture_compare_screens`, `viewer_compare_screens_upload`, each with its own `<app>_screens_project` and config.
- The root justfile reaches a sub-justfile through one delegating recipe (`ee *args: cd eye-expert && just {{args}}`), so from the root it is `just ee capture_compare_screens_upload develop`.
- The short alias gets the same prefix (`alias capture_screens := capture_compare_screens_upload`); the root justfile may forward the most used one directly (`capture_screens *args: cd eye-expert && just capture_screens {{args}}`), so `just capture_screens` works from the root too.

### The comparison tool

Same CLI in every repository:

```
compare_visuals.py CONFIG REF [REF2]            REF2 defaults to the working tree
compare_visuals.py CONFIG --previous-version TAG
compare_visuals.py CONFIG --dirs A B            two existing screenshot directories
compare_visuals.py CONFIG --report RUN          an existing report (with --upload)
compare_visuals.py CONFIG --clean
  --upload [HOST:PORT]  publish to data_storer ($DATA_STORER, else 127.0.0.1:8787, else the docker gateway)
  --project NAME   the project (default: data_storer.project of the config)
  --implementation NAME      the implementation these screens are of
  --implementations A B      with --dirs: one per directory (an original and its port), compared as peers
  --rev TEXT       with --implementations: the revision both are of
  --peer NAME      also compare with the screens of this implementation at the same revision, if it has them
  --force          render and send the sides data_storer already has
  --json           print a last line of JSON: url, comparison and the counts of the headline
  --out DIR        default: <repo>/tmp/visual, or $VISUAL_OUT
```

The tool describes each revision as a snapshot (`rev` the commit, `tag` and `branch` from git, `author` from `GITHUB_ACTOR`/`GITLAB_USER_LOGIN`/`CI_COMMIT_AUTHOR` or `git config user.name`, `source` `ci` when `CI` is set, a working tree with changes `<hash>-dirty-<hash of the changes>`), asks data_storer which of them it already has, renders and sends only the others in one request (a snapshot of the other side that is already there is not rendered again) and has the two compared. data_storer generates the page, so the tool writes no `index.html`, CSS or JS of its own. A tool of another repository may still send the original format (below); it keeps working. Unstable or failed screens go in as `tags` and `error`, the commits and build details as `properties`. Comparing two implementations of the same screens (egui against Svelte) instead of two revisions sends `"comparison": "peers"`, so the page says different / only in <side> instead of changed / added / removed.

### CI

- A release tag runs `just compare_screens_release "$CI_COMMIT_TAG"`, a merge request may offer a manual `just compare_screens_upload "$CI_MERGE_REQUEST_DIFF_BASE_SHA" "$CI_COMMIT_SHA"`. The job calls the recipe instead of repeating the tool's command line, so the command exists in one place.
- Job names in kebab case after the recipe: `compare-screens-release`, `compare-screens-mr`, `storybook-upload`; with several apps prefixed the same way (`capture-compare-screens-release`).
- Keep the report as a job artifact only when the upload failed - otherwise data_storer has it.

### Uploading without a tool

Any directory, without a temporary file:

```sh
(cd report && zip -qr - .) | curl -fsS -F "file=@-;filename=upload.zip" "http://$DATA_STORER/api/projects/<project>/uploads"
```

## Examples

GitLab CI job publishing a Storybook from `develop` as a `single` project at `/p/suite-storybook/`, replacing the previous one (in a repository with a justfile this is the body of `storybook_upload`):

```yaml
storybook-publish:
  needs: [storybook]
  rules:
    - if: '$CI_COMMIT_BRANCH == "develop"'
  script:
    - |
      python3 -c 'import json, os; e = os.environ; print(json.dumps({
          "title": "develop @ " + e["CI_COMMIT_SHORT_SHA"],
          "summary": e["CI_COMMIT_TITLE"],
          "mode": "single",
      }))' > storybook/data_storer.json
    - cd storybook && zip -qr ../storybook.zip . && cd ..
    - curl -fsS -F file=@storybook.zip http://data-storer.example:8787/api/projects/suite-storybook/uploads
```

A local report with a generated description:

```sh
cd tmp/visual/compare/<run>
printf '{"title": "%s", "summary": "%s", "thumbnail": "%s"}' "fix-x -> develop" "3 changed screens" "changed/001.png" > data_storer.json
zip -qr /tmp/report.zip . && curl -fsS -F file=@/tmp/report.zip http://data-storer.example:8787/api/projects/app-gui/uploads
```
