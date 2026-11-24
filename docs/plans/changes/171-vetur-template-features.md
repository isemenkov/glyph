# Change 171 Implementation Plan — Vetur interpolation errors off

In a Vue 2.6 `.vue` file served by Vetur's `vls` (change
[122](122-vue.md)), Glyph's built-in settings turn on
`vetur.experimental.templateInterpolationService` (since change 122),
which gives hover, go to definition, completion and references for
template expressions. With the service on, Vetur also checks template
expressions against the component's type and reports every
`mapGetters` / `mapActions` / `mapState` name used in the template as
`Property 'x' does not exist on type 'CombinedVueInstance<…>'`: it
cannot type Vuex's helpers, and Vuex is in most Vue 2 projects. The
maintainer asked for the Vue 2 template to work, as core functionality.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [config.md](../../architecture/config.md#languagestoml) (the
`vue` row and its servers), change [122](122-vue.md).

## Scope recap

In scope (`crates/glyph-config/src/default_languages.toml`, the `vls`
entry's `initialization-options.config.vetur`):

- `validation.interpolation = false`; the other validations
  (`template`, `templateProps`, `style`, `script`) stay on.
- A test pinning the template service on and the validations, so the
  template features cannot be lost by an edit of the options.

Out of scope: the server's project root (change
[172](172-server-roots.md), which also decides whether template hover
answers in nested apps); Vetur's go to definition on a folder import
such as `'../skeleton'` resolving to `index.vue`, which fails inside
Vetur (`Cannot read properties of undefined (reading 'getFullText')`)
for any root; Volar's settings; a config key for the check.

## Sources of truth

- Probe of `vls` 0.8.5 (Arch `/usr/bin/vls`, bundled TypeScript 4.9.5)
  on a Vue 2.6.12 project over stdio: with the service on, hovers typed
  and definitions found (handler → its method,
  `externalLinks.header.bonusSystemDetailsLink` → the config file's
  line), plus 12 false interpolation errors, one per Vuex getter use.
- `vls` 0.8.5 source (`dist/vls.js`): `initializationOptions.config`
  is merged over Vetur's defaults (`getVLSFullConfig`) and stays in
  force while the client sends no `workspace/didChangeConfiguration`,
  which Glyph does not; so the built-in options are what Vetur uses.
- Vetur's settings (`vetur.experimental.templateInterpolationService`,
  `vetur.validation.interpolation`), VS Code extension defaults: the
  service off, so VS Code users get neither template features nor
  interpolation errors by default.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's answer |
| Template service | Stays on, now pinned by a test | Template is most of a `.vue` file; without it Vetur gives no hover or navigation there |
| Interpolation validation | Off | Every Vuex helper name is a false error; Vetur users in VS Code have no interpolation errors by default, so nothing they had is lost |
| Other validations | Unchanged | They do not depend on the service and report real problems |
| Version | Next patch, untagged | Fix to built-in defaults; no key, command or binding changes |

## Files created / modified

- `crates/glyph-config/src/default_languages.toml` (`vls` options).
- `crates/glyph-config/src/languages.rs` (test of the options).
- `docs/architecture/config.md` (`vue` paragraph), `CHANGELOG.md`,
  root `Cargo.toml` version, `docs/roadmap.md` row.

## Phase A — Setting, test, `make ci`

Set `interpolation = false`, extend the built-in Vue test to read the
`vls` entry's options and check
`vetur.experimental.templateInterpolationService == true`,
`vetur.validation.interpolation == false` and the other validations
`true`. Docs, changelog, version. `make ci`.

## Tests

- `glyph-config`: built-in `vls` options carry the service on,
  interpolation off, the other validations on.
- Manual: in a Vue 2.6 project with Vuex, template hover and go to
  definition answer, no interpolation diagnostics.

## Definition of done

- No Vuex false errors from `vls`; template features unchanged.
- `make ci` green.
- Version next patch in root `Cargo.toml`; `CHANGELOG.md` entry under
  Fixed; roadmap row and status filled; `config.md` updated.

## Open risks to watch during implementation

- Real template errors (a prop name typo) are no longer reported;
  recorded as the trade-off above.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Done in 0.11.28. Rewritten before implementation: the first version
assumed the template service was off in the built-in settings; it has
been on since change 122, so only the interpolation check and the test
remained.

Manual probe, `vls` 0.8.5 with the built-in options on a Vue 2.6 app
with Vuex (a layout component spreading `mapGetters` and `mapActions`):
with the check on, 5 errors, all false, covering the helper names and
also the component's own computed property and method, since the
spreads collapse the computed and methods types to `Record<never,
any>`; with the check off, none. Data names hover typed and go to
definition answers; helper, computed and method names in such a
component hover `any` with no definition, a Vetur limit. Hover answers
in 5–100 ms after the first (about 1 s).

| Deferred | Why | Where it would go |
|---|---|---|
| Interpolation errors without Vuex false positives | Vetur cannot type Vuex helpers; would need typed stores or a filter per message | A later change, if asked |
| Go to definition on folder imports in Vetur | Vetur bug, any root | Upstream Vetur |
| Typed computed and method names in components using Vuex helpers | Vetur types the spread as `Record<never, any>` | Upstream Vetur, or Volar after a move to Vue 2.7 |
