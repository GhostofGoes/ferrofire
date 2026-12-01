# Guided lessons for studio (design)

Bead: ferrofire-du6. Branch: `lessons` (off templates c1081b3). Implementation waits until the templates branch has
landed its registry and manifest (`src/templates.rs`, `templates/<name>/template.yaml`, New from template).

## Intent

The user wants studio to be usable by people who are technical but not versed in the maths of modelling, the way
Factorio teaches a system you are not an expert in: show it, guide the learner to build it, let them experiment safely.
The user also asked for suggestions and autocomplete, an optional hook to an AI through the user's own API key, and
for the learner to be told whether their build matches a known system: "did we get the right benchmark answers, did we
find a way to improve". Lessons are written by an AI workflow from open papers and textbooks; later other people add
systems. This is a training aid for emulation and modelling, not ferrofire's main focus, so the scope stays small.

## How it works today (what this builds on)

- **Blocks.** `src/model/diagram/mod.rs` holds one static `REGISTRY` of 39 `BlockType`s (name, palette `group`, one-line
  `doc`, `ports` with direction `In|Out|Terminal` and kind `Signal|Electrical|Fluid`, `params` with a `ParamKind`). A
  `Diagram` (version 2: `dt`, `params`, `blocks`, `wires`, optional `publish`) is validated structurally, then `lower`
  turns it into the version 1 `Doc`: signal blocks into expressions and states, `power.rs` into one inline power-flow case
  (a wired input becomes a `power.drive` entry), `freq.rs` into ODE states (`system_frequency` reads every generator's
  `online`, set point and solved `p`; governor and AGC are first-order states), `fluid.rs` into nodes and head-difference
  links. The unchanged `Model::compile` runs the result. What a learner can read is the tags: `output` blocks publish by
  tag, power and fluid blocks expose `block.port` outputs.
- **Studio server** (`src/studio/`): one in-process workspace of diagrams, revisions, an `ops` edit language (add_block,
  connect, set_params, arrange, ...), and `actions.rs`: `validate`, `simulate {seconds, writes, tags}` (capped at 200,000
  steps), `tags`, `explain`. HTTP, SSE events and MCP are three faces over those, and a test keeps them equal.
- **Web** (`studio/web/src`): `Palette.tsx` (grouped chips, search, click or drag to add), `Canvas.tsx` and `BlockNode.tsx`
  (React Flow, issues drawn as a red outline), `Inspector.tsx`, `RunPanel.tsx` (simulate drawer), `store.ts` (state, one
  `ops` request per canvas action, only arrange has an Undo), `graph.ts` (`canConnect`, `connectOp`, `nextId`). The editor
  holds no block semantics; everything comes from the API.
- **Templates** (from the templates design): a registry of manifests plus model files shipped in the binary, loaded by
  New from template over studio, HTTP, MCP and the CLI; a `form: model` template is a run-only version 1 model with no canvas.
- No HTTP client for third parties exists in studio. `src/elastic` has a small HTTP/1.1 client over rustls (feature
  `elastic`); the tutor may reuse it rather than add a dependency.

## Goals

- A **lesson** is a challenge shipped as files in `lessons/<name>/`, next to `templates/`, and embedded in the binary.
  It has: a title and a plain-language goal; a start (empty, or a template, possibly with blocks removed); ordered steps
  that build from simple to complex; automatic checks per step; hints that get more specific each time asked; citations;
  and a reference solution.
- **A lesson never ships wrong.** One test (`tests/lessons.rs`) walks every lesson: each step's checks pass on the
  reference and fail on that step's start, and a final benchmark compares against the published number.
- A **Lessons panel** in studio: pick a lesson, run the steps, see green and red on the canvas, hints on demand,
  undo and reset to the start of the step, and a score.
- **Suggestions and autocomplete with no AI.**
- An **optional AI tutor** when the user supplies their own API key.
- **Authoring procedure**: a prompt and skill document in the repo that an agent follows to write a lesson from sources,
  including the self-check, so others can add systems.
