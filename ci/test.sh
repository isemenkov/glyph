#!/usr/bin/env bash
# shellcheck disable=SC2016 # expected Markdown holds literal backticks
# shellcheck disable=SC2031 # the blocks' subshells keep work's top value
# Tests of the CI scripts against the fixtures in ci/testdata/, run by
# docker/ci.sh. Needs git, gitleaks, GNU date, awk, jq, python3 and
# cargo-mutants.
set -uo pipefail

top=$(cd "$(dirname "$0")/.." && pwd)
fixtures=$top/ci/testdata
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
results=$work/results
: >"$results"

check() {
    local name=$1 want=$2 got=$3
    if [ "$want" = "$got" ]; then
        echo pass >>"$results"
    else
        echo fail >>"$results"
        printf 'FAIL %s\n--- want\n%s\n--- got\n%s\n' "$name" "$want" "$got"
    fi
}

(
    # shellcheck source=ci/mutants-due.sh
    source "$top/ci/mutants-due.sh"
    set +e

    printf 'x\n\nLast run: 2026-11-29 (2c4d0b6)\n\nLast run: 2020-01-01\n' >"$work/t1.md"
    check "last run with commit" "2026-11-29 2c4d0b6" "$(last_run "$work/t1.md")"
    printf 'Last run: 2026-10-31\n' >"$work/t2.md"
    check "last run, date only" "2026-10-31 -" "$(last_run "$work/t2.md")"
    printf 'Last run: 2026-10-31 (not a commit)\n' >"$work/t3.md"
    check "last run, no hex commit" "2026-10-31 -" "$(last_run "$work/t3.md")"
    printf 'no record\n' >"$work/t4.md"
    last_run "$work/t4.md" >/dev/null
    check "no last run line" 1 $?
    printf 'Last run: 2026-11-29 (2c4d0b6)\n\nLast full run: 2026-09-01 (9c41789)\n' >"$work/t5.md"
    check "the last run beside the full one" "2026-11-29 2c4d0b6" "$(last_run "$work/t5.md")"
    check "last full run" "2026-09-01 9c41789" "$(last_run "$work/t5.md" "Last full run")"
    last_run "$work/t1.md" "Last full run" >/dev/null
    check "no last full run line" 1 $?

    check "epoch day" 0 "$(days_of 1970-01-01)"
    check "days between" 29 $(($(days_of 2026-11-29) - $(days_of 2026-10-31)))
    check "leap day counted" 2 $(($(days_of 2024-03-01) - $(days_of 2024-02-28)))
    days_of 2026-13-01 >/dev/null
    check "month 13 refused" 1 $?
    days_of 2026-11 >/dev/null
    check "short date refused" 1 $?

    check "paths to pure crates" "glyph-core
glyph-editor" "$(printf '%s\n' crates/glyph-editor/src/state.rs crates/glyph/src/main.rs \
        crates/glyph-core/Cargo.toml crates/glyph-editor/tests/main.rs docs/roadmap.md \
        crates/glyph-editorx/src/lib.rs | crates_of_paths)"
    check "no pure crate in paths" "" "$(echo Cargo.lock | crates_of_paths)"

    decide "last run" 14 14 abc glyph-editor >/dev/null
    check "due at 14 days with a change" 0 $?
    decide "last run" 14 13 abc glyph-editor >/dev/null
    check "not due at 13 days" 1 $?
    decide "last run" 14 30 abc >/dev/null
    check "not due without a change" 1 $?
    decide "last run" 14 3 - "${crates[@]}" >/dev/null
    check "not due young, commit unknown" 1 $?
    check "due reason" "due: the last run is 20 days old and glyph-core, glyph-editor changed since" \
        "$(decide "last run" 14 20 abc glyph-core glyph-editor)"
    check "due reason, commit unknown" \
        "due: the last run is 14 days old and its commit is not recorded, so every pure crate counts as changed" \
        "$(decide "last run" 14 14 - "${crates[@]}")"

    check "summary without a run record" '## Mutants

Unknown: the run left no record of its commit, seed and controls. Do not record it.

| Crate | Missed | Timed out | Caught | Unviable | Untested | Controls caught |
|---|---|---|---|---|---|---|
| glyph-core | 0 | 0 | 1 | 1 | 0 | – |
| glyph-editor | 1 | 0 | 1 | 0 | 0 | – |

### Missed in glyph-editor

- `crates/glyph-editor/src/state.rs:10:5: replace State::x -> bool with true`' "$(summary "$fixtures/mutants")"
    check "summary of nothing" '## Mutants

No mutants were tested.' "$(summary "$work/none")"

    unset GITHUB_RUN_ID MUTANTS_SEED
    commit=abcdef0123456789abcdef0123456789abcdef01
    # A mutant's name by crate, file and line.
    m() { echo "crates/glyph-$1/src/$2.rs:$3:1: replace + with -"; }
    # run <dir> <scope> <mutants> <controls> <caught controls>: a complete
    # run of glyph-core, its mutants caught in files f0 to f9.
    run() {
        local dir=$1 i
        rm -rf "$dir"
        mkdir -p "$dir/log"
        for ((i = 0; i < $3; i++)); do m core f$((i % 10)) "$i"; done >"$dir/caught.txt"
        for ((i = 0; i < $4; i++)); do m core same "$i"; done >"$dir/controls.txt"
        sort "$dir/caught.txt" "$dir/controls.txt" >"$dir/all.txt"
        head -n "$5" "$dir/controls.txt" >>"$dir/caught.txt"
        tail -n +$(($5 + 1)) "$dir/controls.txt" >"$dir/missed.txt"
        printf '{\n  "commit": "%s",\n  "seed": "%s",\n  "scope": "%s",\n  "date": "2026-12-11"\n}\n' \
            "$commit" 2882400001 "$2" >"$dir/run.json"
    }
    run_line() { summary "$1" | sed -n 3p; }
    recorded() { summary "$1" | grep -c '^`Last run: 2026-12-11 (abcdef0)`$'; }
    full_recorded() { summary "$1" | grep -c '^`Last full run: 2026-12-11 (abcdef0)`$'; }

    check "seed of a commit" 2882400001 "$(seed_of "$commit")"
    check "seed overridden" 7 "$(MUTANTS_SEED=7 seed_of "$commit")"

    r=$work/run
    run "$r" full 20 5 0
    check "complete run" '## Mutants

Holds and complete.

| Crate | Missed | Timed out | Caught | Unviable | Untested | Controls caught |
|---|---|---|---|---|---|---|
| glyph-core | 0 | 0 | 20 | 0 | 0 | 0 of 5 |

Record this run in docs/architecture/testing.md:
`Last run: 2026-12-11 (abcdef0)`
`Last full run: 2026-12-11 (abcdef0)`' "$(summary "$r")"
    run "$r" partial 20 5 0
    check "a complete run of a part" "Holds and complete. 0" "$(run_line "$r") $(recorded "$r")"
    run "$r" changed 20 0 0
    check "no controls in scope" "Holds and complete. 1" "$(run_line "$r") $(recorded "$r")"
    check "a run of the changed functions is no full one" 0 "$(full_recorded "$r")"

    run "$r" full 20 5 2
    check "two caught controls hold" "Holds and complete. 1" "$(run_line "$r") $(recorded "$r")"
    check "and are named" "- \`$(m core same 0)\`
- \`$(m core same 1)\`" "$(summary "$r" | grep '^- ')"
    run "$r" full 20 5 3
    check "three caught controls void the run" \
        "Does not hold: tests caught mutants known to change nothing (3 of 5 in glyph-core). Do not record this run. 0" \
        "$(run_line "$r") $(recorded "$r")"
    run "$r" full 20 30 3
    check "three of thirty controls hold" "Holds and complete. 1" "$(run_line "$r") $(recorded "$r")"
    run "$r" full 20 29 3
    check "three of 29 controls do not" 0 "$(recorded "$r")"

    run "$r" full 20 5 0
    sed -i 11,20d "$r/caught.txt"
    check "incomplete run" \
        "Holds, incomplete: 15 of 25 tested, resume with the same arguments and \`--iterate\`. 0" \
        "$(run_line "$r") $(recorded "$r")"
    check "incomplete run on Actions" \
        "Holds, incomplete: 15 of 25 tested, resume with \`resume\` 42 on commit abcdef0 and the same scope." \
        "$(GITHUB_RUN_ID=42 GITHUB_SHA=$commit run_line "$r")"
    check "untested per crate" "| glyph-core | 0 | 0 | 10 | 0 | 10 | 0 of 5 |" "$(summary "$r" | grep '^| glyph')"

    (resumable "$r" "$commit" "$r/all.txt")
    check "a cut-off run can be resumed" 0 $?
    refused() { (resumable "$@" 2>&1); }
    check "another commit" "mutants-due: cannot resume: the run tested commit abcdef0, not 1234567" \
        "$(refused "$r" 1234567890)"
    check "another seed" "mutants-due: cannot resume: the run's property tests used seed 2882400001, not 7" \
        "$(MUTANTS_SEED=7 refused "$r" "$commit")"
    head -n 3 "$r/all.txt" >"$work/other.txt"
    check "other mutants" "mutants-due: cannot resume: the run had other mutants to test; use its scope (full) and arguments" \
        "$(refused "$r" "$commit" "$work/other.txt")"
    check "no run record" "mutants-due: cannot resume: the run left no record of its commit, seed and controls" \
        "$(refused "$fixtures/mutants" "$commit")"

    repo=$work/history
    git init -q "$repo"
    save() { git -C "$repo" -c user.name=t -c user.email=t@t -c core.hooksPath=/dev/null commit -q --allow-empty -m "$1"; }
    save old
    old=$(git -C "$repo" rev-parse HEAD)
    save new
    new=$(git -C "$repo" rev-parse HEAD)
    git -C "$repo" checkout -q --orphan other
    save other
    other=$(git -C "$repo" rev-parse HEAD)
    # cut_off <commit> <scope>: the cut-off run, recorded on that commit.
    cut_off() {
        printf '{\n  "commit": "%s",\n  "seed": "%s",\n  "scope": "%s",\n  "date": "2026-12-11"\n}\n' \
            "$1" "$((16#${old:0:8}))" "$2" >"$r/run.json"
    }
    point() { (resume_point "$@" 2>&1); }
    cut_off "$old" full
    check "a run resumed after new commits" "commit=$old
scope=full
parts=[\"0/1\"]" "$(point "$r" "$new" full)"
    check "a run resumed on its own commit" "commit=$old
scope=full
parts=[\"0/1\"]" "$(point "$r" "$old" full)"
    check "another scope than the run's" "mutants-due: cannot resume: the run's scope is full, not changed" \
        "$(point "$r" "$new" changed)"
    (resume_point "$r" "$new" changed >/dev/null 2>&1)
    check "a refusal fails" 1 $?
    check "another seed than the run's" \
        "mutants-due: cannot resume: the run's property tests used seed $((16#${old:0:8})), not 7" \
        "$(MUTANTS_SEED=7 point "$r" "$new" full)"
    cut_off "$old" changed
    check "a run of the changed crates" "commit=$old
scope=changed
parts=[\"0/1\"]" "$(point "$r" "$new" changed)"
    cut_off "$old" partial
    check "a partial run is a diff" "commit=$old
scope=diff
parts=[\"0/1\"]" "$(point "$r" "$new" diff)"
    check "a partial run is not a full one" "mutants-due: cannot resume: the run's scope is diff, not full" \
        "$(point "$r" "$new" full)"
    cut_off "$old" "full; id"
    check "an unknown scope" "mutants-due: cannot resume: the run's record has no known scope" \
        "$(point "$r" "$new" full)"
    for bad in master "${old:0:7}" "--help" "$old$old" ""; do
        cut_off "$bad" full
        check "no commit hash: '$bad'" "mutants-due: cannot resume: the run's record has no full commit hash" \
            "$(point "$r" "$new" full)"
    done
    for bad in "$other" "$commit"; do
        cut_off "$bad" full
        check "a commit outside the history" \
            "mutants-due: cannot resume: the run's commit ${bad:0:7} is not in the history of ${new:0:7}" \
            "$(point "$r" "$new" full)"
    done
    check "no record to resume from" \
        "mutants-due: cannot resume: the run left no record of its commit, seed and controls" \
        "$(point "$fixtures/mutants" "$new" full)"
    cut_off "$commit" full
    sed -i 's/"seed": ".*"/"seed": "2882400001"/' "$r/run.json"

    run "$work/rest" full 20 5 0
    sed -i 1,9d "$work/rest/caught.txt"
    mv "$r" "$work/rest/earlier"
    m core f0 10 >>"$work/rest/earlier/missed.txt"
    check "resumed and complete" "Holds and complete. 1" "$(run_line "$work/rest") $(recorded "$work/rest")"
    check "a resumed run's verdict wins" "| glyph-core | 0 | 0 | 20 | 0 | 0 | 0 of 5 |" \
        "$(summary "$work/rest" | grep '^| glyph')"

    check "parts of a new run" '["0/3","1/3","2/3"]' "$(cmd_parts 3)"
    check "one part" '["0/1"]' "$(cmd_parts 1)"
    (cmd_parts x >/dev/null 2>&1)
    check "no number of parts" 1 $?

    # split <mutants> <controls> <caught controls>: a complete run and the
    # same run as three parts in $work/new, named as their artifacts.
    split() {
        local k kind
        run "$work/one" full "$@"
        sed -i "s/$commit/$old/; s/2882400001/$((16#${old:0:8}))/" "$work/one/run.json"
        rm -rf "$work/new" "$work/joined"
        for k in 0 1 2; do
            mkdir -p "$work/new/mutants-part-$k/log"
            cp "$work/one/controls.txt" "$work/new/mutants-part-$k/"
            cp "$work/one/all.txt" "$work/new/mutants-part-$k/whole.txt"
            awk -v k=$k 'NR % 3 == k' "$work/one/all.txt" >"$work/new/mutants-part-$k/all.txt"
            for kind in caught missed; do
                grep -Fxf "$work/new/mutants-part-$k/all.txt" "$work/one/$kind.txt" >"$work/new/mutants-part-$k/$kind.txt"
            done
            sed "s|\"scope\": .*|&\n  \"part\": \"$k/3\",|" "$work/one/run.json" >"$work/new/mutants-part-$k/run.json"
        done
    }
    joined() {
        rm -rf "$work/in"
        mkdir "$work/in"
        [ ! -d "$work/new" ] || cp -r "$work/new" "$work/in/new"
        [ $# -eq 0 ] || cp -r "$1" "$work/in/earlier"
        join_parts "$work/in/new" "$work/in/earlier" "$work/joined"
    }
    joined_line() { run_line "$work/joined"; }
    split 20 5 0
    check "a part alone is no run" \
        "Part 1/3: 9 of 9 tested. Whether the run holds shows over all parts together. Do not record a part. 0" \
        "$(run_line "$work/new/mutants-part-1") $(summary "$work/new/mutants-part-1" | grep -c 'Last')"
    joined
    check "three parts give the summary of one run" "$(summary "$work/one")" "$(summary "$work/joined")"
    check "which is complete" "Holds and complete." "$(joined_line)"
    check "a finished run is not resumed" "mutants-due: cannot resume: every mutant of the run has a verdict" \
        "$(point "$work/joined" "$new" full)"

    split 100 9 3
    joined
    check "controls that void the run only together" \
        "Does not hold: tests caught mutants known to change nothing (3 of 9 in glyph-core). Do not record this run." "$(joined_line)"
    check "no part voids it alone" "" "$(for k in 0 1 2; do verdicts "$work/new/mutants-part-$k" | broken_crates; done)"
    check "and it is not resumed" \
        "mutants-due: cannot resume: the run's verdicts do not hold, tests caught mutants known to change nothing" \
        "$(point "$work/joined" "$new" full)"

    split 20 5 0
    mv "$work/new/mutants-part-1" "$work/lost"
    sed -i 1,2d "$work/new/mutants-part-2/caught.txt"
    joined
    check "a missing and a cut-off part" \
        "Holds, incomplete: 14 of 25 tested, no result of part 1/3, resume with the same arguments and \`--iterate\`." "$(joined_line)"
    check "they alone are resumed" "commit=$old
scope=full
parts=[\"1/3\",\"2/3\"]" "$(point "$work/joined" "$new" full)"
    mv "$work/joined" "$work/before"
    rm -rf "$work/new/mutants-part-0" "$work/new/mutants-part-2"
    mv "$work/lost" "$work/new/mutants-part-0"
    joined "$work/before"
    check "a resumed part joins the earlier ones" \
        "Holds, incomplete: 23 of 25 tested, resume with the same arguments and \`--iterate\`." "$(joined_line)"
    (resumable "$work/joined/part-2-of-3" "$old" "$work/joined/part-2-of-3/all.txt" 2/3)
    check "a part can be resumed" 0 $?
    check "as itself only" "mutants-due: cannot resume: the run is part 2/3, not 0/1" \
        "$(refused "$work/joined/part-2-of-3" "$old" "$work/joined/part-2-of-3/all.txt" 0/1)"
    rm -rf "$work/joined" "$work/new/mutants-part-0/run.json"
    joined "$work/before" 2>/dev/null
    check "a part without a record is missing" \
        "Holds, incomplete: 14 of 25 tested, no result of part 1/3, resume with the same arguments and \`--iterate\`." "$(joined_line)"

    for field in "commit/$new" seed/7 scope/changed; do
        split 20 5 0
        sed -i "s/\"${field%/*}\": \".*\"/\"${field%/*}\": \"${field#*/}\"/" "$work/new/mutants-part-1/run.json"
        joined
        check "a part of another ${field%/*}" \
            "Unknown: the parts are not of one run: their commit, seed, scope or mutants differ. Do not record it." "$(joined_line)"
        check "a part of another ${field%/*} is not resumed" \
            "mutants-due: cannot resume: the parts are not of one run: their commit, seed, scope or mutants differ" \
            "$(point "$work/joined" "$new" full)"
    done
    split 20 5 0
    sed -i 1d "$work/new/mutants-part-1/whole.txt"
    joined
    check "a part of other mutants" \
        "Unknown: the parts are not of one run: their commit, seed, scope or mutants differ. Do not record it." "$(joined_line)"

    split 20 5 0
    rm -rf "$work/new"
    mkdir "$work/new"
    mv "$work/one" "$work/new/mutants-part-0"
    joined "$work/rest"
    check "a whole run is taken as it is" "$(summary "$work/new/mutants-part-0")" "$(summary "$work/joined")"
    rm -rf "$work/new" "$work/joined"
    joined "$work/rest"
    check "without a new result the earlier run stays" "$(summary "$work/rest")" "$(summary "$work/joined")"
    rm -rf "$work/joined"
    joined
    check "nothing to join" "" "$(ls -d "$work/joined" 2>/dev/null)"

    run "$r" full 20 5 3
    check "a run that does not hold" \
        "mutants-due: cannot resume: the run's verdicts do not hold, tests caught mutants known to change nothing" \
        "$(refused "$r" "$commit")"

    # lone <mutants> <kills> <files>: the tests to check when tests::bad
    # alone catches that many mutants.
    lone() {
        local i
        run "$r" full "$1" 0 0
        for ((i = 0; i < $2; i++)); do
            m core f$((i % $3)) $((i * 10 + i % $3)) >"$work/name"
            printf '\n*** %s\n        FAIL [   0.1s] ( 1/9) glyph-core tests::bad\n        FAIL [   0.1s] ( 1/9) glyph-core tests::bad\n' \
                "$(cat "$work/name")" >"$r/log/$i.log"
        done
        summary "$r" | grep 'tests::bad'
    }
    check "a lone test at 5 % in 4 files" "- \`glyph-core tests::bad\`: 5 of 100 in glyph-core, 4 files" "$(lone 100 5 4)"
    check "a lone test in 3 files" "" "$(lone 100 5 3)"
    check "a lone test at 4 %" "" "$(lone 100 4 4)"
    lone 100 5 4 >/dev/null
    echo '     SIGABRT [   0.1s] ( 2/9) glyph-core tests::other' >>"$r/log/0.log"
    check "a mutant two tests catch does not count" "" "$(summary "$r" | grep 'tests::bad')"

    # without_logs <dir>: what the artifact of the verdicts keeps.
    without_logs() {
        save_failed_tests "$1"
        find "$1" -name log -prune -exec rm -r {} +
    }
    lone 100 5 4 >/dev/null
    want=$(summary "$r")
    check "the logs name a test to check" 1 "$(grep -c 'tests::bad' <<<"$want")"
    save_failed_tests "$r"
    check "each failed test once per mutant" 5 "$(wc -l <"$r/failed-tests.txt")"
    without_logs "$r"
    check "the same summary without the logs" "$want" "$(summary "$r")"
    save_failed_tests "$r"
    check "saving again without logs keeps the tests" "$want" "$(summary "$r")"

    lone 100 5 4 >/dev/null
    cp -r "$r" "$work/cut"
    sed -i 1,50d "$work/cut/caught.txt"
    rm "$work/cut/log/"[34].log
    rm "$r/log/"[012].log
    sed -i 51,100d "$r/caught.txt"
    mv "$work/cut" "$r/earlier"
    want=$(summary "$r")
    check "a resumed run's logs count with the earlier ones" 1 "$(grep -c 'tests::bad.*5 of 100' <<<"$want")"
    cp -r "$r" "$work/mixed"
    without_logs "$r"
    check "the same summary of a resumed run without the logs" "$want" "$(summary "$r")"
    save_failed_tests "$work/mixed"
    rm -r "$work/mixed/log" "$work/mixed/earlier/failed-tests.txt"
    check "the same summary with an earlier run that still has its logs" "$want" "$(summary "$work/mixed")"

    split 100 9 0
    for ((i = 0; i < 6; i++)); do
        name=$(m core f$((i % 4)) $((i * 10 + i % 4)))
        for k in 0 1 2; do
            if grep -Fxq "$name" "$work/new/mutants-part-$k/caught.txt"; then
                printf '*** %s\n        FAIL [   0.1s] ( 1/9) glyph-core tests::bad\n' "$name" >"$work/new/mutants-part-$k/log/$i.log"
            fi
        done
    done
    joined
    want=$(summary "$work/joined")
    check "the parts' logs name a test to check" 1 "$(grep -c 'tests::bad.*6 of 100' <<<"$want")"
    rm -r "$work/joined"
    for k in 0 1 2; do without_logs "$work/new/mutants-part-$k"; done
    joined
    check "the same summary of the parts without the logs" "$want" "$(summary "$work/joined")"

    ended() { (tested "$1" 2>&1); echo $?; }
    check "a part with missed mutants passes" 0 "$(ended "$work/new/mutants-part-1")"
    : >"$work/new/mutants-part-1/caught.txt"
    : >"$work/new/mutants-part-1/missed.txt"
    check "a part without a baseline fails" \
        "mutants-due: not every mutant has a verdict: the run was cut off, or the tests fail without mutations
1" "$(ended "$work/new/mutants-part-1")"
    check "a run that never started fails" "mutants-due: the run left no record: it stopped before testing
1" "$(ended "$work/none")"
    run "$r" full 20 5 0
    m core f0 0 >>"$r/missed.txt"
    sed -i 1d "$r/caught.txt"
    check "a whole run with missed mutants passes" 0 "$(ended "$r")"
    run "$r" full 20 5 3
    check "a whole run that does not hold fails" \
        "mutants-due: the run does not hold: tests caught mutants known to change nothing
1" "$(ended "$r")"

    check "run config keeps the Debug exclusion alone" 'exclude_re = [
    "<impl (std::)?(fmt::)?Debug for ",
]' "$(run_config | sed -n '/^exclude_re/,/^]/p')"
    check "run config keeps the settings" "$(sed '/^exclude_re/,$d' "$top/.cargo/mutants.toml")" \
        "$(run_config | sed '/^exclude_re/,$d')"
    echo 'exclude_re = []' >"$work/plain.toml"
    (run_config "$work/plain.toml" >/dev/null 2>&1)
    check "a config without the marker is refused" 1 $?

    repo=$work/repo
    git init -q "$repo"
    g() { git -C "$repo" -c user.name=t -c user.email=t@t "$@"; }
    mkdir -p "$repo/crates/glyph-core" "$repo/crates/glyph-editor" "$repo/crates/glyph" "$repo/docs/architecture"
    echo 1 >"$repo/crates/glyph-core/a"
    g add -A && g commit -qm one
    first=$(g rev-parse --short HEAD)
    echo 1 >"$repo/crates/glyph-editor/b"
    echo 1 >"$repo/crates/glyph/c"
    g add -A && g commit -qm two
    testing_md=$repo/docs/architecture/testing.md
    today() { echo 2026-11-29; }

    second=$(g rev-parse --short HEAD)
    # records <last run> <last full run>
    records() { printf 'Last run: %s\n\nLast full run: %s\n' "$1" "$2" >"$testing_md"; }
    due_end() {
        local out status
        out=$(cmd_due)
        status=$?
        echo "$status $(tail -n 1 <<<"$out")"
    }

    records "2026-11-01 ($first)" "2026-10-01 ($first)"
    check "due end to end" "last run: 2026-11-01 at $first (28 days ago)
changed crates: glyph-editor
due: the last run is 28 days old and glyph-editor changed since

last full run: 2026-10-01 at $first (59 days ago)
changed crates: glyph-editor
not due: the last full run is 59 days old, under 90

scope to run: changed" "$(cmd_due)"
    check "the last run old" "0 scope to run: changed" "$(due_end)"
    records "2026-11-20 ($first)" "2026-10-01 ($first)"
    check "neither old" "2 no run is due" "$(due_end)"
    records "2026-11-20 ($first)" "2026-08-31 ($first)"
    check "the full run old, 90 days" "0 scope to run: full, which tests the changed functions too" "$(due_end)"
    records "2026-11-20 ($first)" "2026-09-01 ($first)"
    check "the full run 89 days old" "2 no run is due" "$(due_end)"
    records "2026-11-01 ($first)" "2026-08-31 ($first)"
    check "both old" "0 scope to run: full, which tests the changed functions too" "$(due_end)"
    records "2026-11-01 ($second)" "2026-08-31 ($second)"
    check "both old, nothing changed" "2 no run is due" "$(due_end)"
    records "2026-11-20 ($first)" "2026-08-31"
    check "the full run old, no commit" "0 scope to run: full, which tests the changed functions too" "$(due_end)"
    records "2026-11-20 ($first)" "2026-08-31 (0000000)"
    (cmd_due >/dev/null 2>&1)
    check "an unknown commit is an error" 1 $?
    echo "Last run: 2026-11-01 ($first)" >"$testing_md"
    (cmd_due >/dev/null 2>&1)
    check "no last full run line is an error" 1 $?

    check "since a revision" abc "$(cmd_since abc)"
    check "since the last run" "$first" "$(cmd_since last)"
    echo "Last run: 2026-11-01" >"$testing_md"
    check "since the last run, no commit" "" "$(cmd_since last 2>/dev/null)"

) || { echo "FAIL: a block stopped early"; echo fail >>"$results"; }

(
    repo=$work/diffrepo
    mkdir -p "$repo/crates/one/src" "$repo/crates/one/tests"
    cd "$repo" || exit 1
    g() { git -c user.name=t -c user.email=t@t "$@"; }
    git init -q .
    printf '[workspace]\nmembers = ["crates/*"]\nresolver = "3"\n' >Cargo.toml
    printf '[package]\nname = "one"\nversion = "0.1.0"\nedition = "2024"\n' >crates/one/Cargo.toml
    cat >crates/one/src/lib.rs <<'RS'
pub mod old;

pub const SIZE: usize = 4 * 1024;
pub const COUNT: usize = 5 * 7;

pub fn first(a: u32) -> bool {
    let b = a + 1;
    let c = b;
    c > 3
}
pub fn second(a: u32) -> bool {
    a < 9
}

pub fn same_one(a: u32) -> u32 {
    a | 1
}

pub fn same_two(a: u32) -> u32 {
    a | 2
}
RS
    cat >crates/one/src/old.rs <<'RS'
pub fn moved(a: u32) -> bool {
    a == 3
}

pub fn stays(a: u32) -> bool {
    let b = a;
    let c = b;
    let d = c;
    d != 4
}
RS
    echo '#[test] fn t() {}' >crates/one/tests/t.rs
    g add -A && g commit -qm base

    # What docker/mutants.sh relies on to split a run and resume a part.
    cargo mutants --list | sort >"$work/whole.txt"
    for k in 0 1 2; do
        cargo mutants --list --shard $k/3 --sharding round-robin | sort >"$work/shard$k.txt"
    done
    check "the parts are the whole list, each mutant once" "$(cat "$work/whole.txt")" "$(sort "$work"/shard[012].txt)"
    mkdir mutants.out
    head -n 2 "$work/shard1.txt" >mutants.out/caught.txt
    comm -23 "$work/whole.txt" "$work/shard1.txt" >mutants.out/previously_caught.txt
    check "a resumed part tests its own rest" "$(tail -n +3 "$work/shard1.txt")" "$(cargo mutants --list --iterate | sort)"
    rm -r mutants.out

    # A run cut off after two verdicts, as its artifact holds it: no log/.
    cargo mutants --list -f crates/one/src/old.rs | sort >"$work/old.txt"
    mkdir mutants.out
    head -n 2 "$work/old.txt" >mutants.out/caught.txt
    env -u CARGO_TARGET_DIR cargo mutants -f crates/one/src/old.rs --iterate --jobs 2 >"$work/iterate.txt" 2>&1
    check "a run without its logs goes on" "$(tail -n +3 "$work/old.txt")" "$(sort mutants.out/missed.txt mutants.out/unviable.txt)"
    rm -r mutants.out mutants.out.old

    # chosen [min controls]: the functions and constants of the mutants that
    # cargo-mutants takes with the diff since base; the mutants of same_*
    # are the controls.
    chosen() {
        cargo mutants --list --json >"$work/all.json" || return
        jq -r '.[].name | select(test("same_") | not)' "$work/all.json" >"$work/names.txt"
        python3 -I - "$top/ci/mutants-diff.py" "${1:-0}" HEAD "$work/all.json" "$work/names.txt" "$work/out.diff" \
            >"$work/crates" 2>"$work/counts" <<'PY'
import runpy, sys
path, least = sys.argv[1], int(sys.argv[2])
sys.argv = [path] + sys.argv[3:]
main = runpy.run_path(path)["main"]
main.__globals__["MIN_CONTROLS"] = least
main()
PY
        if [ -s "$work/out.diff" ]; then
            cargo mutants --list --json --in-diff "$work/out.diff" |
                jq -r '.[] | .function.function_name // .name' | sort -u | paste -sd ' '
        fi
        g reset -q --hard && g clean -qfd
    }
    lib=crates/one/src/lib.rs

    check "nothing changed" "" "$(chosen 2)"
    check "nothing changed, no crate" "" "$(cat "$work/crates")"
    sed -i 's/let c = b;/let c = b * 1;/' $lib
    check "a changed line takes the whole function" "first" "$(chosen)"
    check "all its mutants" "changed since HEAD: 9 mutants in 1 functions and constants; 0 more in 0 functions added for controls; 0 controls" \
        "$(cat "$work/counts")"
    check "its crate" one "$(cat "$work/crates")"
    sed -i '/let c = b;/d; s/c > 3/b > 3/' $lib
    check "a changed and a deleted line" "first" "$(chosen)"
    sed -i '/let c = b;/d' crates/one/src/old.rs
    check "a deleted line alone" "stays" "$(chosen)"
    sed -i 's/a < 9/a < 8/' $lib
    check "the second of two side by side" "second" "$(chosen)"
    sed -i 's/c > 3/c > 2/' $lib
    check "the first of two side by side" "first" "$(chosen)"
    sed -i '/^pub fn second/,/^}/d' $lib
    check "a deleted function changes no neighbour" "" "$(chosen)"
    sed -i 's/4 \* 1024/8 * 1024/' $lib
    check "a constant, not the one below" "crates/one/src/lib.rs:3:27: replace * with + crates/one/src/lib.rs:3:27: replace * with /" "$(chosen)"
    echo '#[test] fn u() {}' >>crates/one/tests/t.rs
    check "a changed test only" "" "$(chosen 2)"
    git mv crates/one/src/old.rs crates/one/src/new.rs
    sed -i 's/pub mod old/pub mod new/' $lib
    sed -i 's/a == 3/a == 5/' crates/one/src/new.rs
    check "a renamed file" "moved" "$(chosen)"
    sed -i '1i pub mod extra;' $lib
    printf 'pub fn fresh(a: u32) -> bool {\n    a > 1\n}' >crates/one/src/extra.rs
    check "a new file, untracked, without a last line break" "fresh" "$(chosen)"
    sed -i 's/a < 9/a < 8/' $lib
    check "controls up to the least number" "same_one second" "$(chosen 2)"
    sed -i 's/a < 9/a < 8/' $lib
    check "as many functions as it takes" "same_one same_two second" "$(chosen 6)"
    sed -i 's/a | 1/a | 5/' $lib
    check "controls in a changed function count" "same_one" "$(chosen 2)"
) || { echo "FAIL: a block stopped early"; echo fail >>"$results"; }

(
    # Followed, its return when sourced makes shellcheck call the rest dead code.
    # shellcheck source=/dev/null
    source "$top/docker/mutants.sh"
    set +e

    gibs=1073741824
    big=$((500 * gibs))
    check "jobs on 8 CPUs and 13.7 GiB" 4 "$(job_count 8 $((137 * gibs / 10)) "$big")"
    check "jobs held by memory" 2 "$(job_count 8 $((7 * gibs)) "$big")"
    check "jobs on 2 CPUs" 1 "$(job_count 2 $((64 * gibs)) "$big")"
    check "jobs on 1 CPU" 1 "$(job_count 1 $((64 * gibs)) "$big")"
    check "at most 8 jobs" 8 "$(job_count 32 $((64 * gibs)) "$big")"
    check "jobs held by disk" 3 "$(job_count 8 $((64 * gibs)) $((7 * gibs)))"
    check "one job without spare disk" 1 "$(job_count 8 $((64 * gibs)) "$gibs")"
    check "the jobs asked for" 3 "$(job_count 2 "$gibs" "$gibs" 3)"
    check "jobs asked for that are no number" 1 "$(job_count 8 $((64 * gibs)) "$big" x)"

    cgroup=$work/cgroup
    mkdir "$cgroup"
    sleep 30 &
    sleeper=$!
    sample_memory "$sleeper" "$work/peak"
    check "no memory.stat, no peak" "0 " "$? $(peak_line "$work/peak" "$gibs")"
    printf 'file 9\n' >"$cgroup/memory.stat"
    check "a memory.stat without anon" "" "$(used_memory)"
    # stat_of <anon>: a memory.stat replaced in one step.
    stat_of() {
        printf 'anon %s\nfile 9000000000\nkernel 700\nshmem 30\nslab_reclaimable 500\nanon_thp 5\n' "$1" >"$cgroup/new"
        mv "$cgroup/new" "$cgroup/memory.stat"
    }
    stat_of 1000
    check "memory without file cache" 1230 "$(used_memory)"
    stat_of $((3 * gibs))
    sample_memory "$sleeper" "$work/peak" &
    sampler=$!
    for _ in {1..100}; do
        [ -s "$work/peak" ] && break
        sleep 0.1
    done
    stat_of 1000
    sleep 1.5
    kill "$sleeper"
    wait "$sleeper" 2>/dev/null
    wait "$sampler"
    check "the highest of the samples" \
        "the run used at most 3.0 GiB of 13.7 GiB of memory, read every second, without file cache" \
        "$(peak_line "$work/peak" $((137 * gibs / 10)))"
) || { echo "FAIL: a block stopped early"; echo fail >>"$results"; }

(
    # shellcheck source=docker/bench-profile.sh
    source "$top/docker/bench-profile.sh"
    set +e

    check "executable of a bench" /home/dev/target/release/deps/typing-3 \
        "$(executable_of typing <"$fixtures/cargo-bench.json")"
    check "stem with filter" "typing-full_4k_char" "$(stem_of typing 'full_4k/char')"
    check "stem without filter" typing "$(stem_of typing '')"

    check "divan medians" "cursor_move_1080p	1400000.000000
full_4k/backspace	3300000.000000
full_4k/char	980000.000000
open	48.250000
scroll/10	5000.000000
scroll/100	50000.000000" "$(divan_medians "$fixtures/divan.txt")"

    divan_medians "$fixtures/divan.txt" >"$work/head1"
    divan_medians "$fixtures/divan-2.txt" >"$work/head2"
    divan_medians "$fixtures/divan-base.txt" >"$work/base1"
    divan_medians "$fixtures/divan-base-2.txt" >"$work/base2"
    two_runs=("$work/head1" "$work/head2" "$work/base1" "$work/base2")
    check "timing table, two runs per tree" '
### typing: divan median

| Benchmark | Base | Head | Change | Noise |
|---|---|---|---|---|
| `cursor_move_1080p` | 1.600 ms | 1.400 ms | -12.5% (not confirmed) | ±0.0% |
| `full_4k/backspace` | – | 3.300 ms | – | – |
| `full_4k/char` | – | 980.000 µs | – | ±0.0% |
| `open` | 50.000 ns | 50.000 ns | +0.0% (noise) | ±7.0% |
| `scroll/10` | 4.000 µs | 5.000 µs | +25.0% (noise) | ±12.5% |
| `scroll/100` | 40.000 µs | 50.000 µs | +25.0% (not confirmed) | ±12.4% |' \
        "$(timing_rows "${two_runs[@]}" | timing_table typing 1)"

    : >"$work/none"
    check "timing table, one run per tree" '| `open` | 48.250 ns | 48.250 ns | +0.0% (small) | – |' \
        "$(timing_rows "$work/head1" "$work/none" "$work/head1" "$work/none" | timing_table typing 1 | grep open)"

    # Marks of one benchmark, 100 ns in base, with its confirming runs.
    marks() {
        local head=$1 tree run=0 value
        rm -rf "$work/again"
        mkdir "$work/again"
        for tree in base head; do
            shift
            run=0
            for value in $1; do
                run=$((run + 1))
                printf 'x\t%s\n' "$value" >"$work/again/$tree.$run"
            done
        done
        printf 'x\t100\n' >"$work/x_base"
        printf 'x\t%s\n' "$head" >"$work/x_head"
        timing_rows "$work/x_head" "$work/x_head" "$work/x_base" "$work/x_base" "$work/again" | cut -f 6
    }
    check "a change of 5 % is small" small "$(marks 105 "" "")"
    check "a change over 5 % needs confirming" unconfirmed "$(marks 105.2 "" "")"
    check "separated runs confirm" confirmed "$(marks 120 "100 101 99 100" "118 121 119 130")"
    check "separated runs confirm a faster head" confirmed "$(marks 80 "100 101 99 100" "81 80 79 80")"
    check "one overlapping run does not confirm" unconfirmed "$(marks 120 "100 119 99 100" "118 121 119 130")"
    check "runs apart by under 5 % do not confirm" unconfirmed "$(marks 120 "100 101 99 100" "102 103 102 103")"
    check "the opposite change does not confirm" unconfirmed "$(marks 120 "100 101 99 100" "81 80 79 80")"
    check "three runs do not confirm" unconfirmed "$(marks 120 "100 101 99 100" "118 121 119")"

    check "filter of a benchmark" '^text(::|/)a\.b(::|/)c\|\[d\](::|/)4k$' "$(exact_filter text 'a.b/c|[d]/4k')"
    check "filter matches its benchmark alone" "typing::full/char/1k" \
        "$(printf '%s\n' typing::full/char/1k typing::full/char/1k0 typing::xfull/char/1k |
            grep -E -e "$(exact_filter typing full/char/1k)")"

    mkdir -p "$work/cmp/base" "$work/cmp/head"
    cp "$fixtures/divan.txt" "$work/cmp/head/typing.divan.txt"
    cp "$fixtures/divan-2.txt" "$work/cmp/head/typing.divan.2.txt"
    check "compare without base timings" '## Benchmarks, head

### typing: divan median

| Benchmark | Head | Noise |
|---|---|---|
| `cursor_move_1080p` | 1.400 ms | ±0.0% |
| `full_4k/backspace` | 3.300 ms | – |
| `full_4k/char` | 980.000 µs | ±0.0% |
| `open` | 50.000 ns | ±7.0% |
| `scroll/10` | 5.000 µs | ±0.0% |
| `scroll/100` | 50.000 µs | ±0.0% |' \
        "$(cmd_compare "$work/cmp/base" "$work/cmp/head" --out "$work/cmp/out")"
    check "no candidates without base timings" "" "$(cmd_candidates "$work/cmp/base" "$work/cmp/head")"

    cp "$fixtures/divan-base.txt" "$work/cmp/base/typing.divan.txt"
    cp "$fixtures/divan-base-2.txt" "$work/cmp/base/typing.divan.2.txt"
    check "candidates" "typing	cursor_move_1080p
typing	scroll/100" "$(cmd_candidates "$work/cmp/base" "$work/cmp/head")"
    check "no changed bench without confirming runs" "" "$(cmd_changed "$work/cmp/base" "$work/cmp/head")"
    check "compare without confirming runs" '## Benchmarks, base against head

### Confirmed changes

No confirmed changes.

2 of 2 candidate changes were not timed again in full.' \
        "$(cmd_compare "$work/cmp/base" "$work/cmp/head" --out "$work/cmp/out" | sed '/divan median/,$d')"

    for run in 1 2 3 4; do
        cp "$fixtures/divan.txt" "$work/cmp/head/typing.confirm.$run.txt"
        cp "$fixtures/divan-base.txt" "$work/cmp/base/typing.confirm.$run.txt"
    done
    grep -v cursor_move "$fixtures/divan.txt" >"$work/cmp/head/typing.confirm.3.txt"
    check "compare with confirming runs" '## Benchmarks, base against head

### Confirmed changes

| Bench | Benchmark | Base | Head | Change |
|---|---|---|---|---|
| typing | `scroll/100` | 37.520 µs | 50.000 µs | +33.3% |

1 of 2 candidate changes were not timed again in full.

### typing: divan median

| Benchmark | Base | Head | Change | Noise |
|---|---|---|---|---|
| `cursor_move_1080p` | 1.600 ms | 1.400 ms | -12.5% (not confirmed) | ±0.0% |
| `full_4k/backspace` | – | 3.300 ms | – | – |
| `full_4k/char` | – | 980.000 µs | – | ±0.0% |
| `open` | 50.000 ns | 50.000 ns | +0.0% (noise) | ±7.0% |
| `scroll/10` | 4.000 µs | 5.000 µs | +25.0% (noise) | ±12.5% |
| `scroll/100` | 40.000 µs | 50.000 µs | +25.0% | ±12.4% |' \
        "$(cmd_compare "$work/cmp/base" "$work/cmp/head" --out "$work/cmp/out")"

    check "a confirmed change next to an unconfirmed one lists its bench" typing \
        "$(cmd_changed "$work/cmp/base" "$work/cmp/head")"

    # One bench per mark: base and head of both runs, ns, then the
    # confirming runs of base and of head.
    mkdir -p "$work/changed/base" "$work/changed/head"
    table() {
        local row format='%s  %-8s │ %-8s │ %-8s │ %s\n'
        # shellcheck disable=SC2059
        printf "$format" 'x   ' fastest slowest median mean
        for row in "$@"; do
            # shellcheck disable=SC2059
            printf "$format" "├─ ${row%=*}" '1 ns' '1 ns' "${row#*=} ns" '1 ns'
        done
    }
    bench_of() {
        local name=$1 base=$2 head=$3 again_base=$4 again_head=$5 tree first again run
        for tree in base head; do
            first=$base again=$again_base
            [ "$tree" = base ] || { first=$head; again=$again_head; }
            [ -n "$first" ] || continue
            table "a=$first" "b=$first" >"$work/changed/$tree/$name.divan.txt"
            cp "$work/changed/$tree/$name.divan.txt" "$work/changed/$tree/$name.divan.2.txt"
            for run in 1 2 3 4; do
                [ -z "$again" ] || table "a=$again" "b=$again" >"$work/changed/$tree/$name.confirm.$run.txt"
            done
        done
    }
    bench_of faster 100 80 100 80
    bench_of new "" 80 "" ""
    bench_of same 100 100 "" ""
    bench_of slower 100 120 100 120
    bench_of small 100 104 "" ""
    bench_of unconfirmed 100 120 100 101
    bench_of untimed 100 120 "" ""
    check "candidates of several benches" "faster slower unconfirmed untimed" \
        "$(cmd_candidates "$work/changed/base" "$work/changed/head" | cut -f 1 | uniq | paste -sd ' ')"
    check "benches with a confirmed change, each once" "faster
slower" "$(cmd_changed "$work/changed/base" "$work/changed/head")"

    : >"$work/cmp/base/typing.folded"
    cp "$fixtures/stacks.folded" "$work/cmp/head/typing.folded"
    cmd_compare "$work/cmp/base" "$work/cmp/head" --out "$work/cmp/out" >/dev/null
    check "a recording cut off in base does not stop compare" 0 $?
    check "and gives no differential flamegraph" "" "$(find "$work/cmp/out" -name '*.diff.svg')"

    check "budget table" "## Latency budgets, head

1 of 2 cases within budget. The budgets are for the maintainer's machine: here they inform, and a miss fails nothing.

| Case | Median | Budget | |
|---|---|---|---|
| full blink 4k on llvmpipe (LLVM 19: 256 bits) | 5.12 ms | 13.00 ms | met |
| full wheel 1080p on llvmpipe | 7.00 ms | 6.00 ms | **missed** |" \
        "$(printf '%s\n' 'full blink 4k' 'budget met: full blink 4k on llvmpipe (LLVM 19: 256 bits): 5120 µs of 13000 µs' \
            'budget missed: full wheel 1080p on llvmpipe: 7000 µs of 6000 µs' '1 cases over budget' | cmd_budgets)"
    check "budget table of a failed run" "## Latency budgets, head

No case was held against a budget." "$(echo 'error: could not compile' | cmd_budgets)"

    check "hot table" '### typing: hot functions by self time

| Share | Self | Function |
|---|---|---|
| 50.0% | 50 | `glyph_core::rope::insert` |
| 25.0% | 25 | `glyph_render::prepare` |
| 15.0% | 15 | `draw` |' "$(hot_table typing "$fixtures/stacks.folded" 3)"
    printf 'main;[perf-123.map] 3\nmain;[perf-456.map] 1\nmain;run 4\n' >"$work/jit.folded"
    check "hot table labels JIT code" '| 50.0% | 4 | `[JIT code]` |
| 50.0% | 4 | `run` |' "$(hot_table jit "$work/jit.folded" | tail -n 2)"
    check "hot table escapes" '| 10.0% | 10 | `core::str::<impl str>::len\|x` |' \
        "$(hot_table typing "$fixtures/stacks.folded" 4 | tail -n 1)"

    awk 'BEGIN { for (i = 1; i <= 50000; i++) printf "main;work;function_%06d %d\n", i, i % 97 + 1 }' \
        >"$work/large.folded"
    hot_table large "$work/large.folded" >"$work/large.md"
    check "hot table of a large profile exits 0" 0 $?
    check "hot table of a large profile keeps its rows" 15 "$(grep -c '^| [0-9]' "$work/large.md")"

) || { echo "FAIL: a block stopped early"; echo fail >>"$results"; }

(
    set +e
    bench_crate=$top/crates/glyph-bench

    # Files a Rust file under dir includes from outside dir/fixtures, as
    # "<file>: <path>"; a path that is not one literal counts as outside.
    outside_inputs() {
        local dir=$1 file path
        find "$dir" -name '*.rs' -not -path "$dir/fixtures/*" | sort | while read -r file; do
            grep -ozP 'include(_str|_bytes)?!\s*[(\[{]\s*\K("[^"]*"|[^)\]}]*)' "$file" | tr '\0' '\n' |
                while read -r path; do
                    case $path in
                        \"*\") path=${path//\"/} ;;
                        *) echo "${file#"$dir"/}: $path"; continue ;;
                    esac
                    case $(realpath -m "$(dirname "$file")/$path") in
                        "$(realpath "$dir")"/fixtures/*) ;;
                        *) echo "${file#"$dir"/}: $path" ;;
                    esac
                done
        done
    }
    check "benches include only files of glyph-bench/fixtures" "" "$(outside_inputs "$bench_crate")"
    check "the fixtures are included" 0 "$(grep -rq 'include_str!("../fixtures/' "$bench_crate/benches"; echo $?)"

    mkdir -p "$work/crate/benches/sub" "$work/crate/fixtures"
    cat >"$work/crate/benches/a.rs" <<'RS'
const GOOD: &str = include_str!("../fixtures/a.rs");
const LIVE: &str = include_str!("../../glyph-editor/src/editor.rs");
const WRAPPED: &[u8] = include_bytes!(
    "../../../Cargo.lock"
);
const BUILT: &str = include_str!(concat!("../fixtures/", "a.rs"));
RS
    echo 'const GOOD: &str = include_str!("../../fixtures/a.rs");' >"$work/crate/benches/sub/mod.rs"
    echo 'const ANY: &str = include_str!("../../../x.rs");' >"$work/crate/fixtures/a.rs"
    check "live bench inputs are found" 'benches/a.rs: ../../glyph-editor/src/editor.rs
benches/a.rs: ../../../Cargo.lock
benches/a.rs: concat!("../fixtures/", "a.rs"' "$(outside_inputs "$work/crate")"

) || { echo "FAIL: a block stopped early"; echo fail >>"$results"; }

(
    set +e
    repo=$work/refs
    git init -q -b master "$repo"
    g() { git -C "$repo" -c user.name=t -c user.email=t@t "$@"; }
    commit() { g add -A && g commit -qm "$1" && g rev-parse HEAD; }
    refs() { "$top/ci/profile-refs.sh" "$repo" "$@" 2>&1; }
    field() { sed -n "s/^$1=//p"; }
    version() {
        printf '[workspace.package]\nversion = "%s"\nedition = "2024"\n\n[workspace.dependencies]\ndep = { version = "1" }\n' \
            "$1" >"$repo/Cargo.toml"
        printf 'version = 4\n\n[[package]]\nname = "glyph-core"\nversion = "%s"\n\n[[package]]\nname = "dep"\nversion = "%s"\nsource = "registry"\n' \
            "$1" "$2" >"$repo/Cargo.lock"
    }

    mkdir -p "$repo/crates/a" "$repo/docs" "$repo/.cargo"
    echo 1 >"$repo/crates/a/lib.rs"
    version 0.1.0 1.0.0
    one=$(commit one)
    check "no parent" "profile-refs: head $one has no parent to compare with" "$(refs)"

    echo 2 >"$repo/crates/a/lib.rs"
    two=$(commit two)
    check "source differs" "head=$two
base=$one
same=false
reason=Base \`${one:0:7}\` (head's parent: no earlier successful run), head \`${two:0:7}\`." "$(refs)"

    version 0.1.1 1.0.0
    echo 1 >"$repo/docs/a.md"
    echo 1 >"$repo/.cargo/mutants.toml"
    three=$(commit three)
    check "version, docs and mutants.toml leave the code the same" "head=$three
base=$two
same=true
reason=Base \`${two:0:7}\` (the last profiled commit) and head \`${three:0:7}\` build the same code: head profiled alone, no change column." \
        "$(refs "" "$two")"
    check "the last profiled commit is the base" "$one false" \
        "$(refs "" "$one" | sed -n 's/^base=//p;s/^same=//p' | paste -sd ' ')"
    check "head profiled before" "Base (the last profiled commit) and head are one commit, \`${three:0:7}\`: head profiled alone, no change column." \
        "$(refs "" "$three" | field reason)"
    check "a named base wins over the last run" "$one" "$(refs "$one" "$two" | field base)"
    check "an unknown base is refused" "profile-refs: no commit named nothing" "$(refs nothing)"

    version 0.1.1 1.0.1
    four=$(commit four)
    check "a dependency in Cargo.lock differs" false "$(refs "" "$three" | field same)"
    sed -i 's/dep = .*/dep = { version = "2" }/' "$repo/Cargo.toml"
    commit five >/dev/null
    check "a dependency in Cargo.toml differs" false "$(refs "" "$four" | field same)"
    echo '[build]' >"$repo/.cargo/config.toml"
    commit six >/dev/null
    check "cargo's config differs" false "$(refs | field same)"

    g checkout -q -b side "$two"
    echo 3 >"$repo/crates/a/lib.rs"
    commit side >/dev/null
    check "a last commit that is no ancestor gives the parent" "$two" "$(refs "" "$four" | field base)"
    check "and says so" "Base \`${two:0:7}\` (head's parent: the last profiled commit, \`${four:0:7}\`, is not an ancestor of head), head \`$(g rev-parse HEAD | cut -c 1-7)\`." \
        "$(refs "" "$four" | field reason)"
    g update-ref refs/remotes/origin/topic "$one"
    check "a named base can be a remote branch" "$one" "$(refs topic | field base)"

) || { echo "FAIL: a block stopped early"; echo fail >>"$results"; }

(
    # shellcheck source=ci/pins.sh
    source "$top/ci/pins.sh"
    set +e

    check "workflow pins" "actions/checkout v7 https://github.com/actions/checkout
docker/build-push-action v7 https://github.com/docker/build-push-action
github/codeql-action/init v3 https://github.com/github/codeql-action
actions/cache/restore v6 https://github.com/actions/cache" "$(workflow_pins "$fixtures/workflow.yml")"
    sha=0123456789abcdef0123456789abcdef01234567
    printf '      - uses: docker/build-push-action@%s # v7.4.0\n      - uses: actions/checkout@%s\n' "$sha" "$sha" >"$work/sha.yml"
    check "pins by commit give the tag of their comment" "docker/build-push-action v7.4.0 https://github.com/docker/build-push-action
actions/checkout $sha https://github.com/actions/checkout" "$(workflow_pins "$work/sha.yml")"
    printf 'FROM x\nARG UID=1000\nARG ACTIONLINT_VERSION=v1.7.12\nARG HADOLINT_VERSION=v2.17.0\nARG GITLEAKS_VERSION=v8.30.1\nARG OTHER_VERSION=v1\n' >"$work/Dockerfile"
    check "pins of a Dockerfile" "actionlint v1.7.12 https://github.com/rhysd/actionlint
hadolint v2.17.0 https://github.com/hadolint/hadolint
gitleaks v8.30.1 https://github.com/gitleaks/gitleaks" "$(script_pins "$work/Dockerfile")"
    check "script pins" "hcloud v1.71.0 https://github.com/hetznercloud/cli
actions-runner v2.338.2 https://github.com/actions/runner" "$(script_pins "$fixtures/launcher.sh")"
    check "pins grouped by file" "a v1 u f1,f2
b v2 w f1" "$(printf 'b v2 w f1\na v1 u f1\na v1 u f2\na v1 u f1\n' | group)"
    check "newest tag" v2.10.0 "$(printf '%s\n' v2.9.1 v2.10.0 v3.0.0-rc.1 latest v1 | newest_tag)"
    check "major pin current" current "$(pin_status v7 v7.2.0)"
    check "major pin behind" "v8.0.1 available" "$(pin_status v7 v8.0.1)"
    check "full pin current" current "$(pin_status v1.71.0 v1.71.0)"
    check "full pin behind" "v1.72.0 available" "$(pin_status v1.71.0 v1.72.0)"
    check "no tags" "no release tags" "$(pin_status v1 "")"

) || { echo "FAIL: a block stopped early"; echo fail >>"$results"; }

(
    # shellcheck source=ci/hetzner.sh
    source "$top/ci/hetzner.sh"
    set +e
    types=$fixtures/server-types.json

    check "mutants within the cap, best per vCPU first" "cx53 fsn1 0.04 16
cx43 fsn1 0.0256 8
cx43 nbg1 0.0256 8" "$(rank mutants 0.05 within <"$types")"
    check "mutants over the cap" "cpx51 ash 0.095 16" "$(rank mutants 0.05 over <"$types")"
    check "mutants with fewer vCPUs" "cpx31 fsn1 0.015 4" \
        "$(rank mutants 0.05 within 4 <"$types" | grep cpx31)"
    check "profile within the cap" "ccx23 fsn1 0.048 4" "$(rank profile 0.10 within <"$types")"
    check "profile over the cap" "ccx23 ash 0.12 4" "$(rank profile 0.10 over <"$types")"
    check "named type" "cx43 fsn1 0.0256 8
cx43 nbg1 0.0256 8" "$(rank cx43 "$(default_max_price cx43)" within <"$types")"
    check "nothing under a low cap" "" "$(rank mutants 0.01 within <"$types")"

    check "hours given" "cx43 fsn1 0.0256 8 3" "$(echo "cx43 fsn1 0.0256 8" | MAX_COST='' with_hours 3)"
    check "hours from the cost cap" "cx53 fsn1 0.04 16 20
cx43 fsn1 0.0256 8 24
ccx23 fsn1 0.048 4 16" "$(printf '%s\n' "cx53 fsn1 0.04 16" "cx43 fsn1 0.0256 8" "ccx23 fsn1 0.048 4" |
        MAX_COST=0.80 with_hours "")"
    check "exact hours from the cost cap" "x a 0.1 8 8" "$(echo "x a 0.1 8" | MAX_COST=0.80 with_hours "")"
    check "under one hour skipped" "x a 0.5 8 1" "$(printf '%s\n' "y a 0.9 8" "x a 0.5 8" | MAX_COST=0.80 with_hours "")"

    prices="cx53 fsn1 0.0473 16
cx43 fsn1 0.0256 8
cpx42 fsn1 0.0945 8"
    check "types under the least hours dropped" "cx53 fsn1 0.0473 16 16
cx43 fsn1 0.0256 8 24" "$(MAX_COST=0.80 MIN_HOURS=12 with_hours "" <<<"$prices")"
    check "a higher cost cap keeps the dear type" "cx53 fsn1 0.0473 16 24
cx43 fsn1 0.0256 8 24
cpx42 fsn1 0.0945 8 12" "$(MAX_COST=1.20 MIN_HOURS=12 with_hours "" <<<"$prices")"
    check "exactly the least hours stays" "x a 0.1 8 12" "$(echo "x a 0.1 8" | MAX_COST=1.20 MIN_HOURS=12 with_hours "")"
    check "cost needed, rounded up" 0.31 "$(MIN_HOURS=12 cost_needed <<<"$prices")"
    check "cost needed, whole cents" 1.20 "$(echo "x a 0.1 8" | MIN_HOURS=12 cost_needed)"
    check "cost needed buys the hours" "cx43 fsn1 0.0256 8 12" "$(MAX_COST=0.31 MIN_HOURS=12 with_hours "" <<<"$prices")"

    check "the cost cap shared by three servers" "cx43 fsn1 0.0256 8 15" \
        "$(MAX_COST=1.20 MIN_HOURS=12 SERVERS=3 with_hours "" <<<"$prices")"
    check "cost needed by three servers" 0.93 "$(MIN_HOURS=12 SERVERS=3 cost_needed <<<"$prices")"
    check "cost needed by three servers buys the hours" "cx43 fsn1 0.0256 8 12" \
        "$(MAX_COST=0.93 MIN_HOURS=12 SERVERS=3 with_hours "" <<<"$prices")"

    # A fake hcloud and gh that list the server types and log every
    # other call to $work/up-calls.
    hcloud() {
        if [ "$1 $2" = "server-type list" ]; then
            cat "$types"
        else
            echo "hcloud $*" >>"$work/up-calls"
        fi
    }
    gh() { echo "gh $*" >>"$work/up-calls"; }
    up() {
        (HCLOUD_TOKEN=t GH_TOKEN=t GITHUB_REPOSITORY=o/r MAX_PRICE='' MAX_COST=$1 MIN_HOURS=$2 \
            cmd_up name mutants "${@:3}" 2>&1)
    }
    : >"$work/up-calls"
    for bad in 0 25 012 1.5 twelve; do
        check "least hours $bad refused" "hetzner: MIN_HOURS must be a whole number from 1 to 24, not $bad" "$(up 1.20 "$bad")"
    done
    check "least hours without a cost cap refused" "hetzner: MIN_HOURS needs MAX_COST" "$(up "" 12 3)"
    check "no type runs the least hours" \
        "hetzner: no x86 server type of mutants at 0.05 EUR/h net or less runs 12 h for 0.30 EUR; the cheapest needs MAX_COST 0.31" \
        "$(up 0.30 12)"
    check "no type runs the least hours on each of four servers" \
        "hetzner: no x86 server type of mutants at 0.05 EUR/h net or less runs 12 h for 1.20 EUR shared by 4 servers; the cheapest needs MAX_COST 1.23" \
        "$(SERVERS=4 up 1.20 12)"
    check "a wrong number of servers refused" "hetzner: SERVERS must be a whole number from 1 to 9, not 0" "$(SERVERS=0 up 1.20 12)"
    up 0.30 12 >/dev/null
    check "no type runs the least hours, exit" 1 $?
    check "nothing created when refused" "" "$(cat "$work/up-calls")"
    unset -f hcloud gh up

    # A fake Hetzner project and GitHub. $work/cloud/servers holds
    # "<name> <type> <location>" per server; refuse decides on each new
    # one, by its type, location and the servers there are, and prints
    # Hetzner's error to refuse it. The runners named in $unreachable stay
    # offline.
    cloud=$work/cloud
    declare -A sizes=([cx43]=8 [cx53]=16)
    hcloud() {
        local name=${4:-} type="" location="" jit=""
        case "$1 $2" in
        "server-type list") cat "$types" ;;
        "server describe") grep -q "^$3 " "$cloud/servers" ;;
        "server delete")
            sed -i "/^$3 /d" "$cloud/servers"
            echo "delete $3" >>"$cloud/log"
            ;;
        "server create")
            while [ $# -gt 0 ]; do
                case $1 in
                --type) type=$2 ;;
                --location) location=$2 ;;
                --user-data-from-file) jit=$(grep -o "jit-[0-9]*" "$2") ;;
                esac
                shift
            done
            if refuse "$type" "$location" "$(grep -c . "$cloud/servers")" >&2; then
                echo "refuse $name $type $location" >>"$cloud/log"
                return 1
            fi
            echo "$name $type $location" >>"$cloud/servers"
            echo "create $name $type $location" >>"$cloud/log"
            echo "$jit" >>"$cloud/used"
            ;;
        esac
    }
    gh() {
        local name id
        case "$*" in
        *generate-jitconfig*)
            name=$(printf '%s\n' "$@" | sed -n 's/^name=//p')
            id=$(($(cat "$cloud/next") + 1))
            echo "$id" >"$cloud/next"
            echo "$name $id" >>"$cloud/runners"
            echo "{\"runner\": {\"id\": $id}, \"encoded_jit_config\": \"jit-$id\"}"
            ;;
        *"-X DELETE"*) sed -i "/ ${4##*/}\$/d" "$cloud/runners" ;;
        *--paginate*)
            name=${5#*== \"}
            sed -n "s/^${name%%\"*} //p" "$cloud/runners"
            ;;
        *)
            name=$(sed -n "s/ ${2##*/}\$//p" "$cloud/runners")
            if [[ " $unreachable " == *" $name "* ]]; then echo offline; else echo online; fi
            ;;
        esac
    }
    sleep() { echo "sleep $1" >>"$cloud/log"; }
    sold_out() { echo "hcloud: error during placement (resource_unavailable, 6d42)"; }
    limited() { echo "hcloud: shared core limit exceeded (resource_limit_exceeded, 0e61)"; }
    cores() {
        local type n=0
        while read -r _ type _; do n=$((n + sizes[$type])); done <"$cloud/servers"
        echo "$n"
    }
    up() {
        rm -rf "$cloud"
        mkdir "$cloud"
        : >"$cloud/servers"
        : >"$cloud/runners"
        : >"$cloud/log"
        echo 0 >"$cloud/next"
        : >"$cloud/output"
        (
            set -e
            export TMPDIR=$cloud
            HCLOUD_TOKEN=t GH_TOKEN=t GITHUB_REPOSITORY=o/r MAX_PRICE='' MAX_COST=1.20 MIN_HOURS=12 \
                GITHUB_OUTPUT=$cloud/output cmd_up s "$@"
        ) >"$cloud/out" 2>&1
        echo $? >"$cloud/exit"
    }
    left() { cat "$cloud/exit" "$cloud/servers" "$cloud/runners"; }
    unreachable=""

    refuse() { return 1; }
    SERVERS=2 up mutants
    check "all servers come: names and one type" "0
s-0 cx53 fsn1
s-1 cx53 fsn1
s-0 1
s-1 2" "$(left)"
    check "all servers come: one set of outputs" "server-type=cx53
location=fsn1
price-hourly=0.04
hours=15
job-minutes=890" "$(cat "$cloud/output")"

    SERVERS=1 up mutants
    check "one server of a run with parts is numbered" "s-0 cx53 fsn1" "$(cat "$cloud/servers")"

    refuse() { [ "$2" = fsn1 ] && [ "$3" -ge 1 ] && sold_out; }
    SERVERS=3 up cx43
    check "servers of one type in two locations" "0
s-0 cx43 fsn1
s-1 cx43 nbg1
s-2 cx43 nbg1
location=fsn1,nbg1" "$(cat "$cloud/exit" "$cloud/servers"; grep location "$cloud/output")"

    refuse() { [ "$3" -ge 2 ] && sold_out; }
    SERVERS=3 up mutants
    check "the last server sold out: none left" 1 "$(left)"
    check "the last server sold out: five tries" "4 sleep 60" "$(grep sleep "$cloud/log" | uniq -c | sed 's/^ *//')"
    check "the last server sold out: reason" \
        "hetzner: 3 servers of one type at 0.05 EUR/h net or less could not be created in 5 tries; over it: cpx51/ash 0.095" \
        "$(tail -n 1 "$cloud/out" | cut -d ' ' -f 1-24)"
    check "no outputs without all servers" "" "$(cat "$cloud/output")"
    check "no two servers start with one runner config" "" "$(sort "$cloud/used" | uniq -d)"

    # A project limit of 16 vCPUs.
    refuse() { [ "$(($(cores) + ${sizes[$1]}))" -gt 16 ] && limited; }
    SERVERS=3 up cx43
    check "the limit stops the third: none left" 1 "$(left)"
    check "the limit stops the third: no waiting, one location" "create s-0 cx43 fsn1
create s-1 cx43 fsn1
refuse s-2 cx43 fsn1
delete s-0
delete s-1" "$(cat "$cloud/log")"
    check "the limit stops the third: reason" \
        "hetzner: the limits of the Hetzner project do not allow 3 servers of one type at 1000 EUR/h net or less: shared core limit exceeded (resource_limit_exceeded, 0e61); use fewer servers or raise the limit (Hetzner console, Limits)" \
        "$(tail -n 1 "$cloud/out")"

    SERVERS=2 up mutants
    check "the limit stops the second cx53: two cx43" "0
s-0 cx43 fsn1
s-1 cx43 fsn1
server-type=cx43" "$(cat "$cloud/exit" "$cloud/servers"; grep server-type "$cloud/output")"

    refuse() {
        # shellcheck disable=SC2317 # up calls it through hcloud
        if [ "$1" = cx53 ]; then limited; else [ "$(grep -c sleep "$cloud/log")" -lt 2 ] && sold_out; fi
    }
    SERVERS=2 up mutants
    check "a limited type is not tried again while another is sold out" "1 cx53
0
s-0 cx43 fsn1
s-1 cx43 fsn1" "$(grep -c 'refuse.*cx53' "$cloud/log") cx53
$(cat "$cloud/exit" "$cloud/servers")"

    refuse() { return 1; }
    unreachable=s-1
    SERVERS=2 up mutants
    check "a runner never online: none left" 1 "$(left)"
    check "a runner never online: reason" "hetzner: not online within 10 minutes: runner s-1" "$(tail -n 1 "$cloud/out")"
    check "a runner never online: no outputs" "" "$(cat "$cloud/output")"
    unreachable=""

    (unset SERVERS; up mutants)
    check "without SERVERS: one server with the plain name" "0
s cx53 fsn1
s 1" "$(left)"
    (unset SERVERS; MAX_COST='' up mutants)
    check "without SERVERS: job minutes" "job-minutes=1430" "$(grep job-minutes "$cloud/output")"

    down() { (HCLOUD_TOKEN=t GH_TOKEN=t GITHUB_REPOSITORY=o/r cmd_down s 2>&1) >/dev/null; }
    SERVERS=3 up mutants
    sed -i '/^s-1 /d' "$cloud/servers"
    SERVERS=3 down
    check "down deletes what is left of all servers" "0 " "$? $(cat "$cloud/servers" "$cloud/runners")"

    # A cancelled job: the signal comes while up waits for the runners.
    unreachable=s-1
    sleep() { kill -TERM "$BASHPID"; }
    SERVERS=2 up mutants
    check "a cancelled up leaves nothing" 1 "$(left)"
    check "up leaves no runner config on disk" "" "$(find "$cloud" -mindepth 1 -name 'tmp.*')"
    unset -f hcloud gh sleep refuse up down left cores sold_out limited

    check "billed, under an hour" "Server cost: 1 h × 0.0256 EUR/h = 0.0256 EUR net" "$(billed 3180 0.0256)"
    check "billed, started hours" "Server cost: 3 h × 0.04 EUR/h = 0.1200 EUR net" "$(billed 7201 0.04)"
    check "billed, exact hours" "Server cost: 2 h × 0.04 EUR/h = 0.0800 EUR net" "$(billed 7200 0.04)"
    check "billed, at once" "Server cost: 1 h × 0.04 EUR/h = 0.0400 EUR net" "$(billed 0 0.04)"

    # A fake gh answering each run list with the next of the JSON
    # replies in $work/gh, one per line, through its --jq filter.
    gh() {
        local filter="" calls
        while [ $# -gt 0 ]; do
            [ "$1" = --jq ] && filter=$2
            shift
        done
        calls=$(($(cat "$work/gh-calls") + 1))
        echo "$calls" >"$work/gh-calls"
        sed -n "${calls}p" "$work/gh" | jq -r "$filter"
    }
    passed() {
        echo 0 >"$work/gh-calls"
        printf '%s\n' "$@" >"$work/gh"
        (GH_TOKEN=t GITHUB_REPOSITORY=o/r POLL=0 cmd_ci_passed abc123 "${minutes:-1}" 2>&1)
    }
    url='"url": "https://github.com/o/r/actions/runs/1"'
    check "ci passed" "CI passed on abc123: https://github.com/o/r/actions/runs/1" \
        "$(passed "[{\"status\": \"completed\", \"conclusion\": \"success\", $url}]")"
    check "ci waited for" "CI on abc123 is queued: https://github.com/o/r/actions/runs/1
CI on abc123 is in_progress: https://github.com/o/r/actions/runs/1
CI passed on abc123: https://github.com/o/r/actions/runs/1" "$(passed \
        "[{\"status\": \"queued\", \"conclusion\": null, $url}]" \
        "[{\"status\": \"in_progress\", \"conclusion\": \"\", $url}]" \
        "[{\"status\": \"completed\", \"conclusion\": \"success\", $url}]")"
    check "ci failed" "hetzner: CI on abc123 ended failure: https://github.com/o/r/actions/runs/1" \
        "$(passed "[{\"status\": \"completed\", \"conclusion\": \"failure\", $url}]")"
    passed "[{\"status\": \"completed\", \"conclusion\": \"cancelled\", $url}]" >/dev/null
    check "ci cancelled refused" 1 $?
    check "ci never run" "hetzner: no CI run on abc123: push it to master or run CI on it first" \
        "$(passed "[]")"
    check "ci still running at the limit" "CI on abc123 is in_progress: https://github.com/o/r/actions/runs/1
hetzner: CI on abc123 did not finish within 0 minutes" \
        "$(minutes=0 passed "[{\"status\": \"in_progress\", \"conclusion\": null, $url}]")"
    unset -f gh

) || { echo "FAIL: a block stopped early"; echo fail >>"$results"; }

(
    # shellcheck source=docker/fuzz.sh
    source "$top/docker/fuzz.sh"
    set +e

    check "this repo's fuzz targets" "lsp_framer lsp_message agent_messages sftp_packet ssh_config git_output config syntax_edits core_edits" \
        "$(targets | paste -sd ' ')"
    crate=$work/fuzz
    mkdir -p "$crate/artifacts/a" "$crate/corpus/a"
    printf '[package]\nname = "x"\n\n[[bin]]\nname = "a"\npath = "fuzz_targets/a.rs"\n\n[[bin]]\nname = "b_c"\n\n[dependencies]\nname = "y"\n' >"$crate/Cargo.toml"
    check "targets named" b_c "$(chosen b_c)"
    refused() { ("$@" 2>&1); }
    check "unknown target refused" "fuzz: no fuzz target named b; there are: a b_c" "$(refused chosen b)"
    check "batch without minutes refused" "fuzz: batch needs the minutes per target, not 'a'" "$(refused cmd_batch a)"
    check "batch of no minutes refused" "fuzz: batch needs the minutes per target, not '0'" "$(refused cmd_batch 0)"
    (cmd_batch 5 nothing >/dev/null 2>&1)
    check "batch of an unknown target, exit" 2 $?
    check "run without a target refused" "fuzz: run needs a target" "$(refused cmd_run)"
    check "flags before -- refused" "fuzz: libFuzzer's flags go after --" "$(refused cmd_run a -runs=1)"
    cargo_fuzz() { echo "$*"; }
    check "run passes libFuzzer's flags" "run a -- -timeout=30 -rss_limit_mb=4096 -len_control=0 -runs=1" "$(cmd_run a -- -runs=1)"
    check "run takes input files" "run a x/crash-1 -- -timeout=30 -rss_limit_mb=4096 -len_control=0" "$(cmd_run a x/crash-1)"
    cargo_fuzz() { [ "$1 $2" != "run a" ] && echo "$1 $2"; }
    check "a batch goes on after a crash" "cmin a
run b_c
cmin b_c" "$(cmd_batch 1 | grep -v '^==')"
    (cmd_batch 1 >/dev/null)
    check "a batch with a crash fails" 1 $?
    (cmd_batch 1 b_c >/dev/null)
    check "a batch without one does not" 0 $?
    check "hours of two targets" 2 "$(cmd_hours 20)"
    check "hours of one target" 1 "$(cmd_hours 7 a)"
    check "too many hours refused" "fuzz: 2 targets at 900 minutes take 31 hours, more than 24" "$(refused cmd_hours 900)"

    printf 'xyz' >"$crate/artifacts/a/crash-1"
    touch "$crate/corpus/a/1" "$crate/corpus/a/2"
    check "summary with a crash" '| a | 1 | 2 |
| b_c | 0 | 0 |
- `a/crash-1` (3 bytes)' "$(cmd_summary | grep -e '^| [ab]' -e '^- ')"
    check "summary without one" '## Fuzzing

| Target | Crashes | Corpus |
|---|---|---|
| b_c | 0 | 0 |' "$(cmd_summary b_c)"

) || { echo "FAIL: a block stopped early"; echo fail >>"$results"; }

(
    # shellcheck source=docker/coverage.sh
    source "$top/docker/coverage.sh"
    set +e

    printf '%s' '{"data": [{"files": [
        {"filename": "/workspace/crates/glyph-b/src/a.rs", "summary": {"lines": {"count": 100, "covered": 90}}},
        {"filename": "/workspace/crates/glyph-a/src/a.rs", "summary": {"lines": {"count": 200, "covered": 199}}},
        {"filename": "/workspace/crates/glyph-b/src/b.rs", "summary": {"lines": {"count": 200, "covered": 100}}}
    ]}]}' >"$work/coverage.json"
    check "coverage per crate, least first" "## Line coverage

| Crate | Lines | Covered | Share |
|---|---|---|---|
| glyph-b | 300 | 190 | 63.3 % |
| glyph-a | 200 | 199 | 99.5 % |
| All | 500 | 389 | 77.8 % |

## Most lines not run

| File | Lines | Not run |
|---|---|---|
| glyph-b/src/b.rs | 200 | 100 |
| glyph-b/src/a.rs | 100 | 10 |
| glyph-a/src/a.rs | 200 | 1 |" "$(main table "$work/coverage.json")"
    jq -n '{data: [{files: [range(25) | {filename: "/w/crates/g/src/\(. + 10).rs", summary: {lines: {count: 50, covered: (if . < 3 then 50 else . end)}}}]}]}' >"$work/coverage-many.json"
    many="$(main table "$work/coverage-many.json" | grep '^| g/')"
    check "files with lines not run, at most 20" 20 "$(wc -l <<<"$many")"
    check "the file with most of them first, covered ones left out" "| g/src/13.rs | 50 | 47 |" "$(head -n 1 <<<"$many")"
    (main --bogus >/dev/null 2>&1)
    check "unknown coverage argument refused" 2 $?
    (main table >/dev/null 2>&1)
    check "coverage table without a file refused" 2 $?

) || { echo "FAIL: a block stopped early"; echo fail >>"$results"; }

(
    # shellcheck source=ci/slow-tests.sh
    source "$top/ci/slow-tests.sh"
    set +e

    check "seconds of s" 10 "$(seconds_of 10s)"
    check "seconds of m" 120 "$(seconds_of 2m)"
    check "seconds of ms" 0.5 "$(seconds_of 500ms)"
    seconds_of 10 >/dev/null
    check "duration without unit refused" 1 $?

    printf '[profile.default]\nslow-timeout = { period = "60s", terminate-after = 5 }\n\n[profile.mutants]\nfail-fast = true\nslow-timeout = { period = "10s", terminate-after = 2 }\n' >"$work/n1.toml"
    check "mutants limit" 20 "$(mutants_limit "$work/n1.toml")"
    printf '[profile.default]\nslow-timeout = { period = "60s", terminate-after = 5 }\n\n[profile.mutants]\nfail-fast = true\n' >"$work/n2.toml"
    (mutants_limit "$work/n2.toml" 2>/dev/null)
    check "mutants limit not set" 1 $?
    printf '[profile.mutants]\nslow-timeout = { period = "5s" }\n' >"$work/n3.toml"
    (mutants_limit "$work/n3.toml" 2>/dev/null)
    check "mutants limit without terminate-after" 1 $?
    cat "$work/n1.toml" - >"$work/n4.toml" <<'EOF'

[[profile.mutants.overrides]]
filter = """
binary_id(=glyph-editor::editor) & (
    test(=grep::the_cap_shows_in_the_count)
    | test(=grep::renamed)
)
"""
priority = -100

[[profile.mutants.overrides]]
filter = 'binary_id(=glyph-core) & test(=rope::tests::kept_edges_match_fresh_ones_with_a_tree)'
priority = -50

[profile.health]
fail-fast = false
EOF
    listed="glyph-editor::editor grep::the_cap_shows_in_the_count
glyph-editor::editor grep::renamed
glyph-core rope::tests::kept_edges_match_fresh_ones_with_a_tree"
    check "overrides with only a priority are read" "$listed" "$(prioritized_tests "$work/n4.toml")"
    check "mutants limit beside priorities" 20 "$(mutants_limit "$work/n4.toml")"
    check "a listed test missing from the report" "glyph-editor::editor grep::renamed" \
        "$(missing_tests "$fixtures/junit.xml" "$listed")"
    check "no overrides, no listed tests" "" "$(prioritized_tests "$work/n1.toml")"
    check "no listed tests, none missing" "" "$(missing_tests "$fixtures/junit.xml" "")"
    sed 's/^priority = -50$/&\nslow-timeout = "60s"/' "$work/n4.toml" >"$work/n5.toml"
    (prioritized_tests "$work/n5.toml" >/dev/null 2>&1)
    check "an override with a time limit too refused" 1 $?
    sed '/^priority = -50$/d' "$work/n4.toml" >"$work/n6.toml"
    (prioritized_tests "$work/n6.toml" >/dev/null 2>&1)
    check "an override without a priority refused" 1 $?
    sed 's/test(=grep::renamed)/test(renamed)/' "$work/n4.toml" >"$work/n7.toml"
    (prioritized_tests "$work/n7.toml" >/dev/null 2>&1)
    check "an override not naming its tests in full refused" 1 $?
    check "this repo's tests started last are read" 0 "$( (prioritized_tests "$top/.config/nextest.toml" >/dev/null) && echo 0)"
    check "this repo's mutants limit is read" 0 "$( (mutants_limit "$top/.config/nextest.toml" >/dev/null) && echo 0)"

    check "slow tests of pure crates" "12.262 glyph-editor::editor grep::the_cap_shows_in_the_count
10.500 glyph-core rope::tests::kept_edges_match_fresh_ones_with_a_tree" \
        "$(slow_tests "$fixtures/junit.xml" 10 glyph-core glyph-editor)"
    check "no slow tests under a high budget" "" "$(slow_tests "$fixtures/junit.xml" 13 glyph-core glyph-editor)"
    check "a crate name is matched whole" "" "$(slow_tests "$fixtures/junit.xml" 10 glyph-edito glyph)"

    # log <name> <failed> <"STATUS seconds test">...: a log of a mutation run.
    out=$work/slow-run
    mkdir -p "$out/log"
    log() {
        local file=$out/log/$1.log failed=$2 status seconds name
        shift 2
        printf '*** %s\n' "$file" >"$file"
        for line in "$@"; do
            read -r status seconds name <<<"$line"
            printf '%12s [%8ss] (1/9) glyph-core %s\n' "$status" "$seconds" "$name" >>"$file"
        done
        printf '     Summary [  20.000s] 9 tests run: 8 passed%s, 0 skipped\n' "$failed" >>"$file"
    }
    log baseline "" "PASS 0.100 tests::fast" "PASS 10.000 tests::half"
    check "no slow test in a run" "" "$(slow_in_logs "$out" 10)"
    check "a run without slow tests says nothing" "" "$(main --mutants "$out")"
    log baseline "" "PASS 0.100 tests::fast" "SLOW 10.000 tests::slow" "PASS 12.500 tests::slow"
    check "a slow test without mutations" "12.500 glyph-core tests::slow" "$(slow_in_logs "$out" 10)"
    check "a slow test is named and passes" "tests over 10 s, half the 20 s a test gets; over the limit no mutant can be tested:
  12.500 s  glyph-core tests::slow
0" "$(main --mutants "$out"; echo $?)"
    log baseline ", 1 timed out" "TIMEOUT 20.004 tests::slow"
    check "a test out of time without mutations" "20.004 glyph-core tests::slow" "$(slow_in_logs "$out" 10)"
    log baseline "" "PASS 2.900 tests::slow" "PASS 0.100 tests::fast"
    log missed1 "" "PASS 17.000 tests::slow" "PASS 0.100 tests::fast"
    log missed2 "" "PASS 16.000 tests::slow" "PASS 15.000 tests::fast"
    log missed3 "" "PASS 9.000 tests::slow" "PASS 0.100 tests::fast"
    log caught ", 1 failed" "PASS 19.000 tests::fast" "FAIL 0.100 tests::other"
    log caught2 ", 1 failed" "PASS 19.000 tests::fast" "FAIL 0.100 tests::other"
    log caught3 ", 1 failed" "PASS 19.000 tests::fast" "FAIL 0.100 tests::other"
    check "a test slow only beside mutants, by its median" "16.000 glyph-core tests::slow" "$(slow_in_logs "$out" 10)"
    (main --mutants "$work/none" 2>/dev/null)
    check "a run without logs refused" 1 $?

) || { echo "FAIL: a block stopped early"; echo fail >>"$results"; }

(
    # shellcheck source=ci/code-map-paths.sh
    source "$top/ci/code-map-paths.sh"
    set +e

    tree=$work/tree
    mkdir -p "$tree/crates/glyph-x/src/lsp" "$tree/crates/glyph-x/queries/rust" "$tree/crates/glyph-y/src" "$tree/docs"
    touch "$tree/crates/glyph-x/src/a.rs" "$tree/crates/glyph-x/src/lsp/b.rs" "$tree/crates/glyph-y/src/c.rs" "$tree/Cargo.toml"
    printf '# Map\n\n| Crate | Files |\n|---|---|\n| `glyph-x` | `a.rs` (the `A` type, `a::f()`), `lsp/` (`b.rs`), `../queries/<grammar>/`, `Cargo.toml` |\n\n| Domain | Request (`glyph-x`) | Handler (`glyph-y`) |\n|---|---|---|\n| `X` | `lsp/b.rs` | `c.rs` |\n' >"$work/m1.md"
    check "every kind of path found" "" "$(missing_paths "$work/m1.md" "$tree")"
    check "paths a table names" "5	glyph-x	
5	glyph-x	a.rs
5	glyph-x	lsp/
5	glyph-x	b.rs	lsp/
5	glyph-x	../queries/	lsp/
5	glyph-x	Cargo.toml	lsp/	../queries/
9	glyph-x	lsp/b.rs
9	glyph-y	c.rs" "$(table_paths "$work/m1.md")"
    sed 's/`a.rs`/`gone.rs`/; s/`c.rs`/`d.rs`/' "$work/m1.md" >"$work/m2.md"
    check "renamed paths named" "5	glyph-x	gone.rs
9	glyph-y	d.rs" "$(missing_paths "$work/m2.md" "$tree")"
    sed 's/`lsp\/` (`b.rs`)/(`b.rs`)/' "$work/m1.md" >"$work/m3.md"
    check "a bare name needs its folder before it" "5	glyph-x	b.rs" "$(missing_paths "$work/m3.md" "$tree")"
    sed 's/`glyph-x` |/`glyph-z` |/' "$work/m1.md" >"$work/m4.md"
    check "a missing crate named" "5	glyph-z	crates/glyph-z/src/" "$(missing_paths "$work/m4.md" "$tree" | head -1)"
    check "this repo's code map holds" "" "$(missing_paths "$top/docs/architecture/code-map.md" "$top")"

) || { echo "FAIL: a block stopped early"; echo fail >>"$results"; }

(
    hook=$top/.githooks/pre-commit
    repo=$work/hooked
    git init -q "$repo"
    cd "$repo" || exit
    commit() { git -c user.name=t -c user.email=t@t -c core.hooksPath="$top/.githooks" commit -qm x "$@" >/dev/null 2>&1; }
    echo 'nothing here' >notes
    git add notes
    "$hook" >/dev/null 2>&1
    check "the hook passes a clean change" 0 $?
    commit
    check "a clean change is committed" 0 $?
    # Put together here, so that the scan of this repository does not find it.
    printf 'aws_key = "AKIA%s"\n' Z7QW3RTY5PLM2KXV >notes
    "$hook" >/dev/null 2>&1
    check "the hook leaves out what is not staged" 0 $?
    commit -a
    check "commit -a of a key is stopped" 1 $?
    git add notes
    "$hook" >/dev/null 2>&1
    check "the hook stops a staged key" 1 $?

    mkdir "$work/no-gitleaks"
    for tool in sh git id env realpath; do ln -s "$(command -v "$tool")" "$work/no-gitleaks/$tool"; done
    printf '#!/bin/sh\necho "$@"\nexit 3\n' >"$work/no-gitleaks/docker"
    chmod +x "$work/no-gitleaks/docker"
    check "without gitleaks the dev container scans the commit's index" \
        "compose run --rm -T -e GIT_INDEX_FILE=/workspace/.git/next.lock dev gitleaks git --pre-commit --staged --redact --verbose --no-banner ." \
        "$(PATH=$work/no-gitleaks GIT_INDEX_FILE=.git/next.lock "$hook")"
    (PATH=$work/no-gitleaks "$hook" >/dev/null)
    check "the container's exit code is the hook's" 3 $?

) || { echo "FAIL: a block stopped early"; echo fail >>"$results"; }

passed=$(grep -c pass "$results")
failed=$(grep -c fail "$results")
echo "ci/test.sh: $passed passed, $failed failed"
[ "$failed" -eq 0 ]
