# Change 378 Implementation Plan — Tests of the app without a window

Change request: read the last `Fuzz` and `Coverage` runs, then make the
coverage of the `glyph` crate higher and its measuring faster.

Roadmap row: [roadmap.md](../../roadmap.md#change-requests). Builds on
[testing.md](../../architecture/testing.md#coverage),
[concurrency.md](../../architecture/concurrency.md),
[code-map.md](../../architecture/code-map.md) and change
[298](298-pipeline-tools.md), which left coverage gaps to follow-up
changes.

## What the runs say

Both ran on `e5c6e94` (0.13.131) on 2026-12-31.

**Fuzz** ([53021813467](https://github.com/isemenkov/glyph/actions/runs/53021813467)):
no crash in any of the 9 targets, 20 minutes each on 8 CPUs, 3 h 17 min,
0.10 EUR. Eight targets found little new in their last five
minutes. `syntax_edits` still did: 28397 edges at 15 minutes, 29282 at
the end, at about 45 runs a second per job.

**Coverage** ([53021829269](https://github.com/isemenkov/glyph/actions/runs/53021829269)):
5593 tests pass, 92.2 % of all lines. `glyph` is last with 76.1 %, 7986
lines not run; every other crate has 94.9 % or more. Where they are:

| Files of `glyph` | Lines not run | Of | Covered |
|---|---|---|---|
| `app.rs` | 1249 | 1514 | 17 % |
| `app/session.rs` | 731 | 741 | 1 % |
| `app/file.rs` | 684 | 695 | 1 % |
| `app/remote.rs` | 340 | 346 | 1 % |
| `app/search.rs` | 285 | 290 | 1 % |
| `app/ui.rs` | 219 | 227 | 3 % |
| `app/git.rs` | 207 | 233 | 11 % |
| `app/syntax.rs`, `lsp.rs`, `shell.rs`, `ssh.rs`, `agent.rs` | 311 | | 0 to 44 % |
| `main.rs` | 238 | 313 | 23 % |
| `outcome.rs`, `outcome/` | 39 | 39 | 0 % |
| Together | 4303 | | |
| All other files | 3683 | | |

- More than half of the gap is one cause: no test can make an `App`.
  `app::run` builds it after the event loop, and `App` takes winit's
  `ActiveEventLoop` and `Window`, which exist only with a compositor.
- Much of the rest hangs on it: the `request`, `start` and `finished`
  methods of `git/status.rs`, `git/commit.rs`, `git/reword.rs` and
  `git/branch.rs` are called from `app/git.rs` alone.
- The job takes 13 min 10 s, the coverage step 11 min 24 s of it: 6 min
  40 s building, 3 min 1 s testing, 50 s for the HTML and 47 s for the
  JSON report. Both reports merge the raw profiles again, a file or more
  per test process.

## Scope recap

1. `App` is made and driven in a test without a compositor or a GPU.
2. Tests of what `app.rs` and `app/` do, through `App`.
3. Tests of `main.rs` by running the binary.
4. Tests of the largest gaps that are left in `git/`, `lsp/`, `grep.rs`
   and `laravel.rs`.
5. The coverage job writes its reports faster and names the files with
   the most lines not run.

Out of scope: a threshold; the winit and wgpu calls themselves (opening
a window, presenting), which need a compositor; other crates; changes
of behaviour; slow tests that exist already, which belong to the test
health check; fuzz targets.

## Sources of truth

- The report of run 53021829269: `summary.json` and the HTML per file.
- `crates/glyph/src/app.rs`, `app/*.rs`, `main.rs`, `keys.rs`.
- `winit` 0.30.13: `AsyncRequestSerial` and `KeyEvent` cannot be made
  outside winit; `WindowId` can, from a `u64`.
- `docker/coverage.sh`, `cargo-llvm-cov` 0.9.4, whose default profile
  name is `workspace-%p-%4m.profraw`.
- Harnesses to follow: `agent/tests.rs` (`Fixture` with a script as the
  agent), `git/tests.rs`, `lsp/tests.rs`, `clipboard/fake.rs`.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Seam | Two traits in `app/window.rs`. `Screen`: an open window (size, scale, resize, redraw, title, cursor shape, input method, activation token, images, drawing a `Scene`). `Desktop`: opening a `Screen`, exit, when to wake | Everything `App` uses of winit and wgpu, and nothing else. What decides stays in `App`, what calls winit gets too thin to be wrong |
| Who implements winit's `ApplicationHandler` | A new `Handler { app, windows }`, which turns each winit event into a call of `App` | `ActiveEventLoop` stays out of `App` |
| Alternative: tests with no window at all (`running: None`) | Not taken | Needs less code, but frames, the pointer, the input method and the focus stay untested, and those are most of `app.rs` |
| Alternative: a headless compositor in the dev image | Not taken here, see deferrals | It tests the real window too, but adds packages and timing to every `CI` run, and cannot make a surface fail or a token never come |
| Dispatch | `Box<dyn Screen>` | A few calls per frame; `App` stays free of a type parameter |
| Tokens | `App` numbers its token requests; `Handler` maps winit's serials to them | A test can answer one, or let it time out |
| Keys | `App::key` takes the `KeyPress`; `keys::press` is called in `Handler` | `KeyEvent` cannot be made in a test |
| What the machine gives | `App` gets a `Host`: `HOME`, the runtime directory, its own executable, `xdg-open` | Today 13 places in `app.rs` and `app/` read them where they are used. A test must never start the test binary as a Glyph, open a browser or use the real socket |
| Making an `App` | `App::new(parts, workers, clipboard, host)`, split from `run`, which keeps the event loop | One way to make it, for both |
| Test harness | `app/tests/harness.rs`: real workers, files, git and scripts as servers in a `TestDir`, a fake `Desktop` that records calls. `until(condition)` takes results as they come, 20 s at most | As the harnesses there are; no fixed sleeps |
| `main.rs` | `tests/cli.rs` runs the built binary with directories of its own and no `WAYLAND_DISPLAY` | Covers start, config and log up to the event loop, and exit codes, which nothing checks |
| What a test asserts | The editor's state, files on disk, the message shown, calls on the `Screen`. No test only to run lines | Coverage is the map, not the aim; `testing.md` has no threshold for this reason |
| Expected result | `app.rs` and `app/` at 80 % or more, `glyph` at about 88 % | 80 % of the 4303 lines gives 86.4 %, the files of phase E the rest. An estimate, not a gate |
| Faster reports | One profile file per pool, `LLVM_PROFILE_FILE_NAME` without `%p`, if it measures faster with the same numbers | `%4m` already locks and merges between processes. Merging thousands of files twice is the likely cost of the 97 s; phase F measures before changing |
| Cached build for `Coverage` | Not taken | 6 min 40 s once a week, on a cache `CI` needs more |
| Files in the summary | The 20 files with the most lines not run, under the table per crate | Finding them took reading the JSON by hand |
| Experiment | No | Refactor, tests, tooling |
| Version bump | Next patch, untagged | No change of behaviour |

## Files created / modified

- `crates/glyph/src/app/window.rs` (new): `Screen`, `Desktop`, `Handler`
  and their winit and wgpu implementations; `Running` and `open` move here.
- `crates/glyph/src/app/host.rs` (new): `Host`.
- `crates/glyph/src/app.rs`: `App::new`, no winit event loop or window.
- `crates/glyph/src/app/session.rs`, `remote.rs`, `file.rs`, `git.rs`,
  `ui.rs`: `Host` and `Screen` in place of `env::` and `Window`.
- `crates/glyph/src/app/tests.rs` stays; `app/tests/` (new):
  `harness.rs`, `windows.rs`, `input.rs`, `pointer.rs`, `files.rs`,
  `session.rs`, `switch.rs`, `git.rs`, `search.rs`, `jobs.rs`, `remote.rs`.
- `crates/glyph/tests/cli.rs` (new).
- Tests in `git/log.rs`, `grep.rs`, `laravel.rs`, `lsp/tests.rs`, `lsp/gather.rs`.
- `docker/coverage.sh`, `ci/test.sh`.
- `docs/architecture/testing.md`, `concurrency.md`, `code-map.md`,
  `docs/roadmap.md`, `CHANGELOG.md`, `Cargo.toml`, `Cargo.lock`, this plan.

## Phase A — The seam

1. `Host`, then `App::new`.
2. `Screen` and `Desktop`, then `Handler`. Moves only: the order of calls
   within each event stays as it is.
3. The harness, with one test that opens, types, draws and quits.

Ends with Glyph tried by hand (`make run`): typing, two windows, resize,
scale, pointer, input method, closing with unsaved text.

## Phase B — Windows, input, frames

- Windows: opening, a second one that fails to open, a first one that
  fails, closing one of two and the last, another start joining, tokens
  that come, fail or time out, the focus back after work in another one.
- Quit: waits for a save, is cancelled by an unsaved file, is forced by
  closing twice.
- Keys, input method text, when the input method is allowed (never for a
  secret), the pointer on each kind of hit, drags, autoscroll, the wheel.
- Frames: sizes reach the editor, `Retry` asks for another frame, a
  failing surface ends with its message; the next wake-up time.

## Phase C — Files and sessions

- `file.rs`: open, save, save as, a save that fails, reread, previews,
  file operations and their undo, a file changed on disk, kept undo.
- `session.rs`: restoring, recovery offered, taken and refused, config
  reload with good and bad files, `:set`, themes, switching projects with
  saved and unsaved files, to one already open and to one that fails.

## Phase D — Git, search and the rest

- `git.rs`: one request of each kind on a real repository, through to
  the message or the refreshed view, with a failure each for commit,
  reword, branch and stash.
- `search.rs`, `syntax.rs`, `shell.rs`, `lsp.rs`, `agent.rs`, `ui.rs`:
  a job that ends, one stopped because its picker closed, one that fails.
- `remote.rs`, `ssh.rs`: requests a remote Glyph carries out or refuses,
  questions answered and dropped, a script in place of `ssh`.

## Phase E — Main and what is left

- `tests/cli.rs`: a wrong option (code 2, usage), no display (code 1, its
  message, the log file written), a broken `config.toml` named in the
  log, a wrong `GLYPH_LOG`.
- A new coverage run, then the largest gaps left. By today's report:
  `locate_symbols`, `failed` and `ended` in `lsp/answer.rs`, the symbol
  and edit commands in `lsp/task.rs`, `merge_lenses` in `lsp/gather.rs`,
  `show_routes`, `find` and `run` in `laravel.rs`, `read_commit` in
  `git/log.rs`. `timed` in `grep.rs` measures by hand and stays.

## Phase F — The coverage job

1. Time `cargo llvm-cov report` with today's profile name and without
   `%p`, on the same build. Keep the change only if it is faster and the
   table is the same, else record the numbers and leave it.
2. The table of files, with its case in `ci/test.sh`.

## Tests

Those of phases B to E, and in `ci/test.sh` the new table. Locally:
`cargo nextest run -p glyph`, ten runs of the new tests at twice the CPU
count to find flaky ones, `ci/test.sh`, `make lint`. The full check is
left to `CI`.

## Definition of done

- No winit event loop or window type in `app.rs` or the domain modules;
  environment and executable are read in `Host` alone.
- The new tests pass ten times in a row and add less than 20 s of test
  time to the 106 s `glyph` takes under coverage today.
- Phase A tried by hand; time to the first frame and key to present in
  `:profile` as before within noise.
- A `Coverage` run on `master` gives the numbers for the status below
  and for `testing.md`, with what is left and why.
- `CHANGELOG.md` entry; `Cargo.toml` at the next patch, untagged; roadmap
  row and status filled; `CI` green.

## Open risks to watch during implementation

- Phase A touches every event. The order in `user_event` and
  `about_to_wait` matters (saves before quit, tokens before windows), and
  no test holds it today: hence moves only, and trying it by hand.
- Switching projects changes the working directory of the process.
  nextest gives each test its own process; `cargo test` would not.
- Tests that wait for workers can be flaky under load; `until` waits for
  a state, never for a time.
- A process killed by a signal writes no profile: `cli.rs` lets the
  binary exit by itself.
- Plans [375](375-agent-page-as-one.md) and
  [376](376-changes-under-agent-rows.md) may land first; phase A then
  starts from their `app/`.
- A bug found by a new test is reported and gets its own change, unless
  the maintainer wants it here.

## Deviations

| Planned | Implemented | Why |
|---|---|---|
| `Host` gives `HOME`, the runtime directory, the executable, `xdg-open` | Also every other environment variable that is read, those of agent accounts among them, `ssh` and the agent's program | Tests put scripts in their place |
| `App::new` split from `run` in `app.rs` | `run` is in `app/window.rs`; events reach `App` as an `Event` of its own; `use_config` in `main.rs` is shared with the harness | The event loop stays on winit's side |
| The fake needs no GPU | It opens the software adapter for the first logo image | Only a renderer makes an image's id |
| `run` and the tests start alike | System fonts are loaded in `run` alone; tests have the bundled ones | The same on each machine |
| File operations and their undo | Operations, and the undo history kept with a file; trashing is not tested | Operations have no undo; the trash is found by the real environment |
| Questions of `ssh` through a script | Given to `App` as events | The askpass program is tested in `askpass.rs` |
| `merge_lenses` tested in `lsp/gather.rs` | In `lsp/tests.rs`, with two servers | It needs servers |
| `find` in `laravel.rs` | Not its branch where `docker compose` answers | No docker in the dev container |
| Profile name without `%p`, if faster with the same table | Left as it is. On `glyph` alone the JSON report takes 0.9 s in place of 13.9 s (26 files of 39 MB, not 952 of 1.9 GB), but `lsp/convert.rs`, `requests.rs` and `answer.rs` lost lines in both runs without `%p` that were compared, about 40 in all, and in none of three with it | The table must be the same; why the lines are lost is not known |
| The new tests add less than 20 s to the 106 s of `glyph` | 148 tests add 82 s, summed over tests, on two threads under coverage: about 41 s of the job | Each starts a whole Glyph, 0.2 s at the least. No single test stands out, so fewer seconds means fewer tests |
| Phase A tried by hand | Tried in a headless `sway` in a throw-away container: typing, two windows, resize, scale 2, closing with unsaved text once and twice, saving, `:profile`. Left: the pointer, the input method, and the times of `:profile` against the version before | The compositor gave Glyph no pointer; a software GPU says nothing of times |

## Status

Done as 0.14.1 (untagged), but for what needs the maintainer: the rest of
the try by hand, a push for `CI`, and then a `Coverage` run on `master`.

Measured locally: `glyph` 89.0 % (was 76.1 %), 3696 lines not run;
`app.rs` and `app/` 79.5 %, or 83 % without `app/window.rs`, which is the
winit and wgpu side. The estimates were 88 % and 80 %. Most of what is left is
in `git.rs` (205), `app/window.rs` (193), `app/session.rs` (161),
`app/file.rs` (149) and `grep.rs` (134, mostly `timed`).

Found by the new tests and the reading for them, not fixed here:

- In insert mode the input method stays on while a question or a password
  prompt of `ssh` is open, so it can see a password typed.
- Text from the input method is dropped in the prompts for a branch's new
  name and for a stash message.

| Deferred | Why | Where it would go |
|---|---|---|
| A test of the real window in a headless compositor | New packages in the dev image; what is left behind the seam is small | A change of its own, if that part breaks |
| `syntax_edits` fuzzed longer | It was still finding edges; the workflow takes `targets` and `minutes` as they are | A `Fuzz` run with `syntax_edits` alone, when the maintainer starts one |
| Slow tests of `glyph` (three with rust-analyzer, 5.7 to 7.5 s; three others over 4 s) | The test health check judges them over ten runs | That check, due since 2026-12-29 |