- First set of four: one tank to the quadruple tank; IEEE 9-bus generator 3 trip; lock fill and empty; Banshee feeder 1.

## Non-goals

Live AI-generated lessons (option 2, rejected by the user). A game layer: points, levels, achievements, accounts, a
leaderboard (option 3, rejected). A lesson editor or publishing UI. Server-side learner progress. Providers other than
Anthropic in this round. Anything with hardware: lessons never drive an output.

## Anti-goals

- No lesson copies a textbook's or paper's prose or figures. Numbers and equations are facts and are cited; the words are
  ours.
- The tutor never builds for the learner unless they turn that on, and never sees the reference solution.
- The API key is never persisted into anything a learner could share.
- No lesson claims a number it did not read. Anything not found in a source read is marked `unverified`, and the panel
  shows that mark.

## Constraints

- Lessons use only what the engine can do today. Lesson 4 needs the Banshee template (bead ferrofire-6zx.8) and lesson 2's
  published number needs the verification work (bead ferrofire-3t2.8, WSCC9 trip at 59.66 Hz, ECEN667); both lessons
  build last and are marked unverified until those land.
- Lesson 4 is a run-only model (a feeder has no canvas). Its steps are observe-and-compare steps, not build steps.
  (Superseded: the Banshee template is `form: diagram`, so lesson 4 is observe-only on the diagram; run-only support is deferred, see plan task 8.)
- Existing models' bytes never change. A lesson that edits a template does so by ops over a copy.
- Studio holds no block semantics; the lesson runner follows the same rule: it asks the server.

## Approaches

1. **Option 1, chosen by the user: lessons as files, written ahead by AI, checked by a test.** Offline, free, reviewable,
   deterministic, and each claim has a citation a person can read.
2. Live AI-generated lessons. Rejected by the user: cost, nondeterminism, no review, wrong answers possible at run time.
3. A full game layer on top (progress, points, levels). Rejected by the user as out of scope.

Inside option 1, the orchestrator also weighed how a step is expressed. A step as a full snapshot per step is simple but
triples the files and drifts. A step as a list of the existing `ops` (the same edit language the canvas, HTTP and MCP
already use) means the reference solution is "the start plus every step's ops", each step's start is computed, and
"show" is just applying the ops. The ops form is the one in this design.

## What the user decided

Lessons are files next to templates, written ahead of time by an AI workflow from open papers and textbooks, cited. A
lesson is a challenge: starting diagram, plain-language goal, ordered steps from simple to complex (show, then guide the
learner to build it), automatic checks (simulate, assertions on tags, validate), graded hints, citations, reference
solution. A test proves each reference solution passes its own checks. Studio gets a Lessons panel with a step runner,
green and red on the canvas, safe experimentation (undo, reset to step start), and a score against the published
benchmark or the as-built reference, including "did you beat the reference" where there is an improvement goal.
Suggestions and autocomplete need no AI: blocks that fit the port you are on, and next-step suggestions drawn from how
templates are put together. An optional AI tutor panel appears when the user adds their own API key: it explains and hints
using the existing explain, validate and simulate tools; building for the learner is opt-in. The key stays on the user's
machine with the studio server, is never written into a diagram, bundle, log or lesson, and goes only to the provider the
user picked; default Anthropic with a current Claude model; others possible later. First set of about four as listed.
A repeatable authoring procedure in the repo. Keep the scope modest.

## The orchestrator's calls

1. **Layout: `lessons/<name>/lesson.yaml`**, with `deny_unknown_fields` like the template manifest, and a registry
   `src/lessons.rs` that mirrors `src/templates.rs` (same `include_str!` table, same "every directory is registered" test).
   Reason: one pattern to learn and one set of tests to copy.
2. **Steps are lists of existing `ops`.** Fields: `title`, `say` (what and why, plain words), `show` (ops applied when the
   learner asks "show me" or on a demo step), `checks`, `hints` (three levels: a nudge, where to look, the exact thing),
   `learn` (one or two sentences on the intuition). Reason: no new edit language; the self-check replays them.
