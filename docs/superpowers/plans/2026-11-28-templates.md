# Starter Templates Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ten loadable starter models (power, water, industrial) with manifests, loadable from studio, HTTP, MCP and the CLI.

**Architecture:** A static registry in `src/templates.rs` pairs each manifest (`templates/<name>/template.yaml`) with its model files via `include_str!`. Instantiating a template writes the files into a directory under a chosen name; a version 2 model becomes a workspace diagram (existing `Workspace::create`), a version 1 model becomes a run-only workspace entry (new). Feeder data is fetched, never bundled.

**Tech Stack:** Rust (clap, axum, rmcp, serde_saphyr), React/TypeScript studio (vitest), OpenDSS and PYPOWER in `ff-physics:22.04` for data generation and goldens.

**Spec:** `docs/superpowers/specs/2026-11-28-templates-design.md`. Beads: parent ferrofire-6zx; tasks ferrofire-6zx.1 to .7 in order, plus .8 (task 8, added after the plan was written, listed before the README task because that task covers it; .9, the full GHOST microgrid, is not in this plan).

## Global Constraints

- Work only in `/Users/ryanadams/git/ferrofire-wt-templates`; never push; scratch under `/private/tmp/claude-501/tpl/`.
- No cargo on the host. `IN="docker run --rm --platform linux/arm64 -v /Users/ryanadams/git/ferrofire-wt-templates:/src -w /src -e CARGO_TARGET_DIR=/src/target-linux -e CARGO_BUILD_JOBS=4 ff-rust:22.04"`, then `$IN cargo test --test <x>`. Python, OpenDSS, PYPOWER: `ff-physics:22.04`. Never delete, retag or rebuild either image.
- Gate: `make check`. A transient `error[E0463]`, linker signal 9 or timing flake is rerun once and noted, never worked around.
- Mutation: only `$IN mutator <files>` over the `src/` Rust files you changed, 0 survivors; write `.mutate.lock` before, remove after; kill a test binary idle over 10 minutes and note it.
- TDD: a failing test first, seen failing. Never loosen a bound or skip a test to pass; never change the bytes of an existing model (`models/*.yaml`).
- Every paper number is cited (page or table) in the manifest or a model comment; anything not found in a source read is marked `unverified`.
- Commits: explicit paths only (never `git add -A`, never `target*/` or `dist/`), conventional subject, plain-English body with numbers, hooks passing (no `--no-verify`), final line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. No claude.ai session links.
- `bd update <id> --claim` first; do not close beads; follow-ups become beads with `--deps discovered-from:<id>`.
- Manifest schema (`templates/<name>/template.yaml`, `deny_unknown_fields`):
  `name` (matches `^[a-z0-9][a-z0-9_-]{0,63}$` and the directory), `title`, `category` (`power|water|industrial`), `form` (`diagram|model`), `description` (one paragraph), `source: {citation, url, licence}`, `try_first: [string]` (one or two items), `files: [{from, as}]` (`from` relative to the manifest directory, may be `../../models/x.yaml`; `as` is the file name written, `{name}` replaced by the chosen name, also replaced inside file text), optional `data: {mode: bundled|fetch, file, command}` (`file` is the as-name the model reads, `command` the shell text shown when it is missing).
- The model file of a `form: model` template starts with the line `# template: <name>`.

## Review Focus

- A name already taken by a diagram or a run-only model: create refuses with `Exists` and writes no file (test in task 2, CLI in task 1).
- A template with missing fetch data (ieee8500 with no file): create succeeds and returns the command; run start refuses with the command in the message, not a bare "No such file" (task 4).
- Name `../x`, `A b`, empty, 65 characters: refused before any write, over CLI, HTTP and MCP (tasks 1 and 2).
- A run-only model with more than 50,000 tags started in studio: refused with a message naming `ferrofire run` and `ferrofire top`, never streamed (task 2).
- `ferrofire template new` into a directory that does not exist or is a file: one-line error, exit 1, nothing half-written (task 1).

---

### Task 1: Registry, manifest, CLI and the four existing models

Bead ferrofire-6zx.1.

**Files:**
- Create: `src/templates.rs`, `templates/{ieee9,waterway,lock-and-dam,pump-station}/template.yaml`, `tests/templates.rs`
- Modify: `src/lib.rs` (add `pub mod templates;`), `src/main.rs` (add `Template` subcommand, handled in `offline`), `tests/cli.rs` (CLI cases)

