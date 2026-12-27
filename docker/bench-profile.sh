#!/usr/bin/env bash
# glyph-bench's divan benches recorded with perf, run by `make
# bench-profile` in the bench-profile compose service and by the Profile
# workflow. Per bench into profile/: collapsed stacks (.folded) and a
# flamegraph (.svg), with --hot the functions with the most self time
# (.hot.md), with --timings divan's table from a run without perf
# (.divan.txt). timings runs divan alone, the profile workflow's first
# pass; candidates lists what changed between two such directories,
# confirm times those benchmarks again, changed lists the benches with a
# confirmed change, and compare sets the directories against each other.
set -euo pipefail
shopt -s inherit_errexit

out=profile
bench_dir=crates/glyph-bench
hot_rows=15
hot_chars=160
no_perf_events=3
# A change of this many percent or less is not worth a second look.
small_change=5
# With two equally likely speeds, 4 runs per tree separate by chance once
# in 128 times, the 2 of the first pass once in 8.
confirm_runs=4
record=(-F 999 --all-user --call-graph dwarf --user-callchains)
event=()

usage() {
    cat <<'EOF'
usage: docker/bench-profile.sh [--hot] [--timings] [--keep-data] <bench> [filter] [-- perf args]
       docker/bench-profile.sh [--hot] [--timings] [--keep-data] --all [-- perf args]
       docker/bench-profile.sh timings <bench> <out-dir> <run>
       docker/bench-profile.sh candidates <base-dir> <head-dir>
       docker/bench-profile.sh confirm <bench> <out-dir> <run> <benchmark>...
       docker/bench-profile.sh changed <base-dir> <head-dir>
       docker/bench-profile.sh compare <base-dir> <head-dir> [--out <dir>]
       docker/bench-profile.sh budgets
       docker/bench-profile.sh list

timings writes divan's table of run 1 to <bench>.divan.txt, of run 2 to
<bench>.divan.2.txt. compare takes each tree's two runs where both
exist; a base without timings gives head's table alone.

candidates prints "<bench><TAB><benchmark>" for every change over twice
the noise and over 5 %, named as in compare's tables. confirm times only
the named benchmarks, run 1 to 4, into <bench>.confirm.<run>.txt; compare
calls a change confirmed when those runs separate the trees. changed
prints each bench with a confirmed change once.

budgets reads the output of make bench-check on stdin and prints each
case against its latency budget as a table.

Exits 3 when perf cannot open perf events here.
EOF
}

die() {
    echo "bench-profile: $*" >&2
    exit 1
}

