# Studio browser tests: a Playwright suite over every UI path, and `make gallery`

Bead: `ferrofire-av1`. Status: approved approach, design for the builder. Date: 2026-11-29 (file dated with the
design series). Base: v2026.11.29 (`fc783d1`).

## Intent

A change to the studio editor should fail a browser test, not wait for the user to notice. Today `studio/web` has 14
Playwright tests in `e2e/` (editor, live, water, layout, hardware) beside the vitest unit tests, but whole paths are
untested in a browser: import, a timed simulate, bundling, palette search, inspector edits, four of the five Arrange
layouts. The user also wants sharp screenshots of every view on demand, so a look at the editor needs no hand-run
script. The user asked for the tests when the release was cut ("once we cut the release we can start up the playwright
tests"); the release is cut.

## How it works today

The editor is React with `@xyflow/react`, built by `make web` into `studio/web/dist` and embedded in the binary by
the next cargo build. It talks to the studio over the JSON API in `src/studio/http.rs` (`GET /api/blocks` for the
palette, `/api/diagrams/{name}` plus `/ops` for edits, `/simulate`, `/bundle`, `/import`, `/run`, `/run/writes`,
`/hardware/check`) and the `/api/events` stream, which also carries edits made by MCP agents. The palette
(`Palette.tsx`) groups the registry by `group` (power, frequency, control, signal, water, hardware) and filters on block
name and doc text; a click adds a block, a drag drops one. The inspector (`Inspector.tsx`) edits params, each field
labelled by param name. `RunPanel.tsx` is the simulate form (Seconds, `+ write` rows with Write time/tag/value, a tags
list, plots); `LivePanel.tsx` is the live run with a switch or number field per writable tag.

`make web-e2e` builds the editor, builds the release studio in the `ff-rust` container, starts it as container
`ff-e2e` on `127.0.0.1:17654` with token `e2e` and a scratch models directory (copies of `ieee9` and `lock-and-dam`),
and runs `npx playwright test` on the host in Chrome (`channel: "chrome"`, 1600x1000, one worker because every spec
shares one studio). `helpers.ts` has `openEditor`, `pick`, `node`, `handle` and `stopRun`; `hardware.spec.ts` starts
`fake_t4.pl`, a Modbus stand-in on loopback. `make check` needs neither Node nor Chrome and must stay that way.

## Goals

1. One spec file per UI path, extending the existing suite and harness: import, simulate with timed writes, bundle,
   live run with control writes, water blocks, Arrange (one-line, flow, geographic, subsystem, force) each with undo,
   Hardware mode, palette search, inspector edits, theme.
2. An axe check on each main view and keyboard reachability of the main controls.
3. `make gallery`: sharp PNGs of every main view and element crops, in dark and light, in `target/gallery/`.
4. Deterministic tests: each wait is on an event or UI state.

## Non-goals

- A CI job for `web-e2e` (follow-up bead).
- Specs for UI on unmerged branches: templates dialog, ladder dialog, lessons panel, ibr palette blocks. One follow-up
  bead each, added when its branch merges.
- Visual-regression diffing of screenshots; the gallery is for looking, not asserting.
- Other browsers than the host's Chrome.

## Anti-goals

- No test touches real hardware. Hardware specs use the fake T4 on 127.0.0.1 only and are never armed against a real
  device.
- No fixed sleep as the only synchronisation, and no retry setting used to hide a flake.
- No existing test bound loosened, no test skipped.
- `make check` gains no Node or Chrome dependency.

## Constraints

- Playwright runs on the host; the studio runs in the container; the token is `e2e`.
- Specs share one studio and models directory, so each spec restores what it changes (the existing `afterEach` with
  `stopRun`, diagrams created by a spec removed by it).
- The axe package must pass `npm run licenses` (MIT, ISC, Apache-2.0, BSD or 0BSD only; `@axe-core/playwright` is
  MPL-2.0 per its published metadata, unverified here: the builder checks it, and if it fails the allow-list or the
  check does not pass, reports before choosing another way).
- The gallery script in the scratch directory (`.../scratchpad/shots/gallery.mjs`) is a seed to read, not to modify.

## Approaches considered

1. **Extend the existing suite and harness (chosen).** One new spec per path under `studio/web/e2e/`, the same
   `web-e2e` container, helpers grown in `helpers.ts`. Least new machinery; the 14 tests stay as they are.
2. A separate Playwright project with its own server. More isolation, but two harnesses to keep alive and a second
   studio build; nothing needs the isolation.
3. Component tests (Playwright CT or more vitest). They already exist as vitest and miss what the browser adds: real
   layout, drag, the event stream, Chrome.
4. Gallery as a Playwright spec. It would run in every `web-e2e`, make screenshots part of pass/fail, and slow the
   suite; a separate script run by its own make target keeps them apart.

## Decided by the user

- Playwright over the UI on main, one spec file per UI path, in the existing suite and `make web-e2e` harness
  (release studio in the container on 127.0.0.1, Playwright on the host in Chrome).
- The paths listed in goal 1, and for Hardware mode only the fake T4 on 127.0.0.1.
- An axe check on each main view (`@axe-core/playwright`, licence checked by `npm run licenses`) and keyboard
  reachability of the main controls; real violations are fixed in the UI if small, else filed as beads.
- `make gallery` writes 2x `deviceScaleFactor` PNGs at 1600x1000, dark and light, of each main view plus crops of the
  canvas, inspector, run panel and plots, into `target/gallery/`, seeded from the scratch `gallery.mjs`.
- `web-e2e` stays outside `make check`.

## Calls by the orchestrator

- Specs for unmerged-branch UI are follow-up beads, not stubs: a test of UI that is not on main cannot run.
- Gallery is its own script and target, not a spec: screenshots should not decide pass or fail.
- Gallery reuses the `web-e2e` server startup (same container, token and models) instead of a second harness: one
  way to start the studio.
- Waits are on events or UI state: the seed's `waitForTimeout` calls become `expect`/`waitFor` on the thing being
  waited for (a plot drawn, a `.pill.live`, a node's position) because the task requires determinism.
- Small axe violations are fixed in the same change as the spec that finds them, so the check lands green; larger ones
  become beads with the spec asserting the rest.

## Left to the builder

- Spec file names and the exact selectors, following the labels already in the components.
- How `web-e2e` and `gallery` share the server start (a make variable, or a target both call).
- Which fixtures the import, bundle and geographic specs use (a small case text in the spec; `coords` for geographic).
- Whether the bundle spec checks the download link only or the downloaded file's header (it must not execute it).
- How the gallery waits for the live run's values before the screenshot (a tag value above zero, not 35 seconds).
- The axe rule set (default, with any disabled rule named and justified in the spec).
- Updating `docs/studio.md` with `make web-e2e` and `make gallery`.

## Settled by the orchestrator (builder questions)

Answered by the request, approval or code:

- Theme: `App.tsx` drives `colorMode` from state, follows `prefers-color-scheme` on first load, and the toggle persists
  across reload (existing `editor.spec.ts` "dark mode" test). Playwright contexts are fresh per test, so no leak. The
  theme spec covers only what that test does not (the document's theme attribute or class, both directions); the gallery
  sets a theme by clicking "Toggle theme" and asserting the resulting background, not by `colorScheme` alone.
- Arrange menu on main has six items (One-line, Layered left to right, Layered top to bottom, Process flow, By
  subsystem, Force-directed) plus a coords checkbox for geographic. `layout.spec.ts` already tests one-line with undo
  and the subsystems boxes. New specs cover the rest, each with undo; the two layered variants share one parametrised
  test.
- Existing spec files: never edited. Missing cases go in new files named for the path (`import`, `simulate`, `bundle`,
  `palette`, `inspector`, `arrange`, `a11y`, `theme`, `live-writes`); `helpers.ts` may grow. No existing assertion
  changes.
- Licence: install `@axe-core/playwright` as a devDependency and run `npm run licenses`, which uses `--production`, so
  devDependencies (as `@playwright/test` already is) are not checked. If it passes, proceed. If it fails, stop and
  report without editing the allow-list.
- Commit: the builder commits on branch `e2e` (never pushes), as the task rules say. Proof is `make web-e2e` green three
  times in a row; an environment gap is reported, not worked around.

Orchestrator's calls (minor; reasons given):

- Gallery and `web-e2e` are mutually exclusive (same port and container). The start/wait/stop moves into shared make
  targets (`e2e-up`, `e2e-down`) both call; gallery stops the container on exit and works on the scratch copies in
  `/tmp`, so the real models are untouched. Reason: one way to start the studio, no cross-kill.
- Gallery script lives at `studio/web/e2e/gallery.mjs` (plain node, outside `testDir`'s `*.spec.ts` match), copied from
  the seed and importing nothing from the specs if that needs a TS build step; the seed stays untouched. Reason: the
  scratchpad can vanish, and `make gallery` must work from the repo.
- Gallery views: ieee9 one-line, ieee9 inspector, ieee9 load-step simulate with plots, lock-and-dam, lock-and-dam live,
  hardware dialog. Each in dark and light, named `<n>-<view>-<theme>.png`. Crops use element locators (canvas,
  inspector, run panel, plot), not pixel clips. The axe spec uses the same view list.
- Waiting: a bounded `expect.poll` or `toPass` on DOM or API state (node transform stable over two reads, plot canvas
  non-blank, tag text above zero, `.pill.live`) counts as event-based. Only an unconditional `waitForTimeout` is
  banned, and poll timeouts stay below the 60 s test timeout. Reason: some states have no event.
- Axe: "small" means a one-file change of about 10 lines (aria-label, contrast token, role). Larger violations get a
  bead, and the spec excludes that rule id with a comment naming the bead; each exclusion is named and justified.
  Never a blanket disable.
- Bundle: wait for the download response, read the first bytes of the file, assert the expected header (per
  `actions::bundle`) and a non-empty size, never chmod or run it. Delete nothing the studio wrote outside the scratch
  directory.
- Import: inline a minimal 3-bus case in a format `POST /api/import` accepts (builder reads `actions::import` for the
  formats), upload through the UI file input under a unique name (`imported-e2e`), and delete it through the API in
  `afterEach`.
- Keyboard: controls in scope are the diagram select, Arrange, Simulate/Run, Live, Hardware, theme toggle and palette
  search. Assert each is reachable by Tab within a fixed number of presses and that the activatable ones open their
  panel on Enter. Canvas nodes are pointer-driven and out of scope.

User's questions: none.
