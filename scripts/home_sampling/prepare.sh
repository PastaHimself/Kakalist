#!/bin/bash
# Called only from the pinned candidate workflow in a fresh disposable checkout.
set -euo pipefail
base=8971435157f5640e3048f280ca159140d27c2fc2
test "$(git log -1 --format=%P HEAD)" = "$base"
test -z "$(git status --porcelain --untracked-files=no)"
test -z "$(git diff --name-only "$base" HEAD -- . ':(exclude).github/workflows/home-sampler-35.yml' ':(exclude)scripts/home_sampling/**')"
test "$(git diff --name-status "$base" HEAD -- .github/workflows)" = $'A\t.github/workflows/home-sampler-35.yml'
test ! -e "$RUNNER_TEMP/sampler-input"
cp -R scripts/home_sampling "$RUNNER_TEMP/sampler-input"
git checkout -q --detach "$base"
test "$(git rev-parse HEAD)" = "$base"
# Revalidate the unmodified #11 ancestry, patch, fixture and v3 source tree first.
bash scripts/home_late/apply.sh
python3 -B scripts/home_late/test_control.py
test ! -e scripts/home_sampling
cp -R "$RUNNER_TEMP/sampler-input" scripts/home_sampling
python3 -B scripts/home_sampling/test_sampling.py
python3 -B scripts/home_sampling/stage.py
testdir=androidApp/src/androidTest/kotlin/com/metrolist/android/perf
cmp scripts/home_sampling/ArtStacks.kt "$testdir/ArtStacks.kt"
cmp scripts/home_sampling/HomeSampler.kt "$testdir/HomeSampler.kt"
echo "f5ea7723829aaf6be3e5741fc0ffa1ed33d7c95116c779cac1fb18db120e14f6  $testdir/LateHomeControl.kt" | sha256sum --check
GIT_INDEX_FILE="$RUNNER_TEMP/home-v3.index" git diff --exit-code --ignore-submodules=none -- . ":(exclude)$testdir/LateHomeControl.kt"
# Copy only the original emulator wrapper and swap its final host entry point.
# All guards before it, offline controls, cleanup and timeout stay identical.
echo 'eb3f447cfc8fa03988479eacc1b31c34a88aeb91e473b4fda41e921f0ac17279  scripts/home_late/emulator.sh' | sha256sum --check
sed 's|scripts/home_late/control.py|scripts/home_sampling/sampling.py|' scripts/home_late/emulator.sh >"$RUNNER_TEMP/sampler-emulator.sh"
test "$(tail -1 "$RUNNER_TEMP/sampler-emulator.sh")" = 'timeout -k 5 520 python3 -B scripts/home_sampling/sampling.py "$RUNNER_TEMP/late-proof/results"'
bash -n "$RUNNER_TEMP/sampler-emulator.sh"
