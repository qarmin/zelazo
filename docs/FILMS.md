# Films

A film shows how a screen behaves to someone who will not run the application: an animation, a sequence of states, several designs of one thing side by side. `zelazo-film` (`zelazo::film`, feature `film`) makes it headless and deterministic: a TOML script says what happens and when, every variant of the application is driven through the same steps on the clock of `zelazo_test`, each on its own thread, and the frames go through `ffmpeg` (libx264, yuv420p, CRF 18) into MP4 files. The same script gives the same film on every machine.

Scripts are meant to be written by an agent and only read by people: plain steps at fixed milliseconds, no logic, every mistake reported with the step that has it.

## Running

Every application built on `zelazo_shell::cli::Common` takes:

```sh
app --film script.toml [--film-out DIR]        # every [[film]] as a video file, in tmp/films/<script stem>/ by default
app --film script.toml --film-check            # the script read and every step carried out, no frame drawn: seconds
app --film script.toml --film-frames [--film-at 0,1500,3000]   # PNG pictures of every film, every second by default
```

`just films_upload` sends `tmp/films/<script>/*.mp4` to data_storer (project `zelazo-films`, `DATA_STORER`), whose `films` template lists them by script and variant to play one by one in the browser, for information only: no comparison between commits and no synchronised playback.

`--film-check` after each edit, `--film-frames` to look at chosen moments, the film last. `ffmpeg` must be on `PATH` only for the film.

## The script

```toml
format = 1
fps = 60              # 1..120, 60 by default
size = [1024, 1280]   # the window, as the application sizes it when left out
hold_ms = 2000        # how long the film lasts after the last step, 1000 by default
cursor = true         # draw a pointer (false by default), see below

[[variant]]           # none: one variant, "main"
id = "v1_dim"         # in file names and in [[film]] variants
label = "V1: dimmed for 50 ms"   # above its tile
setup = "dim"         # what the application builds the variant from (its Production::Variant)

[[film]]
file = "all.mp4"      # relative to the output directory
layout = "grid"       # "grid": the variants side by side; "each": one file per variant, all-<id>.mp4
columns = 3           # grid only, 3 by default
crop = "exam-bowl"    # a node key (its rect at 0 ms) or [x, y, width, height] in pixels; the whole window when left out
scale = 2             # each pixel a square this wide (nearest neighbour), 1..4
variants = ["v0", "v1_dim"]      # all when left out

[[step]]
at_ms = 0             # milliseconds from the start, never decreasing; steps at the same moment run in order
action = "caption"
text = "The same point three times"
```

Generic actions, which every application has:

| action | fields | what it does |
| --- | --- | --- |
| `caption` | `text` | the text under the film from now on, `""` hides it; the bar exists when any step has a caption |
| `press` | `target` | a click on the node with that key |
| `type` | `target`, `text` | text typed into the node, after what it holds |
| `replace` | `target`, `text` | the text of the field replaced by `text` |
| `key` | `chord` | a key pressed as written in a menu (`Ctrl+A`, `Enter`, `F5`); the focused node gets it |
| `scroll` | `target`, `dx`, `dy` | a wheel turned over the middle of the node, in pixels |

With `cursor = true` every film shows a pointer: an arrow that glides to the middle of the node of the next `press`, `type`, `replace` or `scroll` during the 300 ms before it, stays there, and a ring that opens for 350 ms where a `press` happened. It is drawn on the frame of the variant before the crop, so `scale` enlarges it too; an application's own actions do not move it, and a target that does not exist yet at that moment is not approached.

Any other `action` is the application's own; an unknown name or field is an error naming the step.

## An application's own actions and variants

What the application already does needs no code: the generic actions drive it as a user would. Code is needed only for what a user cannot do (an event of a service, a device, a clock of the outside world) and for what the application does not have yet (several designs of one screen to choose from). Keep that code in a crate or binary of its own next to the application, on its fake services, so the real binary carries none of it.

An application without a production of its own runs scripts with the generic actions only (`cli::film_plain(build, &request)`). One that wants its own implements `zelazo_film::Production`:

```rust
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum FilmAction {
    Stimulus { point: usize, duration_ms: u64 },
}

impl Production for Films {
    type App = MyApp;
    type Variant = Look;          // from `setup`, any serde type
    type Action = FilmAction;
    type Stage = FakeServices;    // what one variant's actions change besides the application, `()` when nothing

    fn harness(&self, look: Option<&Look>) -> Result<(Harness<MyApp>, FakeServices), String> { ... }
    fn act(&self, harness: &mut Harness<MyApp>, services: &mut FakeServices, action: &FilmAction) -> Result<(), String> { ... }
}
```

and answers `Mode::Film(request) => cli::film(&Films, &request)`. The doc comments of the action enum are what an agent reads to write a script, so they say what each field means and in which unit.

## Limits

- Text and pictures are those of the CPU renderer; a GPU-only effect is not in a film.
- A `crop` by key is where the node lies at 0 ms; a node that moves later is not followed.
- Every variant is a separate application built by the production, so the variants of a film never share state.
- An application that cannot be built again for each variant (a camera, a thread pool) answers `--film` with `cli::FILM_NEEDS_REPLAY`.
