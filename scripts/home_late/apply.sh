#!/bin/bash
set -euo pipefail
base=1c8951f7a4b3cfa93bf876ea5f16bf21b77486e2
test "$(git rev-parse HEAD^)" = "$base"
test -z "$(git status --porcelain --untracked-files=no)"
test -z "$(git diff --name-only "$base" HEAD -- . ':(exclude).github/workflows/home-late-v3.yml' \
    ':(exclude)scripts/home_late/**' ':(exclude)androidApp/src/androidTest/kotlin/com/metrolist/android/perf/LateHomeControl.kt')"
echo 'b5637b225e26bb4de9cb6d645dafcec91b4a339e4ae19cd056fb0fba1a8d08ea  scripts/home_late/v3.patch' | sha256sum --check
# Match all tracked production sources to detached d156ff7744800d0805196d70edf44740b7147011.
(
    export GIT_INDEX_FILE="$RUNNER_TEMP/home-v3.index"
    test ! -e "$GIT_INDEX_FILE"
    git read-tree "$base"
    git apply --cached --unidiff-zero scripts/home_late/v3.patch
    test "$(git write-tree)" = 5a9d58e771a0f5a7e436bbe2b73924ee49613e38
    git apply --unidiff-zero scripts/home_late/v3.patch
    git diff --exit-code --ignore-submodules=none
)
