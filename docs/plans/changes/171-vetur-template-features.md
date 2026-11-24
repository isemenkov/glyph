# Change 171 Implementation Plan — Vetur template features

In a Vue 2.6 `.vue` file served by Vetur's `vls` (change
[122](122-vue.md)), hover and go to definition return nothing for
every name in `<template>`: props, events, handlers, data and computed
names, member chains such as `externalLinks.header.link`. Vetur answers
in templates only with `vetur.experimental.templateInterpolationService`
on, and Glyph's built-in settings leave it off. The maintainer asked
for the template to work, as core functionality.

Roadmap row: [change requests](../../roadmap.md#change-requests).
Builds on [config.md](../../architecture/config.md#languagestoml) (the
`vue` row and its servers), change [122](122-vue.md).

## Scope recap

In scope (`crates/glyph-config/src/default_languages.toml`, the `vls`
entry's `initialization-options.config.vetur`):

- `experimental = { templateInterpolationService = true }`: hover, go
  to definition, completion and references for template expressions.
- `validation.interpolation = false`: with the service on, Vetur
  reports every `mapGetters` / `mapActions` / `mapState` name used in
  the template as `Property 'x' does not exist on type
  'CombinedVueInstance<…>'`, since it cannot type Vuex's helpers. Vuex
  is in most Vue 2 projects, so the check is off; the other validations
  (`template`, `templateProps`, `style`, `script`) stay on.

Out of scope: the server's project root (change
[172](172-server-roots.md)); Vetur's go to definition on a folder
import such as `'../skeleton'` resolving to `index.vue`, which fails
inside Vetur (`Cannot read properties of undefined (reading
'getFullText')`) for any root; Volar's settings; a config key for the
check.

## Sources of truth

- Probe of `vls` 0.8.5 (Arch `/usr/bin/vls`, bundled TypeScript 4.9.5)
  on a Vue 2.6.12 project over stdio, every name of one component's
  template and script: all template hovers empty with the current
  settings; with the service on, hovers typed and definitions found
  (handler → its method, `externalLinks.header.bonusSystemDetailsLink`
  → the config file's line), plus 12 false interpolation errors, one
  per Vuex getter use.
- Vetur's settings (`vetur.experimental.templateInterpolationService`,
  `vetur.validation.interpolation`), VS Code extension defaults: the
  service off, so VS Code users get neither template features nor
  interpolation errors by default.

## Decisions

| Decision | Proposal | Why |
|---|---|---|
| Experiment or core | Core | Maintainer's answer |
| Template service | On | Template is most of a `.vue` file; without it Vetur gives no hover or navigation there |
| Interpolation validation | Off | Every Vuex helper name is a false error; Vetur users in VS Code have no interpolation errors by default, so nothing they had is lost |
| Other validations | Unchanged | They do not depend on the service and report real problems |
| Version | Next patch, untagged | Fix to built-in defaults; no key, command or binding changes |

## Files created / modified

- `crates/glyph-config/src/default_languages.toml` (`vls` options).
- `crates/glyph-config/src/languages.rs` (test of the options).
- `docs/architecture/config.md` (`vue` paragraph), `CHANGELOG.md`,
  root `Cargo.toml` version, `docs/roadmap.md` row.

## Phase A — Settings, test, `make ci`

Set the two keys, extend the built-in Vue test to read the `vls`
entry's options and check `vetur.experimental.templateInterpolationService
== true` and `vetur.validation.interpolation == false`. Docs,
changelog, version. `make ci`.

## Tests

- `glyph-config`: built-in `vls` options carry the two values; the
  other validations stay `true`.
- Manual: the probe against the project above, template hover and go
  to definition answer, no interpolation diagnostics.

## Definition of done

- Template hover and go to definition answer from `vls`; no Vuex false
  errors.
- `make ci` green.
- Version next patch in root `Cargo.toml`; `CHANGELOG.md` entry under
  Fixed; roadmap row and status filled; `config.md` updated.

## Open risks to watch during implementation

- The service costs Vetur time on large templates (it builds a
  virtual file per template). Watch hover latency in the probe.
- Real template errors (a prop name typo) are no longer reported;
  recorded as the trade-off above.

## Deviations

| Planned | Implemented | Why |
|---|---|---|

## Status

Planned.

| Deferred | Why | Where it would go |
|---|---|---|
| Interpolation errors without Vuex false positives | Vetur cannot type Vuex helpers; would need typed stores or a filter per message | A later change, if asked |
| Go to definition on folder imports in Vetur | Vetur bug, any root | Upstream Vetur |
