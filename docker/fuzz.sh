#!/usr/bin/env bash
# The fuzz targets of crates/glyph-fuzz, run in the fuzz compose service
# by `make fuzz` and the Fuzz workflow. Inputs worth keeping go to
# crates/glyph-fuzz/corpus/<target>/, crashing ones to artifacts/<target>/.
set -euo pipefail
shopt -s inherit_errexit

top=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
crate=$top/crates/glyph-fuzz
# An input slower than the timeout, in seconds, counts as a hang. By default
# inputs grow with the number of runs, and slow targets stay at a few bytes.
limits=(-timeout=30 -rss_limit_mb=4096 -len_control=0)

usage() {
    cat <<'EOF'
usage: docker/fuzz.sh list
       docker/fuzz.sh run <target> [input file]... [-- libFuzzer flags]
       docker/fuzz.sh batch <minutes> [target]...
       docker/fuzz.sh summary [target]...
       docker/fuzz.sh hours <minutes> [target]...

run fuzzes one target until it crashes, or runs it on the input files
alone, paths from the repository root. batch fuzzes each target (all
without names) for the minutes given on every CPU, then drops the inputs
that add no coverage; it goes on after a crash and exits 1 when any
target crashed. summary prints the crashes and the corpus per target.
hours prints the whole hours a batch takes with building and minimizing,
at most 24.
EOF
}

die() {
    echo "fuzz: $*" >&2
    exit 2
}

targets() {
    awk '
        /^\[/ { bin = $0 == "[[bin]]" }
        bin && /^name *= *"/ { gsub(/^name *= *"|".*/, ""); print }
    ' "$crate/Cargo.toml"
}

# The targets named, or all.
chosen() {
    local known target
    known=$(targets)
    if [ $# -eq 0 ]; then
        echo "$known"
        return
    fi
    for target in "$@"; do
        grep -qxF -e "$target" <<<"$known" || die "no fuzz target named $target; there are: ${known//$'\n'/ }"
        echo "$target"
    done
}

# The prebuilt cargo-fuzz is a musl binary and builds for musl unless told.
cargo_fuzz() {
    local command=$1 host
    shift
    host=$(rustc -vV | sed -n 's/^host: //p')
    (cd "$top" && cargo fuzz "$command" --fuzz-dir "$crate" --target "$host" "$@")
}

cmd_run() {
    [ $# -ge 1 ] || die "run needs a target"
    local target=$1
    shift
    chosen "$target" >/dev/null
    local files=()
    while [ $# -gt 0 ] && [ "$1" != -- ]; do
        [[ $1 != -* ]] || die "libFuzzer's flags go after --"
        files+=("$1")
        shift
    done
    shift $(($# > 0))
    mkdir -p "$crate/corpus/$target"
    cargo_fuzz run "$target" "${files[@]}" -- "${limits[@]}" "$@"
}

cmd_batch() {
    [[ ${1:-} =~ ^[1-9][0-9]*$ ]] || die "batch needs the minutes per target, not '${1:-}'"
    local seconds=$(($1 * 60)) list target jobs crashed=0
    shift
    list=$(chosen "$@") || exit 2
    jobs=$(nproc)
    for target in $list; do
        echo "== $target, $((seconds / 60)) min on $jobs CPUs"
        mkdir -p "$crate/corpus/$target"
        if ! cargo_fuzz run "$target" --jobs "$jobs" -- "${limits[@]}" \
            -max_total_time="$seconds" -print_final_stats=1; then
            crashed=1
        fi
        # cmin stops at an input that crashes: the corpus then stays as it is.
        cargo_fuzz cmin "$target" -- "${limits[@]}" ||
            echo "fuzz: the corpus of $target was not minimized" >&2
    done
    return "$crashed"
}

cmd_hours() {
    [[ ${1:-} =~ ^[1-9][0-9]*$ ]] || die "hours needs the minutes per target, not '${1:-}'"
    local minutes=$1 list count hours
    shift
    list=$(chosen "$@") || exit 2
    count=$(wc -l <<<"$list")
    # 40 minutes for the image, the build and the uploads, 3 per target for
    # cmin, and the 10 the job's timeout sits under the server's hours.
    hours=$(((count * (minutes + 3) + 50 + 59) / 60))
    [ "$hours" -le 24 ] || die "$count targets at $minutes minutes take $hours hours, more than 24"
    echo "$hours"
}

files_in() {
    if [ -d "$1" ]; then
        find "$1" -type f | wc -l
    else
        echo 0
    fi
}

cmd_summary() {
    local list target file crashes=0 count
    list=$(chosen "$@") || exit 2
    printf '## Fuzzing\n\n| Target | Crashes | Corpus |\n|---|---|---|\n'
    for target in $list; do
        count=$(files_in "$crate/artifacts/$target")
        crashes=$((crashes + count))
        echo "| $target | $count | $(files_in "$crate/corpus/$target") |"
    done
    [ "$crashes" -gt 0 ] || return 0
    printf '\n### Crashing inputs\n\n'
    for target in $list; do
        [ -d "$crate/artifacts/$target" ] || continue
        find "$crate/artifacts/$target" -type f | sort | while read -r file; do
            echo "- \`$target/${file##*/}\` ($(wc -c <"$file") bytes)"
        done
    done
    # shellcheck disable=SC2016 # literal backticks
    printf '\nRun one again: put it at `%s/<target>/<file>`, then `make fuzz ARGS="<target> <that path>"`.\n' \
        crates/glyph-fuzz/artifacts
}

main() {
    local command=${1:-}
    [ $# -eq 0 ] || shift
    case $command in
        list) targets ;;
        run) cmd_run "$@" ;;
        batch) cmd_batch "$@" ;;
        summary) cmd_summary "$@" ;;
        hours) cmd_hours "$@" ;;
        -h | --help | help) usage ;;
        *) usage >&2; exit 2 ;;
    esac
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
    main "$@"
fi