**Interfaces:**
- Produces (all in `ferrofire::templates`):
  - `pub struct Manifest { pub name: String, pub title: String, pub category: Category, pub form: Form, pub description: String, pub source: Source, pub try_first: Vec<String>, pub files: Vec<FileSpec>, pub data: Option<Data> }` with `Deserialize`/`Serialize`; `pub enum Category { Power, Water, Industrial }`, `pub enum Form { Diagram, Model }`, `pub enum DataMode { Bundled, Fetch }`.
  - `pub struct Template { pub manifest: Manifest, /* private */ files: Vec<(&'static str, &'static str)> }`; `pub fn all() -> Vec<Template>` (sorted by category then name); `pub fn find(name: &str) -> Option<Template>`.
  - `pub struct Written { pub files: Vec<String>, pub notice: Option<String> }`.
  - `pub fn instantiate(t: &Template, name: &str) -> Result<Vec<(String, String)>, String>`: pure; checks `name` against the name rule, substitutes `{name}`, returns (file name, text) pairs. Bundled data is bytes-as-text only for `.json`; fetch data is absent.
  - `pub fn missing_data(t: &Template, dir: &Path, name: &str) -> Option<String>`: for `data.mode: fetch`, `Some(message)` when `dir/<data.file with name>` does not exist; the message is `"<file> is missing: run `<command>`, then copy the result to <dir>/<file>"`.
  - `pub fn write_to(t: &Template, name: &str, dir: &Path) -> Result<Written, String>`: refuses an existing target file, a missing or non-directory `dir`; writes every file via temp-then-rename; `notice` is `missing_data(...)`.
  - `pub fn hint_for(model_yaml: &str, dir: &Path, name: &str) -> Option<String>`: reads the `# template: <t>` first line and returns `missing_data` for that template (used by task 2 to decorate load errors).
- The static table is `const TABLE: &[(&str, &str, &[(&str, &str)])]` of (name, manifest text, [(as, contents)]); a test asserts every directory under `templates/` is in it and every `files[].from` matches.
- CLI: `ferrofire template list [--json]` prints `category  name  title` lines (or the manifests as JSON); `ferrofire template new <name> <dir> [--as <file-name>]` writes into `<dir>`, prints the file names written and the notice if any; exit 1 with one line on error.

- [ ] **Step 1: Write the failing tests** in `tests/templates.rs`: `every_manifest_parses_and_matches_its_directory`, `every_template_directory_is_registered`, `source_and_licence_are_never_empty`, `try_first_has_one_or_two_items`, and for each of ieee9, waterway, lock-and-dam, pump-station `loads_and_runs_5_seconds` (write to a temp dir with `write_to`, load with `Model::load_in(text, Some(dir))` for model form or `diagram::parse` then `to_yaml` for diagram form, step 5 s of simulated time, assert no error and at least one tag). Add `ieee9_flows_match_pypower`: `target/golden/case9.json` (from `make golden`) against the template's `bus-N.voltage` and `bus-N.angle` within 1e-4 and 1e-3, as `tests/ieee9.rs` does. Add `waterway_gate_closed_holds_the_boat` (write `lowergate.open=0`, step 60 s, `boat.location <= 100`) and `pump_station_trips_on_dead_feeder` (the `Try:` line of the model: `branch-1_2-3.active=false` at 30 s drops `pump.flow` to 0). In `tests/cli.rs` add `template_list_prints_every_template`, `template_new_writes_files_and_refuses_existing`, `template_new_refuses_bad_name_and_bad_dir`.
- [ ] **Step 2: Run** `$IN cargo test --test templates --test cli template` -> FAIL (module missing).
- [ ] **Step 3: Implement `src/templates.rs`** per Interfaces; write the four manifests. Sources: ieee9: PYPOWER case9 (BSD-3), Chow's textbook; case data licence `no explicit licence found (unverified)`, see bead ferrofire-3w9; waterway and lock-and-dam: "ferrofire, this repository" with the repository licence (read `Cargo.toml` `license`); pump-station: same. `try_first` for ieee9: trip generator 3 and watch frequency fall and settle, using the real tag names read from `models/ieee9.yaml` (generator `active` or breaker input; verify the tags exist and that frequency settles in the test). Keep model files untouched: `files: [{from: ../../models/ieee9.yaml, as: "{name}.yaml"}]`.
- [ ] **Step 4: Run** `$IN cargo test --test templates --test cli template` -> PASS; `make golden` first for the ieee9 case.
- [ ] **Step 5: Commit** `git add src/templates.rs src/lib.rs src/main.rs templates tests/templates.rs tests/cli.rs` with subject `feat(templates): registry, manifest and ferrofire template for the four existing models`.

