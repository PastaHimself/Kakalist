#!/bin/bash
set -euo pipefail
base=1c8951f7a4b3cfa93bf876ea5f16bf21b77486e2
previous=91b2f2b25aaaf1bfbeba38fa29e1d8facd749588
test "$(git log -1 --format=%P HEAD)" = "$previous"
test "$(git log -1 --format=%P "$previous")" = "$base"
# Refuse any additional delta, including a change to the original app overlay.
diff -u <(printf '%s\n' .github/workflows/home-late-v3.yml \
    androidApp/src/androidTest/kotlin/com/metrolist/android/perf/LateHomeControl.kt \
    scripts/home_late/{apply.sh,control.py,test_control.py} | LC_ALL=C sort) \
    <(git diff --no-renames --name-only "$previous" HEAD | LC_ALL=C sort)
test -z "$(git status --porcelain --untracked-files=no)"
test -z "$(git diff --name-only "$base" HEAD -- . ':(exclude).github/workflows/home-late-v3.yml' \
    ':(exclude)scripts/home_late/**' ':(exclude)androidApp/src/androidTest/kotlin/com/metrolist/android/perf/LateHomeControl.kt')"
echo 'b5637b225e26bb4de9cb6d645dafcec91b4a339e4ae19cd056fb0fba1a8d08ea  scripts/home_late/v3.patch' | sha256sum --check
echo '020f2bd233ab5086b1fae08f413811642f9be2eaa0d4b721b3eda22fad30fc21  androidApp/src/androidTest/kotlin/com/metrolist/android/perf/LateHomeControl.kt' | sha256sum --check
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
