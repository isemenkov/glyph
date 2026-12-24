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
                       recorded, the lines to record, as Markdown
  record-line <changed|full> <date> <commit>
                       the lines of docs/architecture/testing.md that a
                       complete run of the scope sets
  run-config           .cargo/mutants.toml for a run: the equivalent
                       mutants are not excluded, they run as controls
  seed <commit>        the property tests' seed for a run of commit (full
                       hash); MUTANTS_SEED overrides it
  resumable <dir> <commit> [list]
                       fail unless the run in dir can be resumed on commit,
                       with the mutants in the file list
  resume-point <dir> <head> <changed|full|diff>
                       the commit and scope the run in dir goes on with, as
                       commit=<hash> and scope=<scope>; fail unless it can be
                       resumed, its commit is head or an ancestor of it, and
                       its scope is the given one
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

# "<crate>\t<verdict>\t<control: 0 or 1>\t<mutant>" per mutant of the run
# in dir. A resumed run's own verdict wins over the earlier run's;
# mutants without one are untested.
verdicts() {
    local dir kind
    local files=()
    for kind in all controls; do
        [ ! -f "$1/$kind.txt" ] || files+=("$1/$kind.txt")
    done
    while read -r dir; do
        for kind in missed timeout caught unviable; do
            [ ! -f "$dir/$kind.txt" ] || files+=("$dir/$kind.txt")
        done
    done < <(run_dirs "$1")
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
                verdict[$0] = kind == "all" ? "untested" : kind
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

# Tests that alone caught 5 % or more of a crate's mutants in 4 or more
# files, from the logs of the run in dir and its verdicts in a file.
lone_tests() {
    local dir
    local logs=()
    while read -r dir; do
        [ ! -d "$dir/log" ] || logs+=("$dir/log")
    done < <(run_dirs "$1")
    [ ${#logs[@]} -gt 0 ] || return 0
    { grep -roE '^(\*\*\* crates/.*| +(FAIL|TIMEOUT|SIG(ABRT|SEGV|BUS|ILL|FPE|TRAP)) \[.*)' "${logs[@]}" || true; } |
        awk '
            NR == FNR {
                split($0, field, "\t")
                if (field[2] == "caught" && !field[3]) {
                    crate[field[4]] = field[1]
                    kills[field[1]]++
                }
                next
            }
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
                if (!(mutant in crate) || (mutant, line) in seen) next
                seen[mutant, line] = 1
                failed[mutant]++
                test[mutant] = line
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
    local dir=$1 broken tested total
    if [ ! -f "$dir/run.json" ] || [ ! -f "$dir/all.txt" ]; then
        echo "Unknown: the run left no record of its commit, seed and controls. Do not record it."
        return
    fi
    broken=$(broken_crates <"$2")
    if [ -n "$broken" ]; then
        mapfile -t broken <<<"$broken"
        echo "Does not hold: tests caught mutants known to change nothing ($(join "${broken[@]}")). Do not record this run."
        return
    fi
    total=$(wc -l <"$2")
    tested=$(awk -F '\t' '$2 != "untested"' "$2" | wc -l)
    if [ "$tested" -eq "$total" ]; then
        echo "Holds and complete."
    elif [ -n "${GITHUB_RUN_ID:-}" ]; then
        echo "Holds, incomplete: $tested of $total tested, resume with \`resume\` $GITHUB_RUN_ID on commit ${GITHUB_SHA:0:7} and the same scope."
    else
        echo "Holds, incomplete: $tested of $total tested, resume with the same arguments and \`--iterate\`."
    fi
}

summary() {
    local dir=${1:-mutants.out} all line lone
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
    if [ "$line" = "Holds and complete." ] && [ "$(run_field "$dir" scope)" != partial ]; then
        echo
        record_line "$(run_field "$dir" scope)" "$(run_field "$dir" date)" "$(run_field "$dir" commit)"
    fi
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
    local dir=$1 commit=$2 list=${3:-} ran seed broken
    need_record "$dir"
    ran=$(run_field "$dir" commit)
    [ "$ran" = "$commit" ] ||
        die "cannot resume: the run tested commit ${ran:0:7}, not ${commit:0:7}"
    ran=$(run_field "$dir" seed)
    seed=$(seed_of "$commit")
    [ "$ran" = "$seed" ] ||
        die "cannot resume: the run's property tests used seed $ran, not $seed"
    broken=$(verdicts "$dir" | broken_crates)
    [ -z "$broken" ] ||
        die "cannot resume: the run's verdicts do not hold, tests caught mutants known to change nothing"
    [ -z "$list" ] || cmp -s "$dir/all.txt" "$list" ||
        die "cannot resume: the run had other mutants to test; use its scope ($(run_field "$dir" scope)) and arguments"
}

# The commit comes from a downloaded file and a server runs its code, so
# only a commit of head's own history is taken.
resume_point() {
    [ $# -eq 3 ] || die "resume-point needs a directory, a commit and a scope"
    local dir=$1 head=$2 wanted=$3 commit scope
    need_record "$dir"
    commit=$(run_field "$dir" commit)
    [[ $commit =~ ^[0-9a-f]{40}$ ]] ||
        die "cannot resume: the run's record has no full commit hash"
    git -C "$repo" merge-base --is-ancestor "$commit" "$head" 2>/dev/null ||
        die "cannot resume: the run's commit ${commit:0:7} is not in the history of ${head:0:7}"
    scope=$(run_field "$dir" scope)
    case $scope in
        full | changed) ;;
        partial) scope="diff" ;;
        *) die "cannot resume: the run's record has no known scope" ;;
    esac
    [ "$scope" = "$wanted" ] ||
        die "cannot resume: the run's scope is $scope, not $wanted"
    resumable "$dir" "$commit"
    printf 'commit=%s\nscope=%s\n' "$commit" "$scope"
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
