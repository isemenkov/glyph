#!/usr/bin/env bash
# Mutation run records: whether a run is due by the `Last run:` and `Last
# full run:` lines of docs/architecture/testing.md and the history since
# their commits, and a Markdown summary of mutants.out/ that says whether
# the run's verdicts hold. The pure crates are the list in docker/mutants.sh.
set -euo pipefail
shopt -s inherit_errexit

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
repo=$root
testing_md=$root/docs/architecture/testing.md
due_days=14
full_due_days=90
not_due=2

read -ra crates <<<"$(sed -n 's/^crates=(\(.*\))$/\1/p' "$root/docker/mutants.sh")"
[ ${#crates[@]} -gt 0 ] || {
    echo "mutants-due: no crates=(...) line in docker/mutants.sh" >&2
    exit 1
}

usage() {
    cat <<'EOF'
usage: ci/mutants-due.sh <command>

  due                  exit 0 when a mutation run is due, 2 when not, with
                       the scope to run: changed when the last run is 14
                       or more days old, full when the last full run is 90
                       or more, each only if a pure crate changed since
  since <rev|last>     the revision whose changed functions to test; last:
                       the last run's commit, nothing when it is not
                       recorded, as every function counts as changed then
  summary [dir]        whether the run in dir (mutants.out) holds and is
                       complete, its mutants per crate and, when it can be
                       recorded, the lines to record, as Markdown; dir may
                       hold the parts of a run, as join leaves them
  failed-tests [dir]   save the failed tests of each mutant from the logs of
                       the run in dir (mutants.out), which the summary then
                       does not need, to failed-tests.txt beside them
  tested <dir>         fail unless the run or part in dir has a verdict on
                       each of its mutants and, a whole run, holds
  parts <n>            the parts of a new run on n servers, as JSON
  join <new> <earlier> <out>
                       move the parts of a run to out: the ones in new/*/,
                       and from earlier, the run they resume, the parts
                       that new has no record of
  record-line <changed|full> <date> <commit>
                       the lines of docs/architecture/testing.md that a
                       complete run of the scope sets
  run-config           .cargo/mutants.toml for a run: the equivalent
                       mutants are not excluded, they run as controls
  seed <commit>        the property tests' seed for a run of commit (full
                       hash); MUTANTS_SEED overrides it
  resumable <dir> <commit> [list] [part]
                       fail unless the run in dir can be resumed on commit,
                       with the mutants in the file list, as part k/n (0/1:
                       the whole run)
  resume-point <dir> <head> <changed|full|diff>
                       the commit, scope and unfinished parts the run in dir
                       goes on with, as commit=<hash>, scope=<scope> and
                       parts=<JSON>; fail unless it can be resumed, its
                       commit is head or an ancestor of it, and its scope is
                       the given one
EOF
}

die() {
    echo "mutants-due: $*" >&2
    exit 1
}

join() {
    local IFS=,
    local text="$*"
    echo "${text//,/, }"
}

# Prints "<date> <commit>" of the first line with the label (`Last run`
# or `Last full run`), `-` for a commit that is not recorded.
last_run() {
    awk -v label="${2:-Last run}: " '
        { sub(/^[[:space:]]+/, "") }
        index($0, label) == 1 {
            $0 = substr($0, length(label) + 1)
            commit = "-"
            if (NF >= 2 && $2 ~ /^\([0-9a-fA-F]+\)$/) {
                commit = substr($2, 2, length($2) - 2)
            }
            print $1, commit
            found = 1
            exit
        }
        END { if (!found) exit 1 }
    ' "$1"
}

days_of() {
    [[ $1 =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || return 1
    local secs
    secs=$(date -u -d "$1" +%s 2>/dev/null) || return 1
    echo $((secs / 86400))
}

today() {
    date -u +%F
}

crates_of_paths() {
    local paths krate
    paths=$(cat)
    for krate in "${crates[@]}"; do
        if grep -q -e "^crates/$krate/" <<<"$paths"; then
            echo "$krate"
        fi
    done
}

changed_paths() {
    git -C "$repo" log --format= --name-only "$1..HEAD" --
}

# Prints the reason; returns 0 when due.
decide() {
    local what=$1 days=$2 age=$3 commit=$4
    shift 4
    if [ "$age" -lt "$days" ]; then
        echo "not due: the $what is $age days old, under $days"
        return 1
    elif [ $# -eq 0 ]; then
        echo "not due: no pure crate changed since the $what"
        return 1
    elif [ "$commit" = - ]; then
        echo "due: the $what is $age days old and its commit is not recorded, so every pure crate counts as changed"
    else
        echo "due: the $what is $age days old and $(join "$@") changed since"
    fi
}

record() {
    last_run "$testing_md" "$1" ||
        die "$testing_md has no \`$1: YYYY-MM-DD (<commit>)\` line"
}

# due_since <label> <days>: the record of a kind of run, the crates changed
# since and the reason; returns 0 when due.
due_since() {
    local label=$1 days=$2 fields date commit ran now age list
    local name=${label,} changed=()
    fields=$(record "$label")
    read -r date commit <<<"$fields"
    ran=$(days_of "$date") || die "\`$date\` in $testing_md is not a date"
    now=$(days_of "$(today)")
    age=$((now - ran))
    if [ "$commit" = - ]; then
        changed=("${crates[@]}")
        echo "$name: $date, commit not recorded ($age days ago)"
    else
        list=$(changed_paths "$commit") || die "cannot read the history since $commit, the commit of the $name"
        list=$(crates_of_paths <<<"$list")
        [ -z "$list" ] || mapfile -t changed <<<"$list"
        echo "$name: $date at $commit ($age days ago)"
    fi
    if [ ${#changed[@]} -eq 0 ]; then
        echo "changed crates: none"
    else
        echo "changed crates: $(join "${changed[@]}")"
    fi
    decide "$name" "$days" "$age" "$commit" "${changed[@]}"
}

cmd_due() {
    local scope=""
    # Checked first: errors inside a condition do not stop the script.
    record "Last run" >/dev/null
    record "Last full run" >/dev/null
    if due_since "Last run" "$due_days"; then
        scope=changed
    fi
    echo
    if due_since "Last full run" "$full_due_days"; then
        scope=full
    fi
    echo
    case $scope in
        full) echo "scope to run: full, which tests the changed functions too" ;;
        changed) echo "scope to run: changed" ;;
        *)
            echo "no run is due"
            exit "$not_due"
            ;;
    esac
}

cmd_since() {
    [ $# -eq 1 ] || die "since needs a revision, or last"
    local fields date commit
    if [ "$1" != last ]; then
        echo "$1"
        return
    fi
    fields=$(record "Last run")
    read -r date commit <<<"$fields"
    if [ "$commit" = - ]; then
        echo "the last run ($date) has no commit recorded: every function counts as changed" >&2
        return
    fi
    echo "$commit"
}

# The lines a complete run of a scope sets, from its date and commit.
record_line() {
    [ $# -eq 3 ] || die "record-line needs a scope, a date and a commit"
    local value="$2 (${3:0:7})"
    # shellcheck disable=SC2016 # literal backticks
    printf 'Record this run in docs/architecture/testing.md:\n`Last run: %s`\n' "$value"
    # shellcheck disable=SC2016 # literal backticks
    [ "$1" != full ] || printf '`Last full run: %s`\n' "$value"
}

# cargo-mutants' configuration without the equivalent mutants' exclusions,
# so that they run as controls.
run_config() {
    awk '
        /^[[:space:]]*# Equivalent mutants:/ { skip = found = 1 }
        skip && /^\]/ { skip = 0 }
        !skip
        END { if (!found) exit 1 }
    ' "${1:-$root/.cargo/mutants.toml}" ||
        die "no \`# Equivalent mutants:\` line in .cargo/mutants.toml"
}

# The property tests' seed for a run of a commit, from its full hash.
seed_of() {
    echo "${MUTANTS_SEED:-$((16#${1:0:8}))}"
}

# A field of run.json, which docker/mutants.sh writes one per line.
run_field() {
    sed -n "s/^ *\"$2\": \"\(.*\)\",\{0,1\}\$/\1/p" "$1/run.json"
}

# The run in dir, then the ones it resumes.
run_dirs() {
    local dir=$1
    while [ -d "$dir" ]; do
        echo "$dir"
        dir=$dir/earlier
    done
}

# The directories of a run's parts, none when it ran as a whole.
part_dirs() {
    local dir
    for dir in "$1"/part-*-of-*/; do
        [ ! -d "$dir" ] || echo "${dir%/}"
    done
}

part_name() {
    sed -n 's|^.*/part-\([0-9]*\)-of-\([0-9]*\)$|\1/\2|p' <<<"$1"
}

# The part, k/n, that the run in dir is; runs without one are whole.
part_of() {
    local part=""
    [ ! -f "$1/run.json" ] || part=$(run_field "$1" part)
    echo "${part:-0/1}"
}

all_parts() {
    local k
    for ((k = 0; k < $1; k++)); do echo "$k/$1"; done
}

# The parts of the run in dir that left no record.
missing_parts() {
    local dirs count
    dirs=$(part_dirs "$1")
    count=$(part_name "$(head -n 1 <<<"$dirs")")
    comm -23 <(all_parts "${count#*/}" | sort) \
        <(while read -r dir; do part_name "$dir"; done <<<"$dirs" | sort) | sort -n
}

# Whether the parts in dir belong to one run: the same commit, seed, scope
# and mutants to divide, each in the directory of its own name.
one_run() {
    local dir name key first="" count=""
    while read -r dir; do
        name=$(part_name "$dir")
        for key in run.json all.txt whole.txt; do
            [ -f "$dir/$key" ] || return 1
        done
        [ "$(part_of "$dir")" = "$name" ] || return 1
        if [ -z "$first" ]; then
            first=$dir
            count=${name#*/}
            continue
        fi
        [ "${name#*/}" = "$count" ] || return 1
        for key in commit seed scope; do
            [ "$(run_field "$dir" "$key")" = "$(run_field "$first" "$key")" ] || return 1
        done
        cmp -s "$dir/whole.txt" "$first/whole.txt" || return 1
    done < <(part_dirs "$1")
}

# "<crate>\t<verdict>\t<control: 0 or 1>\t<mutant>" per mutant of the run
# in dir, of all its parts together. A resumed run's own verdict wins over
# the earlier run's; mutants without one are untested, a missing part's too.
verdicts() {
    local dir kind part list=all
    local files=() parts=("$1")
    dir=$(part_dirs "$1")
    if [ -n "$dir" ]; then
        mapfile -t parts <<<"$dir"
        list=whole
    fi
    for kind in "$list" controls; do
        [ ! -f "${parts[0]}/$kind.txt" ] || files+=("${parts[0]}/$kind.txt")
    done
    for part in "${parts[@]}"; do
        while read -r dir; do
            for kind in missed timeout caught unviable; do
                [ ! -f "$dir/$kind.txt" ] || files+=("$dir/$kind.txt")
            done
        done < <(run_dirs "$part")
    done
    [ ${#files[@]} -gt 0 ] || return 0
    awk '
        FNR == 1 {
            kind = FILENAME
            sub(/.*\//, "", kind)
            sub(/\.txt$/, "", kind)
        }
        {
            gsub(/^[ \t]+|[ \t]+$/, "")
            if ($0 == "") next
            if (kind == "controls") {
                control[$0] = 1
                next
            }
            if (!($0 in verdict)) names[++n] = $0
            if (!($0 in verdict) || verdict[$0] == "untested") {
                verdict[$0] = kind == "all" || kind == "whole" ? "untested" : kind
            }
        }
        END {
            for (i = 1; i <= n; i++) {
                name = names[i]
                k = "other"
                if (name ~ /^crates\//) {
                    k = name
                    sub(/^crates\//, "", k)
                    sub(/\/.*/, "", k)
                }
                printf "%s\t%s\t%d\t%s\n", k, verdict[name], name in control, name
            }
        }
    ' "${files[@]}"
}

# "<caught> of <tested> in <crate>" per crate whose caught controls void
# its verdicts, from verdicts on stdin. One or two may be wrong
# exclusions.
broken_crates() {
    awk -F '\t' '
        !$3 || $2 == "untested" || $2 == "unviable" { next }
        { tested[$1]++ }
        $2 != "missed" { caught[$1]++ }
        END {
            for (k in caught) {
                if (caught[k] >= 3 && caught[k] * 10 > tested[k]) {
                    printf "%d of %d in %s\n", caught[k], tested[k], k
                }
            }
        }
    ' | sort -k 5
}

# "<mutant>\t<test>" per test that failed on a mutant, from the logs in a
# directory.
failed_in_logs() {
    { LC_ALL=C grep -roE '^(\*\*\* crates/.*| +(FAIL|TIMEOUT|SIG(ABRT|SEGV|BUS|ILL|FPE|TRAP)) \[.*)' "$1" || true; } |
        awk '
            {
                i = index($0, ".log:")
                log_file = substr($0, 1, i)
                line = substr($0, i + 5)
            }
            line ~ /^\*\*\* / {
                name[log_file] = substr(line, 5)
                next
            }
            {
                sub(/^[^)]*\) /, "", line)
                mutant = name[log_file]
                if (mutant == "" || (mutant, line) in seen) next
                seen[mutant, line] = 1
                printf "%s\t%s\n", mutant, line
            }
        '
}

# The directories of the run in dir with verdicts of their own: of each
# part, and of the runs those resume.
all_dirs() {
    local part parts
    parts=$(part_dirs "$1")
    while read -r part; do
        run_dirs "$part"
    done <<<"${parts:-$1}"
}

# Saves what the summary needs of the logs, which are too big to keep with
# the verdicts.
save_failed_tests() {
    local dir
    while read -r dir; do
        [ -d "$dir/log" ] || continue
        failed_in_logs "$dir/log" >"$dir/failed-tests.tmp"
        mv "$dir/failed-tests.tmp" "$dir/failed-tests.txt"
    done < <(all_dirs "${1:-mutants.out}")
}

# Tests that alone caught 5 % or more of a crate's mutants in 4 or more
# files, from the failed tests of the run in dir and its verdicts in a file.
lone_tests() {
    local dir
    while read -r dir; do
        if [ -f "$dir/failed-tests.txt" ]; then
            cat "$dir/failed-tests.txt"
        elif [ -d "$dir/log" ]; then
            failed_in_logs "$dir/log"
        fi
    done < <(all_dirs "$1") |
        awk -F '\t' '
            NR == FNR {
                if ($2 == "caught" && !$3) {
                    crate[$4] = $1
                    kills[$1]++
                }
                next
            }
            {
                if (!($1 in crate) || ($1, $2) in seen) next
                seen[$1, $2] = 1
                failed[$1]++
                test[$1] = $2
            }
            END {
                for (mutant in failed) {
                    if (failed[mutant] > 1) continue
                    key = crate[mutant] "\t" test[mutant]
                    alone[key]++
                    file = mutant
                    sub(/:.*/, "", file)
                    if (!((key, file) in in_file)) files[key]++
                    in_file[key, file] = 1
                }
                for (key in alone) {
                    split(key, part, "\t")
                    if (files[key] >= 4 && alone[key] * 20 >= kills[part[1]]) {
                        printf "- `%s`: %d of %d in %s, %d files\n", part[2], alone[key], kills[part[1]], part[1], files[key]
                    }
                }
            }
        ' "$2" - | sort
}

# Whether the run's verdicts hold and cover every mutant, from its
# verdicts in a file.
verdict_line() {
    local dir=$1 broken tested total part parts absent missing=""
    total=$(wc -l <"$2")
    tested=$(awk -F '\t' '$2 != "untested"' "$2" | wc -l)
    parts=$(part_dirs "$dir")
    if [ -n "$parts" ]; then
        if ! one_run "$dir"; then
            echo "Unknown: the parts are not of one run: their commit, seed, scope or mutants differ. Do not record it."
            return
        fi
        missing=$(missing_parts "$dir")
        if [ -n "$missing" ]; then
            mapfile -t absent <<<"$missing"
            missing=", no result of part $(join "${absent[@]}")"
        fi
    elif [ ! -f "$dir/run.json" ] || [ ! -f "$dir/all.txt" ]; then
        echo "Unknown: the run left no record of its commit, seed and controls. Do not record it."
        return
    else
        part=$(part_of "$dir")
        if [ "${part#*/}" -gt 1 ]; then
            echo "Part $part: $tested of $total tested. Whether the run holds shows over all parts together. Do not record a part."
            return
        fi
    fi
    broken=$(broken_crates <"$2")
    if [ -n "$broken" ]; then
        mapfile -t broken <<<"$broken"
        echo "Does not hold: tests caught mutants known to change nothing ($(join "${broken[@]}")). Do not record this run."
        return
    fi
    if [ "$tested" -eq "$total" ] && [ -z "$missing" ]; then
        echo "Holds and complete."
    elif [ -n "${GITHUB_RUN_ID:-}" ]; then
        echo "Holds, incomplete: $tested of $total tested$missing, resume with \`resume\` $GITHUB_RUN_ID on commit ${GITHUB_SHA:0:7} and the same scope."
    else
        echo "Holds, incomplete: $tested of $total tested$missing, resume with the same arguments and \`--iterate\`."
    fi
}

summary() {
    local dir=${1:-mutants.out} all line lone first
    echo "## Mutants"
    echo
    all=$(mktemp)
    # shellcheck disable=SC2064 # the path is fixed now
    trap "rm -f '$all'" RETURN
    verdicts "$dir" >"$all"
    if ! awk -F '\t' '$2 != "untested" { found = 1 } END { exit !found }' "$all"; then
        echo "No mutants were tested."
        return
    fi
    line=$(verdict_line "$dir" "$all")
    echo "$line"
    echo
    awk -F '\t' '
        !($1 in seen) {
            seen[$1] = 1
            names[++n] = $1
        }
        $3 {
            if ($2 == "untested" || $2 == "unviable") next
            controls[$1]++
            if ($2 != "missed") {
                caught[$1]++
                wrong = wrong "- `" $4 "`\n"
            }
            next
        }
        {
            count[$1, $2]++
            if ($2 == "missed") missed[$1] = missed[$1] "- `" $4 "`\n"
        }
        END {
            for (i = 2; i <= n; i++) {
                v = names[i]
                for (j = i - 1; j >= 1 && names[j] > v; j--) names[j + 1] = names[j]
                names[j + 1] = v
            }
            print "| Crate | Missed | Timed out | Caught | Unviable | Untested | Controls caught |"
            print "|---|---|---|---|---|---|---|"
            for (i = 1; i <= n; i++) {
                k = names[i]
                printf "| %s | %d | %d | %d | %d | %d | %s |\n", k, count[k, "missed"], count[k, "timeout"], count[k, "caught"], count[k, "unviable"], count[k, "untested"], controls[k] ? caught[k] + 0 " of " controls[k] : "–"
            }
            if (wrong != "") {
                printf "\n### Caught controls\n\nExcluded as equivalent, yet a test failed: check that the exclusion is right.\n\n%s", wrong
            }
            for (i = 1; i <= n; i++) {
                k = names[i]
                if (k in missed) printf "\n### Missed in %s\n\n%s", k, missed[k]
            }
        }
    ' "$all"
    lone=$(lone_tests "$dir" "$all")
    if [ -n "$lone" ]; then
        printf '\n### Tests to check\n\nEach alone caught 5 %% or more of a crate, across files. Check that it passes every time without a mutant.\n\n%s\n' "$lone"
    fi
    first=$(part_dirs "$dir" | sed -n 1p)
    first=${first:-$dir}
    if [ "$line" = "Holds and complete." ] && [ "$(run_field "$first" scope)" != partial ]; then
        echo
        record_line "$(run_field "$first" scope)" "$(last_date "$dir")" "$(run_field "$first" commit)"
    fi
}

last_date() {
    local dir parts
    parts=$(part_dirs "$1")
    while read -r dir; do
        run_field "$dir" date
    done <<<"${parts:-$1}" | sort | tail -n 1
}

json_list() {
    jq -Rsc 'split("\n") | map(select(. != ""))'
}

cmd_parts() {
    [[ ${1:-} =~ ^[1-9][0-9]?$ ]] || die "parts needs the number of servers"
    all_parts "$1" | json_list
}

# Each directory in new/ is mutants.out/ of one part, whatever its name; a
# whole run stays as it is.
join_parts() {
    [ $# -eq 3 ] || die "join needs the new parts, the earlier run and the directory to write"
    local new=$1 earlier=$2 out=$3 dir part
    [ ! -e "$out" ] || die "$out exists already"
    for dir in "$new"/*/; do
        [ -d "$dir" ] || continue
        dir=${dir%/}
        part=$(part_of "$dir")
        if [ "${part#*/}" -eq 1 ] && [ -f "$dir/run.json" ]; then
            mv "$dir" "$out"
            return
        elif [ ! -f "$dir/run.json" ]; then
            echo "mutants-due: ${dir##*/} left no record of its run and is left out" >&2
            continue
        fi
        [[ $part =~ ^[0-9]+/[0-9]+$ ]] || die "${dir##*/} is no part of a run"
        mkdir -p "$out"
        mv "$dir" "$out/part-${part%/*}-of-${part#*/}"
    done
    [ -d "$earlier" ] || return 0
    dir=$(part_dirs "$earlier")
    if [ -z "$dir" ]; then
        [ -e "$out" ] || mv "$earlier" "$out"
        return
    fi
    mkdir -p "$out"
    while read -r part; do
        [ -e "$out/${part##*/}" ] || mv "$part" "$out/"
    done <<<"$dir"
}

need_record() {
    if [ ! -f "$1/run.json" ] || [ ! -f "$1/all.txt" ]; then
        die "cannot resume: the run left no record of its commit, seed and controls"
    fi
}

# Fails unless the run in dir can be resumed on commit; list is the file
# of the mutants to test, when known.
resumable() {
    [ $# -ge 2 ] || die "resumable needs a directory and a commit"
    local dir=$1 commit=$2 list=${3:-} part=${4:-} ran seed broken
    need_record "$dir"
    ran=$(run_field "$dir" commit)
    [ "$ran" = "$commit" ] ||
        die "cannot resume: the run tested commit ${ran:0:7}, not ${commit:0:7}"
    ran=$(run_field "$dir" seed)
    seed=$(seed_of "$commit")
    [ "$ran" = "$seed" ] ||
        die "cannot resume: the run's property tests used seed $ran, not $seed"
    ran=$(part_of "$dir")
    [ -z "$part" ] || [ "$ran" = "$part" ] ||
        die "cannot resume: the run is part $ran, not $part"
    # The controls of one part say too little: resume-point judges them over
    # all parts.
    if [ "${ran#*/}" -eq 1 ]; then
        controls_hold "$dir"
    fi
    [ -z "$list" ] || cmp -s "$dir/all.txt" "$list" ||
        die "cannot resume: the run had other mutants to test; use its scope ($(run_field "$dir" scope)) and arguments"
}

controls_hold() {
    local broken
    broken=$(verdicts "$1" | broken_crates)
    [ -z "$broken" ] ||
        die "cannot resume: the run's verdicts do not hold, tests caught mutants known to change nothing"
}

# Whether a part, or a whole run, has a verdict on each of its mutants.
finished() {
    verdicts "$1" | awk -F '\t' '$2 == "untested" { found = 1 } END { exit found }'
}

# Missed mutants are a result, so they fail nothing here. A part's controls
# are judged with those of the others.
tested() {
    [ $# -eq 1 ] || die "tested needs a directory"
    local broken
    if [ ! -f "$1/run.json" ] || [ ! -f "$1/all.txt" ]; then
        die "the run left no record: it stopped before testing"
    fi
    finished "$1" ||
        die "not every mutant has a verdict: the run was cut off, or the tests fail without mutations"
    [ "$(part_of "$1")" = 0/1 ] || return 0
    broken=$(verdicts "$1" | broken_crates)
    [ -z "$broken" ] ||
        die "the run does not hold: tests caught mutants known to change nothing"
}

# The commit comes from a downloaded file and a server runs its code, so
# only a commit of head's own history is taken.
resume_point() {
    [ $# -eq 3 ] || die "resume-point needs a directory, a commit and a scope"
    local dir=$1 head=$2 wanted=$3 commit scope first parts part left=()
    parts=$(part_dirs "$dir")
    first=$(sed -n 1p <<<"${parts:-$dir}")
    need_record "$first"
    if [ -n "$parts" ]; then
        one_run "$dir" ||
            die "cannot resume: the parts are not of one run: their commit, seed, scope or mutants differ"
    fi
    commit=$(run_field "$first" commit)
    [[ $commit =~ ^[0-9a-f]{40}$ ]] ||
        die "cannot resume: the run's record has no full commit hash"
    git -C "$repo" merge-base --is-ancestor "$commit" "$head" 2>/dev/null ||
        die "cannot resume: the run's commit ${commit:0:7} is not in the history of ${head:0:7}"
    scope=$(run_field "$first" scope)
    case $scope in
        full | changed) ;;
        partial) scope="diff" ;;
        *) die "cannot resume: the run's record has no known scope" ;;
    esac
    [ "$scope" = "$wanted" ] ||
        die "cannot resume: the run's scope is $scope, not $wanted"
    resumable "$first" "$commit"
    if [ -n "$parts" ]; then
        controls_hold "$dir"
        mapfile -t left < <(missing_parts "$dir")
    fi
    while read -r part; do
        finished "$part" || left+=("$(part_of "$part")")
    done <<<"${parts:-$dir}"
    [ ${#left[@]} -gt 0 ] ||
        die "cannot resume: every mutant of the run has a verdict"
    printf 'commit=%s\nscope=%s\nparts=%s\n' "$commit" "$scope" \
        "$(printf '%s\n' "${left[@]}" | sort -n | json_list)"
}

main() {
    [ $# -ge 1 ] || {
        usage >&2
        exit 1
    }
    local name=$1
    shift
    case $name in
        due) cmd_due "$@" ;;
        since) cmd_since "$@" ;;
        summary) summary "$@" ;;
        failed-tests) save_failed_tests "$@" ;;
        tested) tested "$@" ;;
        parts) cmd_parts "$@" ;;
        join) join_parts "$@" ;;
        record-line) record_line "$@" ;;
        run-config) run_config "$@" ;;
        seed) seed_of "$@" ;;
        resumable) resumable "$@" ;;
        resume-point) resume_point "$@" ;;
        -h | --help | help) usage ;;
        *)
            usage >&2
            exit 1
            ;;
    esac
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
    main "$@"
fi