benches() {
    local name
    awk '
        /^\[\[bench\]\]/ { open = 1; next }
        open && /^name *= *"/ {
            sub(/^name *= *"/, "")
            sub(/".*/, "")
            print
            open = 0
        }
    ' "$bench_dir/Cargo.toml" | while read -r name; do
        if grep -q 'divan::main' "$bench_dir/benches/$name.rs" 2>/dev/null; then
            echo "$name"
        fi
    done
}

stem_of() {
    if [ -z "${2:-}" ]; then
        echo "$1"
    else
        echo "$1-$(tr -c 'A-Za-z0-9_\n-' '_' <<<"$2")"
    fi
}

# Picks the event perf can sample here: the default (cycles), or
# cpu-clock in a VM without hardware counters.
probe() {
    local data=$out/.probe.data err=$out/.probe.err
    if perf record "${record[@]}" -q -o "$data" -- true >/dev/null 2>"$err"; then
        event=()
    elif perf record "${record[@]}" -e cpu-clock -q -o "$data" -- true >/dev/null 2>>"$err"; then
        event=(-e cpu-clock)
        echo "no hardware counters for perf here; sampling cpu-clock"
    else
        echo "perf cannot open perf events here: $(awk '!/^Error:$/ && !/^ *$/ { print; exit }' "$err")" >&2
        rm -f "$data" "$err"
        exit "$no_perf_events"
    fi
    rm -f "$data" "$err"
}

executable_of() {
    grep -F '"reason":"compiler-artifact"' |
        grep -F '"kind":["bench"]' |
        grep -F "\"name\":\"$1\"" |
        sed -n 's/.*"executable":"\([^"]*\)".*/\1/p' |
        tail -n 1
}

build() {
    local bench=$1 exe
    echo "\$ cargo bench -p glyph-bench --bench $bench --no-run" >&2
    # rust-lld packs code and read-only data into shared pages, which
    # perf's libdw unwinder rejects as overlapping maps (no stacks).
    exe=$(CARGO_PROFILE_BENCH_DEBUG=line-tables-only RUSTFLAGS=-Clink-arg=-Wl,-z,separate-code \
        cargo bench --locked -p glyph-bench --bench "$bench" --no-run \
        --message-format=json-render-diagnostics | executable_of "$bench")
    [ -n "$exe" ] || die "cargo built no executable for bench $bench"
    echo "$exe"
}

# The functions with the most self time (the weight of the stacks where
# they are the innermost frame) in collapsed stacks, as Markdown.
hot_table() {
    local stem=$1 folded=$2 rows=${3:-$hot_rows} total
    total=$(awk '$NF ~ /^[0-9]+$/ { t += $NF } END { printf "%d", t }' "$folded")
    printf '### %s: hot functions by self time\n\n| Share | Self | Function |\n|---|---|---|\n' "$stem"
    [ "$total" -gt 0 ] || return 0
    awk '
        $NF ~ /^[0-9]+$/ {
            n = $NF
            stack = $0
            sub(/ [0-9]+$/, "", stack)
            k = split(stack, frames, ";")
            f = frames[k]
            if (f ~ /^\[perf-[0-9]+\.map\]$/) f = "[JIT code]"
            self[f] += n
        }
        END { for (f in self) printf "%d\t%s\n", self[f], f }
    ' "$folded" |
        LC_ALL=C sort -t "$(printf '\t')" -k1,1nr -k2,2 |
        awk -F '\t' -v total="$total" -v chars="$hot_chars" -v rows="$rows" '
            NR <= rows && $1 > 0 {
                f = $2
                gsub(/\|/, "\\|", f)
                gsub(/`/, "'"'"'", f)
                if (length(f) > chars) f = substr(f, 1, chars) "…"
                printf "| %.1f%% | %d | `%s` |\n", $1 / total * 100, $1, f
            }
        '
}

# Median per benchmark, `group/case`, in nanoseconds, from divan's
# table: "<name>\t<ns>" per row. The box-drawing characters and µ are
# made single bytes first, so byte columns line up with the header's.
divan_medians() {
    sed -e 's/│/|/g' -e 's/[├╰]/+/g' -e 's/─/-/g' -e 's/µ/u/g' "$1" | awk '
        function ns(text,    parts, n, scale) {
            n = split(text, parts, " ")
            if (n != 2 || parts[1] !~ /^[0-9.]+$/) return -1
            if (parts[2] == "ps") scale = 0.001
            else if (parts[2] == "ns") scale = 1
            else if (parts[2] == "us") scale = 1000
            else if (parts[2] == "ms") scale = 1000000
            else if (parts[2] == "s") scale = 1000000000
            else return -1
            return parts[1] * scale
        }
        !header {
            if ($0 ~ /fastest/ && $0 ~ /median/) {
                header = 1
                rest = $0
                for (i = 1; i <= 3; i++) {
                    at = index(rest, "|")
                    if (at == 0) { header = 0; break }
                    bar[i] = (i == 1 ? 0 : bar[i - 1]) + at
                    rest = substr(rest, at + 1)
                }
            }
            next
        }
        length($0) > bar[3] {
            cell = substr($0, 1, bar[1] - 1)
            median = substr($0, bar[2] + 1, bar[3] - bar[2] - 1)
            gsub(/^ +| +$/, "", median)
            match(cell, /[^|+ -]/)
            if (RSTART <= 1) next
            name = substr(cell, RSTART)
            sub(/  .*/, "", name)
            sub(/ +$/, "", name)
            if (name == "" || median ~ /\/s$/) next
            depth = int((RSTART - 1) / 3)
            if (depth < 1) depth = 1
            path[depth] = name
            full = path[1]
            for (i = 2; i <= depth; i++) full = full "/" path[i]
            value = ns(median)
            if (value >= 0) printf "%s\t%.6f\n", full, value
        }
    '
}

# What became of each benchmark of head, from divan medians ("<name>\t<ns>"
# files): head's two runs, base's two, then a directory with the
# confirming runs, <tree>.<run>. Empty or missing files stand for missing
# runs. Prints, tab-separated with "-" for what is not known: name, base
# and head (means of the two runs, ns), change (%), noise (%), mark, and
# base and head again as means of the confirming runs. Noise is the larger
# gap between a tree's two runs, relative to their mean. The mark:
#   new          base has no such benchmark
#   noise        within twice the noise (as shown, to 0.1 %)
#   small        over the noise, not over small_change
#   unconfirmed  over both; the confirming runs are missing, overlap, or
#                show no such change
#   confirmed    over both; every confirming run of one tree is on the
#                same side of every run of the other, as far apart
timing_rows() {
    local files=(tree=head run=1 "$1" run=2 "$2" tree=base run=1 "$3" run=2 "$4")
    local dir=${5:-} tree run
    if [ -n "$dir" ]; then
        for tree in head base; do
            files+=("tree=again_$tree")
            for ((run = 1; run <= confirm_runs; run++)); do
                [ ! -f "$dir/$tree.$run" ] || files+=("run=$run" "$dir/$tree.$run")
            done
        done
    fi
    awk -F '\t' -v small="$small_change" -v runs="$confirm_runs" '
        function abs(x) { return x < 0 ? -x : x }
        function shown(x) { return sprintf("%.1f", abs(x)) + 0 }
        function has(t, run, name) { return (t SUBSEP run SUBSEP name) in v }
        function both(t, name) { return has(t, 1, name) && has(t, 2, name) }
        function mean(t, name) {
            if (both(t, name)) return (v[t, 1, name] + v[t, 2, name]) / 2
            return v[t, 1, name]
        }
        function gap(t, name,    m) {
            if (!both(t, name)) return -1
            m = mean(t, name)
            return m > 0 ? abs(v[t, 1, name] - v[t, 2, name]) / m * 100 : -1
        }
        # Sets low, high and again of the tree; 0 unless every run is there.
        function confirming(t, name,    i, x, sum) {
            for (i = 1; i <= runs; i++) {
                if (!has(t, i, name)) return 0
                x = v[t, i, name]
                sum += x
                if (i == 1 || x < low[t]) low[t] = x
                if (i == 1 || x > high[t]) high[t] = x
            }
            again[t] = sum / runs
            return again[t] > 0
        }
        {
            v[tree, run, $1] = $2
            if (tree == "head" && run == 1) order[++rows] = $1
        }
        END {
            for (r = 1; r <= rows; r++) {
                name = order[r]
                h = mean("head", name)
                noise = gap("head", name)
                b = change = again_b = again_h = "-"
                mark = "new"
                if (has("base", 1, name) && v["base", 1, name] > 0) {
                    if (gap("base", name) > noise) noise = gap("base", name)
                    b = mean("base", name)
                    change = (h - b) / b * 100
                    if (noise >= 0 && shown(change) <= 2 * shown(noise)) mark = "noise"
                    else if (shown(change) <= small) mark = "small"
                    else mark = "unconfirmed"
                }
                if (mark == "unconfirmed" && confirming("again_base", name) && confirming("again_head", name)) {
                    again_b = again["again_base"]
                    again_h = again["again_head"]
                    moved = (again_h - again_b) / again_b * 100
                    if (change > 0) apart = low["again_head"] > high["again_base"]
                    else apart = high["again_head"] < low["again_base"]
                    if (apart && shown(moved) > small) mark = "confirmed"
                }
                printf "%s", name
                printf b == "-" ? "\t-" : "\t%.6f", b
                printf "\t%.6f", h
                printf change == "-" ? "\t-" : "\t%.6f", change
                printf noise < 0 ? "\t-" : "\t%.6f", noise
                printf "\t%s", mark
                printf again_b == "-" ? "\t-\t-\n" : "\t%.6f\t%.6f\n", again_b, again_h
            }
        }
    ' "${files[@]}"
}

show_time='
    function show(x) {
        if (x == "-") return "–"
        if (x >= 1e9) return sprintf("%.3f s", x / 1e9)
        if (x >= 1e6) return sprintf("%.3f ms", x / 1e6)
        if (x >= 1e3) return sprintf("%.3f µs", x / 1e3)
        return sprintf("%.3f ns", x)
    }
'

# timing_rows on stdin as a Markdown table; based is 0 without a base.
timing_table() {
    local stem=$1 based=$2
    if [ "$based" = 1 ]; then
        printf '\n### %s: divan median\n\n| Benchmark | Base | Head | Change | Noise |\n|---|---|---|---|---|\n' "$stem"
    else
        printf '\n### %s: divan median\n\n| Benchmark | Head | Noise |\n|---|---|---|\n' "$stem"
    fi
    awk -F '\t' -v based="$based" "$show_time"'
        BEGIN {
            note["noise"] = " (noise)"
            note["small"] = " (small)"
            note["unconfirmed"] = " (not confirmed)"
        }
        {
            noise = $5 == "-" ? "–" : sprintf("±%.1f%%", $5)
            if (!based) {
                printf "| `%s` | %s | %s |\n", $1, show($3), noise
                next
            }
            change = $4 == "-" ? "–" : sprintf("%+.1f%%", $4) note[$6]
            printf "| `%s` | %s | %s | %s | %s |\n", $1, show($2), show($3), change, noise
        }
    '
}

# timing_rows of every bench, each row after "<bench>\t", as the section
# that opens the summary.
confirmed_section() {
    awk -F '\t' "$show_time"'
        { key = $1 SUBSEP $2 }
        ($7 == "confirmed" || $7 == "unconfirmed") && !(key in seen) {
            seen[key] = 1
            found++
            if ($8 == "-") untimed++
        }
        $7 == "confirmed" && !(key in listed) {
            listed[key] = 1
            rows = rows sprintf("| %s | `%s` | %s | %s | %+.1f%% |\n", $1, $2, show($8), show($9), ($9 - $8) / $8 * 100)
        }
        END {
            printf "\n### Confirmed changes\n\n"
            if (rows == "") print "No confirmed changes."
            else printf "| Bench | Benchmark | Base | Head | Change |\n|---|---|---|---|---|\n%s", rows
            if (untimed) printf "\n%d of %d candidate changes were not timed again in full.\n", untimed, found
        }
    '
}

# Divan's table of one run without perf into a file; with filters, of
# the benchmarks that match one.
divan_run() {
    local exe=$1 file=$2 filter
    local args=(--bench --color never)
    shift 2
    for filter in "$@"; do
        [ -z "$filter" ] || args+=("$filter")
    done
    echo "\$ $exe ${args[*]}"
    "$exe" "${args[@]}" | tee "$file"
}

profile_one() {
    local bench=$1 filter=$2 stem exe data folded
    stem=$(stem_of "$bench" "$filter")
    exe=$(build "$bench")
    if [ "$timings" = true ]; then
        divan_run "$exe" "$out/$stem.divan.txt" "$filter"
    fi
    data=$out/$stem.data
    folded=$out/$stem.folded
    echo "\$ perf record ${record[*]} ${event[*]} ${perf_args[*]} -o $data -- $exe --bench --min-time 1 $filter"
    perf record "${record[@]}" "${event[@]}" "${perf_args[@]}" -o "$data" -- \
        "$exe" --bench --min-time 1 ${filter:+"$filter"} >/dev/null
    perf script -i "$data" 2>/dev/null | rustfilt | inferno-collapse-perf >"$folded"
    inferno-flamegraph --title "$stem" <"$folded" >"$out/$stem.svg"
    echo "$out/$stem.svg"
    [ "$keep_data" = true ] || rm -f "$data" "$data.old"
    if [ "$hot" = true ]; then
        hot_table "$stem" "$folded" | tee "$out/$stem.hot.md"
    fi
}

cmd_record() {
    hot=false
    timings=false
    keep_data=false
    perf_args=()
    local all=false positional=()
    while [ $# -gt 0 ]; do
        case $1 in
            --) shift; perf_args=("$@"); break ;;
            --all) all=true ;;
            --hot) hot=true ;;
            --timings) timings=true ;;
            --keep-data) keep_data=true ;;
            -*) die "unknown flag $1" ;;
            *) positional+=("$1") ;;
        esac
        shift
    done
    local known
    known=$(benches)
    if [ "$all" = true ]; then
        [ ${#positional[@]} -eq 0 ] || die "--all profiles every bench; unexpected ${positional[0]}"
    else
        if [ ${#positional[@]} -lt 1 ] || [ ${#positional[@]} -gt 2 ]; then
            usage >&2
            exit 2
        fi
        grep -qx -e "${positional[0]}" <<<"$known" ||
            die "unknown bench ${positional[0]}; divan benches: $(tr '\n' ' ' <<<"$known")"
    fi
    mkdir -p "$out"
    probe
    if [ "$all" = true ]; then
        local bench
        for bench in $known; do
            profile_one "$bench" ""
        done
    else
        profile_one "${positional[0]}" "${positional[1]:-}"
    fi
}

cmd_timings() {
    [ $# -eq 3 ] || {
        usage >&2
        exit 2
    }
    local bench=$1 dest=$2 run=$3 file exe
    grep -qx -e "$bench" <<<"$(benches)" ||
        die "unknown bench $bench; divan benches: $(benches | tr '\n' ' ')"
    case $run in
        1) file=$dest/$bench.divan.txt ;;
        2) file=$dest/$bench.divan.2.txt ;;
        *) die "run is 1 or 2, not $run" ;;
    esac
    mkdir -p "$dest"
    exe=$(build "$bench")
    divan_run "$exe" "$file"
}

# A benchmark named as in the tables, "group/case", as a divan filter.
# Divan joins the bench, its modules, functions and arguments with "::",
# and an argument may hold a "/" itself.
exact_filter() {
    sed -e 's/[][\\.*^$+?(){}|]/\\&/g' -e 's#/#(::|/)#g' -e "s/^/^$1(::|\/)/" -e 's/$/$/' <<<"$2"
}

cmd_confirm() {
    [ $# -ge 4 ] || {
        usage >&2
        exit 2
    }
    local bench=$1 dest=$2 run=$3 file exe name ran missing=0
    local filters=()
    shift 3
    grep -qx -e "$bench" <<<"$(benches)" ||
        die "unknown bench $bench; divan benches: $(benches | tr '\n' ' ')"
    grep -qx -e "$run" <<<"$(seq "$confirm_runs")" || die "run is 1 to $confirm_runs, not $run"
    for name in "$@"; do
        filters+=("$(exact_filter "$bench" "$name")")
    done
    mkdir -p "$dest"
    file=$dest/$bench.confirm.$run.txt
    exe=$(build "$bench")
    divan_run "$exe" "$file" "${filters[@]}"
    ran=$(divan_medians "$file" | cut -f 1)
    for name in "$@"; do
        grep -qxF -e "$name" <<<"$ran" || {
            echo "bench-profile: $bench has no benchmark $name" >&2
            missing=1
        }
    done
    [ "$missing" = 0 ] || exit 1
}

# Medians of a divan table into a file; empty when the table is missing.
medians_to() {
    if [ -f "$1" ]; then
        divan_medians "$1" >"$2"
    else
        : >"$2"
    fi
}

stems() {
    local file
    for file in "$1"/*"$2"; do
        [ -e "$file" ] || continue
        file=${file##*/}
        echo "${file%"$2"}"
    done
}

# timing_rows of one bench from two directories of divan tables.
bench_rows() {
    local base=$1 head=$2 stem=$3 dir run
    dir=$(mktemp -d)
    medians_to "$head/$stem.divan.txt" "$dir/head1"
    medians_to "$head/$stem.divan.2.txt" "$dir/head2"
    medians_to "$base/$stem.divan.txt" "$dir/base1"
    medians_to "$base/$stem.divan.2.txt" "$dir/base2"
    for ((run = 1; run <= confirm_runs; run++)); do
        medians_to "$head/$stem.confirm.$run.txt" "$dir/head.$run"
        medians_to "$base/$stem.confirm.$run.txt" "$dir/base.$run"
    done
    timing_rows "$dir/head1" "$dir/head2" "$dir/base1" "$dir/base2" "$dir"
    rm -rf "$dir"
}

cmd_candidates() {
    [ $# -eq 2 ] || {
        usage >&2
        exit 2
    }
    local stem
    for stem in $(stems "$2" .divan.txt); do
        bench_rows "$1" "$2" "$stem" |
            awk -F '\t' -v bench="$stem" '
                ($6 == "unconfirmed" || $6 == "confirmed") && !seen[$1]++ { print bench "\t" $1 }
            '
    done
}

cmd_changed() {
    [ $# -eq 2 ] || {
        usage >&2
        exit 2
    }
    local stem
    for stem in $(stems "$2" .divan.txt); do
        bench_rows "$1" "$2" "$stem" |
            awk -F '\t' -v bench="$stem" '$6 == "confirmed" { found = 1 } END { if (found) print bench }'
    done
}

cmd_compare() {
    local positional=() dest=$out/compare
    while [ $# -gt 0 ]; do
        case $1 in
            --out) dest=${2:?--out needs a directory}; shift ;;
            -*) die "unknown flag $1" ;;
            *) positional+=("$1") ;;
        esac
        shift
    done
    [ ${#positional[@]} -eq 2 ] || {
        usage >&2
        exit 2
    }
    local base=${positional[0]} head=${positional[1]} stem report work
    mkdir -p "$dest"
    work=$(mktemp -d)
    report=$dest/summary.md
    local timed=false based
    for stem in $(stems "$head" .divan.txt); do
        bench_rows "$base" "$head" "$stem" >"$work/rows"
        awk -v bench="$stem" '{ print bench "\t" $0 }' "$work/rows" >>"$work/all"
        based=0
        [ ! -f "$base/$stem.divan.txt" ] || based=1
        timing_table "$stem" "$based" <"$work/rows" >>"$work/tables"
        timed=true
    done
    if [ -n "$(stems "$base" .divan.txt)" ]; then
        echo "## Benchmarks, base against head" >"$report"
        [ "$timed" = false ] || confirmed_section <"$work/all" >>"$report"
    else
        echo "## Benchmarks, head" >"$report"
    fi
    [ "$timed" = false ] || cat "$work/tables" >>"$report"
    [ "$timed" = true ] || printf '\nNo divan timings in head.\n' >>"$report"
    for stem in $(stems "$head" .folded); do
        if [ ! -s "$head/$stem.folded" ] || [ ! -s "$base/$stem.folded" ]; then
            continue
        fi
        inferno-diff-folded "$base/$stem.folded" "$head/$stem.folded" >"$dest/$stem.diff.folded"
        inferno-flamegraph --title "$stem: base to head" <"$dest/$stem.diff.folded" >"$dest/$stem.diff.svg"
        echo "$dest/$stem.diff.svg"
    done
    for stem in $(stems "$head" .hot.md); do
        echo >>"$report"
        cat "$head/$stem.hot.md" >>"$report"
    done
    rm -rf "$work"
    cat "$report"
}

cmd_budgets() {
    awk '
        match($0, /^budget (met|missed): /) {
            met = $2 == "met:"
            rest = substr($0, RLENGTH + 1)
            at = match(rest, /: [0-9]+ µs of [0-9]+ µs$/)
            if (!at) next
            split(substr(rest, at + 2), n, " ")
            rows = rows sprintf("| %s | %.2f ms | %.2f ms | %s |\n", substr(rest, 1, at - 1),
                n[1] / 1000, n[4] / 1000, met ? "met" : "**missed**")
            count++
            missed += !met
        }
        END {
            print "## Latency budgets, head\n"
            if (!count) { print "No case was held against a budget."; exit }
            printf "%d of %d cases within budget. The budgets are for the maintainer'"'"'s machine: here they inform, and a miss fails nothing.\n\n", count - missed, count
            print "| Case | Median | Budget | |\n|---|---|---|---|"
            printf "%s", rows
        }'
}

main() {
    case "${1:-}" in
        compare) shift; cmd_compare "$@" ;;
        timings) shift; cmd_timings "$@" ;;
        candidates) shift; cmd_candidates "$@" ;;
        confirm) shift; cmd_confirm "$@" ;;
        changed) shift; cmd_changed "$@" ;;
        budgets) cmd_budgets ;;
        list) benches ;;
        -h | --help | help) usage ;;
        '') usage >&2; exit 2 ;;
        *) cmd_record "$@" ;;
    esac
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
    main "$@"
fi