### Task 2: Studio run-only models, New from template over HTTP, MCP and the dialog

Bead ferrofire-6zx.2. Needs Task 1.

**Files:**
- Modify: `src/studio/workspace.rs`, `src/studio/actions.rs`, `src/studio/run.rs`, `src/studio/http.rs`, `src/studio/mcp.rs`, `studio/web/src/App.tsx`, `studio/web/src/api.ts`
- Create: `studio/web/src/TemplateDialog.tsx`, `studio/web/src/TemplateDialog.test.ts`
- Test: `tests/studio_workspace.rs`, `tests/studio_http.rs`, `tests/studio_mcp.rs`, `tests/studio_run.rs`

**Interfaces:**
- Consumes: Task 1 `templates::{all, find, instantiate, write_to, hint_for, Template}`.
- Produces:
  - `workspace::Summary` gains `kind: Kind` (`"diagram"` or `"model"`; `blocks` is 0 for a model). `Workspace::create_model(&mut self, name: &str, yaml: &str) -> Result<u64, WsError>` (same name rule, `Exists` when `<name>.yaml` exists or any diagram has the name, atomic write, `Changed` event). `Workspace::model_text(&self, name: &str) -> Result<String, WsError>`. `rescan` records version 1 files as models instead of ignoring them; `delete` works on both.
  - `actions::Source { Diagram(Diagram), Model(String) }`; `actions::load_source(s: &Source, dir: &Path) -> Result<Model, Issue>` (a model load error is decorated with `templates::hint_for`); `Runs::start(name, src: &Source, rev, dir, publish, exists)`; `Runs::start` returns `RunError::Refused(String)` when the model has more than `MAX_STUDIO_TAGS: usize = 50_000` tags. Ports are empty for a model.
  - HTTP: `GET /api/templates` -> `[{name,title,category,form,description,source,try_first,needs_data: bool}]`; `POST /api/templates/{template}/new` body `{"name": "..."}` -> `{"rev": n, "kind": "diagram"|"model", "notice": string|null}`; `simulate`, `tags` and `run` accept a model name; `ops`, `validate`, `bundle`, `explain` on a model answer 409 `{"error": "run-only model: ..."}`.
  - MCP tools `list_templates` (no args) and `create_from_template` (`{template, name}`), same result shapes.
  - Web: `TemplateDialog({onClose})` lists templates grouped by category with description, source and licence, shows "run-only: no canvas" for `form: model`, a name field defaulting to the template name, shows `notice` after create, then opens the new item; a "New from template" button next to "Import" in `App.tsx`.

- [ ] **Step 1: Failing tests.** `tests/studio_workspace.rs`: `create_model_writes_and_lists_as_model`, `create_model_refuses_an_existing_diagram_name`, `rescan_picks_up_a_version_1_file_as_a_model`. `tests/studio_http.rs`: `templates_list_has_every_template`, `new_from_template_creates_a_diagram_for_ieee9`, `new_from_template_creates_a_model_for_waterway_and_it_runs_and_has_tags`, `new_from_template_rejects_bad_name_and_taken_name_without_writing`, `ops_on_a_model_is_409`. `tests/studio_run.rs`: `refuses_a_model_over_50000_tags` (unit-level: a pure `fn check_tag_count(n: usize) -> Result<(), RunError>` asserting 50_000 passes and 50_001 is refused with a message containing `ferrofire run` and `ferrofire top`). `tests/studio_mcp.rs`: `list_templates_and_create_from_template`. Web: `TemplateDialog.test.ts` for the grouping-by-category function (`group(templates) -> Record<Category, T[]>`) and the run-only label.
- [ ] **Step 2: Run** `$IN cargo test --test studio_workspace --test studio_http --test studio_run --test studio_mcp` and `cd studio/web && npm run check` -> FAIL.
- [ ] **Step 3: Implement** the interfaces. Diagram form: `diagram::parse(text)` then the existing `Workspace::create(name, Some(d))`; model form: `create_model`. Extra files (bundled data) go next to the model with `write_to`'s temp-then-rename helper; make that helper `pub(crate)` rather than copying it.
- [ ] **Step 4: Run** the same commands -> PASS; then `make web` and a manual check: start studio on a temp dir, create ieee9 and waterway from the dialog, run both.
- [ ] **Step 5: docs and commit.** Add a "Templates" subsection to `docs/studio.md` (dialog, `GET /api/templates`, `POST /api/templates/{t}/new`, the two MCP tools, run-only models and the 50,000-tag cap). `git add` the files above, subject `feat(studio): run-only models and New from template over HTTP, MCP and the dialog`.

