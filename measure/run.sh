#!/usr/bin/env bash
# Runs the settings in turn; MEASURE_CRATE, MEASURE_SHARD, MEASURE_SKIP and
# MEASURE_SETTINGS shrink it for a trial.
set -euo pipefail
cd "$(dirname "$0")/.."
crate=${MEASURE_CRATE:-glyph-editor} shard=${MEASURE_SHARD:-69/72} skip=${MEASURE_SKIP:-24}
settings=${MEASURE_SETTINGS:-now jobs3 jobs4 nodebug wrapper now-again}
out=measure-out
mkdir -p "$out"
kib=$(awk '/^MemTotal:/ { printf "%d", $2 * 0.9 }' /proc/meminfo)
export MUTANTS_MEM=${kib}k
docker compose run --rm -T mutants sh -c 'cargo fetch --locked && clang -O2 -Wall -Wextra -o measure/limit measure/limit.c'
for name in $settings; do
    env=() jobs=2
    case $name in
        jobs3) jobs=3 ;;
        jobs4) jobs=4 ;;
        nodebug) env=(-e CARGO_PROFILE_DEV_DEBUG=none) ;;
        wrapper) env=(-e MEASURE_RUNNER=/workspace/measure/limit) ;;
    esac
    rm -rf mutants.out mutants.out.old "${out:?}/$name"
    echo "== $name"
    status=0
    docker compose run --rm -T -e MEASURE_CRATE="$crate" "${env[@]}" mutants \
        docker/mutants.sh --shard "$shard" --jobs "$jobs" >"$out/$name.log" 2>&1 || status=$?
    tail -n 4 "$out/$name.log"
    if [ -e mutants.out/outcomes.json ]; then
        python3 measure/times.py mutants.out "$name" "$skip" | tee "$out/$name.json"
        cp -r mutants.out "$out/$name"
    fi
    if grep -q "the memory limit killed" "$out/$name.log"; then echo "$name: processes killed, setting void"; fi
    echo "$name: exit $status"
done
python3 measure/report.py "$out" | tee "$out/report.md" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