3. **Checks are data, evaluated by the server.** Kinds: `validates`; `has_block {type, min?}` and `wired {from_type.port,
   to_type.port}` (structural, independent of ids, so a learner's names do not break them); `simulate {seconds, writes?}`
   followed by `assert {tag, stat, op, value, tol?}` where `stat` is `final | min | max | mean_last(s) | settle_s(band)`.
   Each check has a `text` shown to the learner, optional `blocks` to colour on the canvas, and `source` when its number
   comes from a paper. Reason: a green or red per check gives the "what works, what does not" the user asked for, and the
   server already owns simulate and validate.
4. **Learner ids.** Steps that need a tag (`level1`, `hz`) name the id or tag in the `say` text and in the start diagram;
   checks use those names. Reason: simplest, honest, and the step text is where a novice looks.
5. **Self-check test.** For each lesson and step: the reference (start plus ops up to this step) passes all checks; the
   step's start fails at least one check (no vacuous check); a benchmark check is within its stated tolerance of the
   published number; every `source` is non-empty or `unverified: true`; a lesson with an `improve` goal carries an `improved`
   op list that the test shows beats the reference. Reason: "no lesson ships broken or with a wrong answer", and a check that
   always passes teaches nothing.
6. **Score.** A lesson ends with `score {metric (a tag stat), better: lower|higher, published?: {value, tol, source},
   reference: computed}`. The panel shows: yours, reference, published (with its citation and any `unverified`), and "beat
   the reference" only when yours is better than the reference by more than the numeric noise (a stated margin). Reason:
   compare to the as-built system, as the user asked, and never claim an improvement within rounding.
7. **Learner's work is an ordinary diagram** named `lesson-<name>` in the workspace, edited with the ordinary canvas. The
   panel stores nothing on the server except that diagram. Progress (current step, hints used) lives in the browser's
   `localStorage`. Reason: no new server state, nothing to migrate, and the diagram is shareable.
8. **Undo and reset.** Studio gets a general undo stack for the lesson diagram (the diagram before each accepted edit,
   restored with `replace_diagram` and the current `base_rev`), plus Reset to step start (the computed start of the step).
   Reason: only arrange has Undo today; safe experimentation needs both.
9. **Hints reveal slowly.** The panel asks for hint 1, 2, 3 in turn; "show me" (apply the step's ops) is a fourth,
   confirmed action and counts against nothing (no points). The reference solution is served only through "show me".
10. **Highlighting.** Check results come back as `[{id, text, ok, blocks, detail}]`; the canvas draws `blocks` of passing
    checks green and failing ones red, beside the existing issue outline. Reason: reuse the issue path in `BlockNode.tsx`.
11. **Suggestions.** (a) Port-aware palette: with a block or port selected, or while dragging a wire, the palette marks
    chips that `canConnect` accepts (the function exists in `graph.ts`) and sorts them first. (b) Next-step suggestions: a
    table built when the server starts from the shipped templates and lessons, "after a `<type>` people wire `<type>.<port>`
    to ...", ranked by count, served by `GET /api/suggest?type=&port=`. (c) Autocomplete in text params uses the names the
    engine already knows (params, the block's inputs, published tags). No model, no network. Reason: matches "no AI".
12. **Tutor placement.** The tutor lives in the studio server, not the browser. The browser asks `POST /api/tutor`; the
    server calls the provider. Reason: the key never reaches the page, and the tutor calls the same action functions as HTTP
    and MCP.
13. **Key handling.** The key is entered in the browser once (over loopback only; a non-loopback `--listen` refuses to
    accept it), kept in server memory, or read from `FERROFIRE_AI_KEY` at start. It is never returned by any route, never
    in an event, a diagram, a bundle, a lesson, a log line or an error message (errors are scrubbed before they leave the
    provider module), and is sent only to the provider's API host in an `x-api-key` style header. A test greps every route's
    output and the log for a sentinel key. Not persisted to disk in this round (follow-up bead if wanted).
14. **Provider and model.** One provider, Anthropic, behind a small trait so a second is a drop-in. Default model for hints
    and explanations: `claude-haiku-5-5` (short answers, many calls, cheapest of the two). When the learner opts into
    "build for me", `claude-sonnet-5-5` (tool use that edits a diagram needs the stronger model). Both are the user's names;
    availability and prices are unverified here, and the builder checks them against the Claude API docs before coding.
    The model is a setting, not a constant.
15. **What the tutor sees.** The system prompt (written ahead, in the repo), the lesson text up to the current step, the
    learner's diagram, and tool results. Read tools only: `validate`, `simulate`, `explain`, `tags`, `get_diagram`. Edit
    tools exist only while "build for me" is on and go through the same `ops` path with `base_rev`, so Undo works. Not the
    reference solution. The panel says, before the first call, that the diagram and chat go to the chosen provider.
16. **No new HTTP dependency.** Reuse the HTTP/1.1 over rustls client in `src/elastic`, behind the existing `studio` plus
    `elastic` features, or the builder finds a smaller way; a new crate needs a reason written in the plan.
17. **Authoring doc.** `docs/lessons/authoring.md`, a prompt an agent follows end to end: pick a system, find open sources
    and read their licence, extract each number with its page or table and mark the rest unverified, build the reference with
    the studio MCP tools, write steps and three hint levels, write checks, run `cargo test --test lessons`, record the
    result. It states the paraphrase rule and the "fails before, passes after" rule. Reason: the user wants others to add
    systems; the test is what makes that safe.
18. **The four lessons**, in this build order: (1) tank to quadruple tank (start empty; Torricelli outflow closed form; add
    a second tank; two pumps with the valve split gamma; compare steady heights to Johansson 2000 p. 457; improve: a PI loop
    that settles faster than the reference); (2) lock fill and empty (start `lock-and-dam`; fill within a time, the vessel
    passes, volume conserved; score is cycle time against the as-built run, no published number); (3) IEEE 9 gen 3 trip
    (start `ieee9`; observe the drop, then add or tune governor droop; score settling frequency against 59.66 Hz,
    unverified until bead 3t2.8 lands; improve: AGC restores 60 Hz); (4) Banshee feeder 1 (run-only, observe and compare
    node voltages with the published comparison; after bead 6zx.8). The builder may swap 2 and 3 if the verification branch
    lands first.
19. **Quadruple-tank honesty.** The templates design found that Johansson's tank 3 at P- is 4.7 percent off its own printed
    data. The lesson says so and uses that bound; it does not hide it, and does not loosen it.
20. **Scope guard.** One new Rust module for lessons, one for suggestions, one for the tutor; one new web panel set. If the
    tutor grows past a small file, it is cut, not the lessons.

## Left to the builder

Exact YAML field spellings (this design names the shape, not every key); the wording of lesson text, hints and the tutor
system prompt; how many steps each lesson has (aim for 5 to 8); the settle-band and margin numbers (state each with its
reason); where the suggestion table is cached; the Lessons panel layout; whether the lesson runner is a drawer or a side
tab; the key entry UI; an order of work, with a suggested split: (a) schema, registry, checks, `tests/lessons.rs`, CLI
`ferrofire lesson check` and lesson 1; (b) HTTP and MCP routes, Lessons panel, undo and reset; (c) suggestions; (d) tutor;
(e) lessons 2 to 4; (f) authoring doc. Each part has its own bead.

## Builder questions, settled

Answers to the builder check. Entries marked "orchestrator's call" are minor choices a builder would make anyway; each
gives its reason. No question needs the user.

**Answered by the request, the approval or the code**

- Templates dependency. Implementation waits for the templates registry and manifest (the approval says so). Part (a)
  builds on the templates branch once it lands; no stub of the registry. Lesson 1 (empty start) is the first built;
  lessons 2 to 4 need their templates (`lock-and-dam`, `ieee9`, Banshee) and the blocking beads (3t2.8, 6zx.8).
- Models: the names `claude-haiku-5-5` and `claude-sonnet-5-5` are checked against the Claude API docs at build time;
  if one is wrong the doc's setting default changes to the current id and the plan notes the deviation. The model stays
  a setting (call 14).
- No new HTTP dependency (call 16): reuse `src/elastic`, tutor cfg-gated on `studio` plus `elastic`.
- Quadruple tank (call 19): the 4.7 percent bound for tank 3 at the P- point is used as printed and stated in the step
  text. Other tanks use a tolerance measured against the printed data, pinned when the templates data lands; never
  loosened to make the test pass.
- Commits: one commit per PR, parts (a) to (f) as stacked PRs (global rule), no push until asked.

**Orchestrator's call (minor)**

- Routes: actions in `actions.rs` named `lessons_list`, `lesson_get`, `lesson_check`, `lesson_show`, `lesson_reset`,
  `lesson_score`, exposed on HTTP, SSE and MCP so the existing parity test covers them. The reference is reachable only
  through `lesson_show`. Reason: one action layer is how studio already keeps the three faces equal.
- Check semantics. `op` is one of `lt le gt ge eq approx`. `tol` is absolute unless written with a `%` suffix.
  `settle_s(band)`: the last time `|x - final| > band * |final|` (absolute band when `|final|` is near zero), 0 if never
  outside. `mean_last(s)` is the mean over the final `s` seconds. Defined in the schema comments. Reason: any one
  definition is fine if written down once and tested.
- Observe steps: a step may set `kind: observe`; it is exempt from "start fails at least one check" but must pass on the
  reference and carry a source or `unverified`. All other steps keep the strict rule.
- Run-only model lessons (lesson 4): no ops, no canvas highlight; checks are simulate plus assert on the model file via
  the template loader and the panel shows a results table. Built last, once the Banshee template exists.
- `improved`: an op list applied after the final step's reference. Margin is per lesson in `score` (relative fraction,
  default 1 percent); the test requires `improved` to beat the reference by more than the margin.
- Undo: client-side in `store.ts`, lesson diagram only, 50 deep, in memory, pre-edit snapshot pushed before each
  accepted edit (tutor edits too) and restored with `replace_diagram` at the current `base_rev`.
- Reset to step start restores the learner's own snapshot taken when the step began (browser state); with none, it falls
  back to the computed reference start behind a confirm. Reason: do not silently overwrite the learner's work.
- Ids: only `assert` tags are name-bound. A missing tag is a failed check with detail "tag X not published", never an
  API error. `has_block`, `wired`, `validates` stay id-free.
- Suggestion table: count only version 2 diagrams (templates with a diagram plus each lesson's reference); skip run-only
  models; cache in memory on first request.
- Autocomplete: extend `GET /api/suggest` with `?kind=param&diagram=&block=&param=` returning params, input names and
  published tags, expression-type params only; same action on MCP.
- Key handling: accepted only when the bound `--listen` address is loopback and the peer address is loopback (not the
  Host header; rebinding can forge it). `POST /api/tutor/key` (body never logged), `DELETE` clears, `GET` returns only
  `{configured: bool}`. The sentinel-grep test covers these routes.
- Tutor transport: non-streaming, one tool-use loop capped at 8 rounds with a `max_tokens` limit; reuse the elastic
  client if it does chunked bodies, else add the minimum. Streaming only if it stays small (call 20).
- Sources: per-source struct `{cite, locator, licence?, unverified?}`; checks and `score.published` reference one by key.
  The panel shows the unverified mark at the check and on the score line.
- CLI: `ferrofire lesson check [name]` runs the same function as `tests/lessons.rs`, prints a per-step table, `--json`
  for machine output, exit 1 on any failure; no name checks all lessons.