### Task 3: ieee14

Bead ferrofire-6zx.3. Needs Task 2.

**Files:**
- Create: `templates/ieee14/template.yaml`, `templates/ieee14/ieee14.yaml`
- Modify: `src/templates.rs` (TABLE row), `tests/templates.rs`

**Interfaces:** Consumes Task 1 TABLE and loader. Produces the template `ieee14`, `form: diagram`.

- [ ] **Step 1: Failing test** `ieee14_flows_match_pypower` in `tests/templates.rs`: load the template's diagram, read `target/golden/case14.json` (PYPOWER 5.1.19, `make golden`), assert bus voltage within 1e-4 and angle within 1e-3 degrees for all 14 buses (tag names as the importer emits, see `bus-N.voltage`), and branch `p_from` within 1e-2 MW for all 20 branches; plus `ieee14_loads_and_runs_5_seconds`, and `ieee14_has_14_buses_and_20_branches`.
- [ ] **Step 2: Run** `$IN cargo test --test templates ieee14` -> FAIL.
- [ ] **Step 3: Generate the model** with the shipped importer, no hand edits except the header comment: `make golden`, then `$IN cargo run -q -- import-case target/golden/case14.py > templates/ieee14/ieee14.yaml`. Manifest source: MATPOWER case14 (code BSD-3; case files not covered by it), converted from the IEEE CDF file at https://labs.ece.uw.edu/pstca/ ("08/19/93 UW ARCHIVE, 100.0 1962 W IEEE 14 Bus Test Case"); licence `case data: no explicit licence found (unverified); attribution kept`. Try first: open a branch with the breaker input and watch the flows redistribute (use the real breaker tag from the file).
- [ ] **Step 4: Run** the tests -> PASS.
- [ ] **Step 5: Commit** `git add templates/ieee14 src/templates.rs tests/templates.rs`, subject `feat(templates): ieee14 from MATPOWER case14`.

### Task 4: ieee13, ieee123, ieee8500 feeders

Bead ferrofire-6zx.4. Needs Task 2.

**Files:**
- Create: `templates/{ieee13,ieee123,ieee8500}/template.yaml`, `templates/ieee13/ieee13.yaml`, `templates/ieee123/ieee123.yaml`, `templates/ieee8500/ieee8500.yaml`
- Modify: `src/templates.rs` (TABLE), `tools/dss-export/export.sh` (modes `13` and `123` writing `target/ieee13/ieee13.{feeder,events}.json` and `target/ieee123/...` with `--load-model1`), `Makefile` (`ieee13-export`, `ieee123-export` targets, add to `.PHONY`, one comment each), `tools/dss-export/README.md`, `tests/templates.rs`

**Interfaces:** Consumes `Manifest.data`, `missing_data`, `hint_for` (Task 1), run-only (Task 2). Produces three `form: model` templates with `data: {mode: fetch, file: "{name}.feeder.json", command: ...}`. The 13 and 123 models are `version: 1`, `dt` and `power: {feeder: {name}.feeder.json}` as `tests/feeder.rs` uses them; the 8500 template carries a new wrapper `templates/ieee8500/ieee8500.yaml` (same sections as `models/ieee8500.yaml` with `feeder: {name}.feeder.json`), because the original's `../target/ieee8500/...` path cannot be redirected; `models/ieee8500.yaml` stays untouched for `make ieee8500`.

