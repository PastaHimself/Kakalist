# Agent guide

Kakalist is a YouTube Music client for Android, desktop and iOS.

## Setup and verify

- On a fresh checkout: `git submodule update --init --recursive`, then `./scripts/setup-hooks.sh`. The hooks are enforced: `.githooks/commit-msg` rejects non-Conventional-Commit subjects; `.githooks/pre-commit` runs `git diff --cached --check` and validates staged strings XML.
- Java: Eclipse Temurin 25.0.5.1+ with the `ADOPTIUM` vendor, including the IDE Gradle JVM. Gradle and desktop packaging reject older Java 25 updates because of CVE-2026-114938. Details and Android SDK setup: [development.md](docs/development.md).
- Build and check affected code before requesting review. Fix failures you introduce; report unrelated blockers without expanding scope:
  - Android: `./gradlew :androidApp:assembleDebug :androidApp:lintDebug`
  - Desktop: `./gradlew :desktopApp:build :shared:desktopTest`
  - Lint and format: `make lint` / `make format` (`ktlintCheck` / `ktlintFormat`); format all changed Kotlin before review.
  - iOS: needs macOS with Xcode. See [checks.md](docs/checks.md) for per-platform commands and [tests](#tests) for the live YouTube test policy.
  - Documentation-only edits need a link check and `git diff --check`, not an app rebuild.
- After pushing, check the PR's CI jobs. A failing job is a real result: fix it, or report the job, failing step and log excerpt. Do not describe a failing or unfinished job as passing, absent or irrelevant, even when the failure comes from the base branch.

<a id="modules"></a>

## Workspace layout

| Module | Work here for |
| --- | --- |
| `androidApp` | Android UI, lifecycle and playback integration. |
| `desktopApp` | Desktop UI and application integration. Kotlin is in `src/jvmMain/kotlin/`; resources belong in `src/desktopMain/resources/`. |
| `iosApp` | Swift/Xcode host. Shared iOS Kotlin is in `shared/src/iosMain/`. |
| `shared` | Reusable logic and UI in `commonMain`, JVM HTTP/SABR in `jvmSharedMain`, desktop FFmpeg in `desktopMain`. |
| `listenTogetherProto` | JVM protobuf generation. Models and codecs live in `shared`. |
| `metroproto` | Upstream protobuf schema submodule. Do not modify it here; coordinate schema changes in its own repository. |
| `opusDecoder` | Vendored Media3/libopus JNI decoder. `buildOpusJni` is cacheable and builds ARM ABIs only; it needs its `libopus` submodule for native builds. |

InnerTubeX is an external dependency maintained in a separate repository.

Other directories: `rust/` (desktop and player Rust crates), `benchmarks/`, `packaging/`, `scripts/`, `fastlane/`, `aur/`, `flatpak/`, `skills/unslop`.

## One task per PR

- Keep each PR to one task or issue. Include all affected callers, platforms, strings and documentation needed to complete it; leave unrelated features, refactors, formatting, dependency updates and opportunistic fixes out. Inspect the complete diff against the remote base before publication.
- Agree on separate changes for independent goals before implementing them. Ask about unclear behavior; do not invent requirements.
- Before starting and before publishing, check the canonical issue and related PRs, including cross-repository references, for assignments and existing efforts. Do not take over assigned work or duplicate an existing implementation; report unclear overlap with links.
- Check `git status` first. Preserve existing work and attribution, provenance and license notices; never stage, revert, alter or format another contributor's work or unrelated files.
- Do not commit, push, open a PR, merge or rewrite history without explicit human approval. Do not change `appVersion` unless release work is explicitly authorized.
- Never force push to `main`. On other branches, use `--force-with-lease` when an authorized history rewrite requires a force push.
- Prefer a PR over a direct push to the target branch, including when write permissions allow direct pushes. Permission to write is not permission to bypass review.
- Never merge a draft PR. Before merging any PR, confirm it is marked ready for review and its author is not still working on it.

## Rejected features

Do not propose or implement these additions:

- Liquid Glass UI.
- Other streaming services as music-playback backends.
- Google Play Store publication or distribution support.
- Comment sections.
- YouTube Shorts.
- Music alarms.
- New-music notifications.
- Multiple queues.
- Listen Together profile pictures taken directly from local storage without uploading them.
- Tizen TV support.
- A web/browser client.
- Audio visualizers.
- Custom app icons.

Explain this policy and ask for a maintainer decision before coding a rejected feature. Do not delete existing functionality. Playlist imports, artwork and scrobbling are separate from streaming backends.

## Code rules

- DEFAULT (Standard) player seek bars must use the stock Material 3 `Slider`; never replace or restyle its thumb or track or change its dimensions. Passing the player palette through `colors` is the only allowed customization.
- Read the connected code and its callers first. Reuse existing components and patterns. Fix shared causes in shared code.
- Use proper `import` statements; never write inline fully qualified class names such as `com.metrolist.shared.viewmodels.UserPlaylist`. Comment only non-obvious reasons.
- Do not introduce placeholder values, hardcoded fallback strings or workaround hacks. If a value depends on configuration, resolve it properly from settings or resources, and preserve validation and error handling.
- Define preference keys in `PreferenceKeys.kt`; access them through `Settings.shared.<name>`.
- On Android, use `stringResource()`, `colorResource()` and `painterResource()`, not `LocalContext.current` for lookups. Use `LocalResources.current` for direct access. Add `ExperimentalMaterial3Api` or `ExperimentalMaterial3ExpressiveApi` opt-ins when required.
- Desktop Home must exclude library/local-only sections and `FEmusic_library*` browse IDs. Personalized API recommendations and Speed Dial are allowed.
- Keep Listen Together's upstream schema, JVM generation, shared models and both codecs synchronized, including `PortableMessageCodec`. Follow [listen-together.md](docs/listen-together.md#protocol). Do not replace shared models with generated JVM types.

## Strings and locale

- Never hardcode user-facing Kotlin text. Add English to `shared/src/commonMain/composeResources/values/strings.xml` and access it via `stringResource(Res.string.<key>)` or `pluralStringResource(Res.plurals.<key>, ...)`. Desktop uses `com.metrolist.shared.generated.resources.Res`; Android generates its referenced subset. Do not create platform-local catalogs. See [strings.md](docs/strings.md).
- Each `values-XX/strings.xml` must contain only text in language XX; the base `values/strings.xml` must contain only English.
- The shared XML catalogs are the single source of truth; translators maintain `values-*/strings.xml` only through Weblate. Missing UI translations fall back to the base English resources at runtime. Do not add translation side tables or copy English into locale catalogs. Never add, remove or rename keys in `values-*/strings.xml`, even to delete a key you removed from the base catalog; Weblate syncs locale catalogs and manual edits break its merges.
- Never hardcode language or country defaults, including `"en"` and `"US"`. Derive locale-specific values from resource directories, the system locale or user settings. Derive bundled languages from `composeResources/values*/`, never a hardcoded list.
- When `contentLanguage` or `contentCountry` is `SYSTEM`, use the JVM system locale; otherwise use the selected code. Never silently fall back to English.

## Tests

Tests cost CI time and agent context, so the suite is kept small on purpose. A test belongs here only when a silent regression would lose user data or break an external contract that types and review cannot catch:

- Parsers and decoders checked against recorded or reduced fixtures: InnerTube responses, lyrics formats, XML and media containers.
- Database migrations, backup, restore and import.
- Credential and secret storage, crypto, and the Listen Together, Device Connect and cast codecs and protocols.
- The reflection-free server suites in `shared/build.gradle.kts` and the opt-in live and LAN probes.

Do not add a test by default. A bug fix or feature needs no test unless it falls in that list, and the test must fail on a realistic future break of user-visible behavior. Never write tests that:

- Cover view models, UI state, navigation, menus, motion, layout, timing, haptics or polling.
- Mirror the implementation: asserting call order on fakes or mocks, computing the expected value with production code, faking the unit under test, or failing on any refactor that keeps behavior.
- Pin constants, defaults, enum mappings, data classes, string resources or source text.
- Add a new file or regression suite for one fix. Extend the existing test beside the code instead.
- Exist to raise coverage or prove that a change works. Verify on CI and report unverified behavior instead.

If a change breaks an existing test that falls outside the list, delete that test. Do not repair it.

## Documentation map

Use [development.md](docs/development.md) for setup and the code map. Before build, packaging, CI, strings or protocol changes, read the relevant [reference](docs/README.md). Update the documentation when behavior changes.

## PRs, commits and writing to maintainers

- Use Conventional Commits for commits and PR titles, such as `fix(player): preserve queue position`. Name new branches `<type>/<short-kebab-case-description>`.
- Keep PR bodies to a few lines of plain prose, without lists. Answer only what was solved and why, plus the required issue reference. Keep them clean, factual and accurate to the actual changes; never invent work performed, test results or issue resolutions.
- Reference a fixed issue in the PR body with `fixes: #<issue>` or `resolves: #<issue>`. Use `related to: #<issue>` when it is not resolved. Only when pushing without a PR, put the reference in the commit message with the same keywords.
- Every PR body must contain a visible `AI usage:` line naming all AI models used to author or modify its code or documentation, including follow-up edits. Include model versions when known; tool names such as Codex or Cursor alone are insufficient. Do not guess model identities. If no AI authored any changes, write `AI usage: No AI was used.`
- Do not approve or merge a PR with a missing or incomplete AI disclosure; ask the author to add it to the PR body. The PR disclosure workflow comments on missing declarations; reviewers must still check that the declared models are specific and accurate.
- Before opening an issue or PR, check it against [Rejected features](#rejected-features) and search open and closed issues and PRs for the same problem. Do not file duplicates or rejected features.
- Apply [unslop](skills/unslop/SKILL.md) to every issue, PR body, comment and commit message you write, then cut it to the facts a maintainer needs.