- [ ] **Step 1: Failing tests.** `feeder_templates_with_the_committed_fixtures_run`: copy `tests/fixtures/feeder/ieee13.feeder.json` and `ieee123.feeder.json` to a temp dir as `<name>.feeder.json`, load each template model, step 5 s, assert the base-state node voltages equal the file's `reference.v` (OpenDSS at base, the file's own number) within 1e-6 relative. `feeder_template_without_data_creates_and_names_the_command`: `write_to` into an empty dir succeeds, `notice` contains `make ieee123-export`, and `Model::load_in` fails with a message that `hint_for` extends with the same command. `ieee8500_template_missing_data_names_make_ieee8500_export`. An `#[ignore]` test `ieee8500_template_runs_with_exported_data` (needs `make ieee8500-export`; same style as the existing `#[ignore]` 8500 tests).
- [ ] **Step 2: Run** `$IN cargo test --test templates feeder ieee8500` -> FAIL.
- [ ] **Step 3: Implement** manifests and the export modes; run `make ieee13-export ieee123-export` once to prove them (expect files under `target/`, 13: about 110 kB, 123: about 693 kB, matching the committed fixtures byte for byte or note the diff). Source text for all three: dss-extensions/electricdss-tst at the pinned commit in `bench/ieee8500/fetch.sh` (`3b208397...`), IEEE PES Distribution System Analysis Subcommittee test feeders (https://cmte.ieee.org/pes-testfeeders/resources/); licence `repository code BSD-3 (EPRI, DSS-Extensions); no licence found for the IEEE data itself (unverified): fetched, not bundled`, see bead ferrofire-chq. Say in the description that 13 and 123 are the load-model-1 variants (as `tools/dss-export/README.md` states). Do not quote published IEEE bus voltages unless you read them; the check is OpenDSS's own base state, and the manifest says so.
- [ ] **Step 4: Run** the tests -> PASS; `make ieee8500` is a manual gate, not required.
- [ ] **Step 5: Commit** `git add templates/ieee13 templates/ieee123 templates/ieee8500 src/templates.rs tools/dss-export Makefile tests/templates.rs`, subject `feat(templates): ieee13, ieee123 and ieee8500 feeders, data fetched not bundled`.

### Task 5: Quadruple tank (Johansson 2000)

Bead ferrofire-6zx.5. Needs Task 2.

**Files:**
- Create: `templates/quadruple-tank/template.yaml`, `templates/quadruple-tank/quadruple-tank.yaml`
- Modify: `src/templates.rs`, `tests/templates.rs`

**Interfaces:** Produces `quadruple-tank`, `form: diagram` (version 2, built from `input`, `expression`, `integrator`, `pid`, `saturation` blocks; no new block types). Tags (all analog unless noted): outputs `tank1.h` to `tank4.h` (cm); inputs `valve.gamma1`, `valve.gamma2` (default 0.70, 0.60), `pump1.k`, `pump2.k` (3.33, 3.35 cm3/Vs), `h1.sp`, `h2.sp` (12.4, 12.7 cm), `loop.auto` (binary, default true), `pump1.v_man`, `pump2.v_man` (3.00, 3.00 V); outputs `pump1.v`, `pump2.v`. Diagram `params`: `A1 28`, `A2 32`, `A3 28`, `A4 32`, `a1 0.071`, `a2 0.057`, `a3 0.071`, `a4 0.057`, `g 981` (cm, cm2, cm/s2, Johansson p. 457 table). Integrator `init` are the printed `h0` of P- (12.4, 12.7, 1.8, 1.4), min 0.

- [ ] **Step 1: Failing tests** in `tests/templates.rs` (values from Johansson 2000, IEEE TCST 8(3), p. 457, eq. (1) and the P-/P+ table):
  - `quadruple_tank_equation_1_residuals_at_both_operating_points`: for P- (h0 12.4, 12.7, 1.8, 1.4; v0 3.00, 3.00; k 3.33, 3.35; gamma 0.70, 0.60) and P+ (12.6, 13.0, 4.8, 4.9; 3.15, 3.15; 3.14, 3.29; 0.43, 0.34) set the inputs, set `loop.auto=false`, step 1 s, and compute the model's `A_i * dh_i/dt` from the level change; assert it equals `-(outflow) + inflow` of eq. (1) evaluated by the test to 1e-3 relative (this proves the model is eq. (1)); then assert the paper's printed point is a steady state to the printed precision: `|a_i sqrt(2 g h_i) - inflow_i| / (a_i sqrt(2 g h_i)) < 0.015` for all eight (point, tank) pairs except (P-, tank 3), where it is asserted to be within 0.047 +/- 0.003 with a comment: the paper's own data are 4.7 percent out there (steady h3 from the printed inflow is 1.63 cm, printed 1.8 cm). Expected residuals in percent: P- -1.2, -0.2, +4.7, -0.3; P+ +0.2, -0.1, +0.7, -0.9.
  - `quadruple_tank_open_loop_settles_to_the_closed_form`: loop off, 3000 s at P-, each `tank_i.h` within 0.5 percent of the closed form `h_i = (inflow_i / a_i)^2 / (2 g)` evaluated by the test in tank order 3, 4, 1, 2.
  - `quadruple_tank_pi_loop_reaches_setpoints_at_p_minus`: loop on, step `h1.sp` to 14.0, within 600 s `tank1.h` is within 0.1 cm of 14.0 and `tank2.h` returns within 0.1 cm of 12.7; no pump voltage outside [0, 10] V (state the range as the pump input limit you chose; the paper gives none: mark unverified).
  - `quadruple_tank_loads_and_runs_5_seconds`.
- [ ] **Step 2: Run** `$IN cargo test --test templates quadruple` -> FAIL.
- [ ] **Step 3: Build the diagram** (author by hand or with a script under `/private/tmp/claude-501/tpl/`; commit only the YAML): per tank an `integrator` (k 1) fed by an `expression` `(-a*sqrt(2*g*max(h,0)) + ...)/A` over wired inputs; two `pid` blocks (`kp`, `ki` chosen to meet the PI test; `kd 0`, with the paper's decentralised pairing v1 from y1, v2 from y2), a `switch` for `loop.auto`. Add the P+ switch to the manifest `try_first`: write `valve.gamma1=0.43`, `valve.gamma2=0.34`, `pump1.k=3.14`, `pump2.k=3.29` and watch the loop fight the non-minimum-phase zero (say the zero location is not asserted; the paper's zeros are on p. 459 and were not read: unverified). Manifest source: K. H. Johansson, "The quadruple-tank process: a multivariable laboratory process with an adjustable zero", IEEE Trans. Control Systems Technology 8(3), 456-465, May 2000, DOI 10.1109/87.845876; licence `equations and parameter values from the paper, cited; no code taken`.
- [ ] **Step 4: Run** -> PASS.
- [ ] **Step 5: Commit** `git add templates/quadruple-tank src/templates.rs tests/templates.rs`, subject `feat(templates): quadruple-tank process with both operating points and a PI level loop`.

### Task 6: Simplified Tennessee Eastman (Ricker 1993)

- 2026-11-30: removed before release (user decision, ferrofire-1jt): Ricker's te_4 code carries a copyright with no licence.

Bead ferrofire-6zx.6. Needs Task 2.

**Files:**
- Create: `templates/tennessee-eastman/template.yaml`, `templates/tennessee-eastman/tennessee-eastman.yaml`
- Modify: `src/templates.rs`, `tests/templates.rs`

**Interfaces:** Produces `tennessee-eastman`, `form: model`, `version: 1`, first line `# template: tennessee-eastman`. Model time is seconds (process hours x 3600; every rate below is the paper's per hour divided by 3600), `dt 1`. States `x.na`, `x.nb`, `x.nc`, `x.nliq` (kmol), `v.f1`, `v.f2`, `v.purge`, `v.prod` (valve positions, percent). Inputs `u.f1`, `u.f2`, `u.purge` (desired valve percent), `u.level_sp` (percent), `feed.ya1` (0.485), `feed.yb1` (0.005), `u2max` (100), plus `loop.auto` (binary). Outputs: `flow.f1`..`flow.f4` (kmol/h), `pressure` (kPa), `level` (percent), `purge.a`, `purge.b`, `purge.c` (mol %), `cost`. Equations are those of `te_4.f` (Ricker's published code, read in full):
`NL = nliq; VL = NL/8.3; VV = 122 - VL; NV = na+nb+nc; PT = NV*8.314*373/VV; Pa = na/NV*PT; Pc = nc/NV*PT; RR = 0.00117*Pa^1.2*Pc^0.4; F1 = 3.3046*v.f1; F2 = 0.2246*v.f2; F3 = 0.00352*v.purge*sqrt(PT-100); F4 = 0.0417*v.prod*sqrt(PT-100)` (0 when nliq <= 0); `dna = ya1*F1 + F2 - na/NV*F3 - RR; dnb = yb1*F1 - nb/NV*F3; dnc = (1-ya1-yb1)*F1 - nc/NV*F3 - RR; dnliq = RR - F4`; valve lag `dv = (sat(u) - v)/tau`, `tau = 2.77e-3 h = 9.972 s`, with the smooth saturation `u <= 1: exp(u-1)`, `u >= 99: 100 - exp(99-u)`, feed 2 capped at `u2max`, and the level loop `u_prod = 47.03024823457651 + (-1.4)*(u.level_sp - level)`. Cost `F3*(ya3*2.206 + yc3*6.177)/F4`.

- [ ] **Step 1: Failing tests.** `te_steady_state_has_zero_derivatives`: from the code's default `rx0` (na 44.49999958429348, nb 13.53296996509594, nc 36.64788062995841, nliq 110, valves 60.95327313484253, 25.02232231706676, 39.25777017606444, 47.03024823457651) with `feed.ya1 = 0.485`, step 1 h (3600 steps), every state moves less than 1e-6 relative, and `flow.f4` is 100 kmol/h within 1e-6 relative and `pressure` is 2700 kPa within 1e-6 relative (the steady state `te_4_ss(ya3=0.47, F4=100, P=2700)` of `te_4_ss.m`). `te_disturbance_settles_with_loops_on`: write `feed.ya1 = 0.45` (the scenario of `te_4_pi.m`), 30 h, pressure stays under 2900 kPa (the override threshold in `te_4_pi.m`) and `flow.f4` returns within 2 kmol/h of its setpoint; assert nothing about Fig. 6 (paper not read). `te_loads_and_runs_5_seconds`. `te_rk4_at_dt_1_matches_dt_0_1`: the same disturbance at `dt 0.1` agrees on `pressure` at 5 h to 1e-3 relative, proving the step is not the error.
- [ ] **Step 2: Run** `$IN cargo test --test templates te_` -> FAIL.
- [ ] **Step 3: Write the model** from the equations above in v1 syntax (`states.<n>.ode`, `outputs.<n>.expr`, `inputs`; see `models/pump-station.yaml`). Three PI loops (product rate by `u.f1`... use `te_4_pi.m`: controlled `F4` by u1 (Kc 0.1, tauI 1.0 h), `P` by u3 (Kc -0.25, tauI 1.5 h), `yA3` by u2 (Kc 2.0, tauI 3.0 h); loop pairing `imv=[1,3,2]` over `icv=[4,5,7]`), written as continuous-time PI with integral states, `loop.auto=false` leaves the `u.*` inputs in manual. Comment that this is an adaptation of the sampled velocity-form loop (0.1 h sampling). Deviation to state in the manifest: the 0.1 h gas-analyser sampling delay is not modelled (bead ferrofire-izl). Source: N. L. Ricker, "Model predictive control of a continuous, nonlinear, two-phase reactor", J. Process Control 3(2), 109-123, 1993 (DOI 10.1016/0959-1524(93)80006-W; a reference list gives pages 109-121: unverified); code at https://depts.washington.edu/control/LARRY/ (its Tennessee Eastman directory, file te4.zip), copyright N. L. Ricker, no licence stated: the template re-implements the equations and copies no code (bead ferrofire-739); the paper itself was not read.
- [ ] **Step 4: Run** -> PASS.
- [ ] **Step 5: Commit** `git add templates/tennessee-eastman src/templates.rs tests/templates.rs`, subject `feat(templates): simplified Tennessee Eastman two-phase reactor`.

### Task 8: Banshee feeder 1 (NREL GHOST / EPHCC)

Bead ferrofire-6zx.8. Needs Task 2. Added by the user after the plan was written: include NREL GHOST (Grid Hardware Open Source Testbed, https://www.osti.gov/biblio/code-11462, MIT, NREL). GHOST's microgrid is based on the Banshee distribution benchmark (Salcedo et al., "Banshee distribution network benchmark and prototyping platform for hardware-in-the-loop integration of microgrid and device controllers", The Journal of Engineering 2019, open access; NREL and MIT Lincoln Laboratory). The public repo github.com/PowerSystemsHIL/EPHCC (MIT) holds the MATPOWER cases of feeder 1 and a published comparison of MATPOWER with Typhoon HIL. The full Urban-Banshee microgrid (battery, PV, diesel, CHP, 47 breakers, Modbus map, test sequence) is bead ferrofire-6zx.9, not this task.

**Files:**
- Create: `templates/banshee-feeder1/template.yaml`, `templates/banshee-feeder1/banshee-feeder1.yaml`
- Modify: `src/templates.rs` (TABLE row), `src/model/diagram/import.rs`, `src/model/diagram/power.rs`, `src/model/diagram/mod.rs` (bus `gs`/`bs` params, transformer `b` param), `tests/templates.rs`, `tests/import_case.rs` or the existing import tests

**Interfaces:** Produces `banshee-feeder1`, `form: diagram`, imported with `ferrofire import-case` from `Feeder1Banshee.m` (EPHCC `master`, `CaseStudies/TyphoonHIL/PowerFlow_Feeder1_Calculations/`). This variant, because the published comparison (`PowerFlow_Comparison_v2.xlsx`, sheet "Data Collected - Fixed DG P") labels its Case 2 "All snubbers, No measurement resistors" with `feeder1Banshee.m`: transmission lines as simple RL, coupling and snubber impedances in, transformer shunt losses in, measurement shunt resistors out. The importer gains what the case needs: start angles that follow transformer shifts (Newton from a flat start does not converge on this case, MATPOWER's run uses fast-decoupled), bus shunts `gs`/`bs` (MW and Mvar at 1 pu, carried as bus params), a transformer's charging `b`, and a baseMVA other than 100 (3.75 here) by rescaling `r`, `x`, `b` to the diagram's 100 MVA base (exact; MW and Mvar values are base independent).

- [ ] **Step 1: Failing tests.** In `tests/templates.rs`: `banshee_feeder1_matches_the_published_matpower_case_2` (the 19 bus voltages to 5e-4 pu and angles to 5e-4 degrees, the slack and diesel genset P and Q to 5e-3 MW and Mvar: the sheet's printed precision, three decimals for voltage and angle, two for power; values copied from the sheet's MATPOWER columns with the cell range in a comment) `banshee_feeder1_with_the_diesel_at_0_5_mw_matches_pypower` (the sweep sheet is for the FULL variant per its own header, so this is checked against PYPOWER fast-decoupled on the same file) and `banshee_feeder1_differs_from_the_dg_sweep_sheet_by_the_measurement_resistors` (the known difference, pinned at its measured size); `banshee_feeder1_loads_and_runs_5_seconds`; `banshee_feeder1_has_19_buses_and_18_branches`. Importer tests: bus shunt, transformer `b` and baseMVA 3.75 each carried over (a small case whose PYPOWER-style answer is computed by the test), and `warnings` no longer reports them. Any difference from the sheet beyond the printed precision is either explained (documented as a known difference in the manifest and asserted at its measured size) or filed as a bead.
- [ ] **Step 2: Run** `$IN cargo test --test templates banshee` and the importer tests -> FAIL.
- [ ] **Step 3: Implement** the importer support, then generate `banshee-feeder1.yaml` with `$IN cargo run -q -- import-case <Feeder1Banshee.m>` (fetched with `gh api` into a fresh scratch directory; the case file itself is MIT and may be kept with its licence text in the manifest). Manifest source: both citations, MIT, "Copyright (c) 2016 Massachusetts Institute of Technology" (the EPHCC LICENSE.md). `try_first` uses real tag names.
- [ ] **Step 4: Run** the tests -> PASS.
- [ ] **Step 5: Commit** `git add` the files above, subject `feat(templates): banshee-feeder1 from the NREL GHOST / EPHCC benchmark, with importer shunts and baseMVA`.

---

### Task 7: README, studio.md and whole-set checks

Bead ferrofire-6zx.7. Needs Tasks 3 to 6 and 8.

**Files:**
- Modify: `README.md` (new "Templates" section before "Quick start"), `docs/studio.md` (the template list and table), `tests/templates.rs`

**Interfaces:** Consumes `templates::all()`.

- [ ] **Step 1: Failing tests** `readme_lists_every_template_with_its_licence` (each `name` and each `source.licence` string appears in `README.md`) and `studio_md_lists_every_template` (each `name` in `docs/studio.md`); plus `eleven_templates_ship` asserting the names `ieee9, ieee14, ieee13, ieee123, ieee8500, waterway, lock-and-dam, pump-station, quadruple-tank, tennessee-eastman, banshee-feeder1`.
- [ ] **Step 2: Run** `$IN cargo test --test templates readme studio_md eleven_templates` -> FAIL.
- [ ] **Step 3: Write** the README section: a table (name, category, form, source, licence, data), how to load (`ferrofire template list`, `ferrofire template new <name> <dir>`, studio "New from template", `POST /api/templates/{t}/new`, MCP `create_from_template`), how to fetch feeder data (`make ieee13-export ieee123-export ieee8500-export`, which need Docker and `ff-physics:22.04`), what EPANET Net1 and Kundur are waiting on (beads ferrofire-nlv, ferrofire-dy9).
- [ ] **Step 4: Run** `$IN cargo test --test templates`, then `make check` -> PASS; mutation on the changed `src/` files: write `.mutate.lock`, `$IN mutator src/templates.rs src/studio/workspace.rs src/studio/actions.rs src/studio/run.rs src/studio/http.rs src/studio/mcp.rs src/main.rs`, 0 survivors, remove `.mutate.lock`.
- [ ] **Step 5: Commit** `git add README.md docs/studio.md tests/templates.rs`, subject `docs(templates): README and studio.md template list with sources and licences`.
