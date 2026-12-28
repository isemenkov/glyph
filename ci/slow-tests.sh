#!/usr/bin/env bash
# Fails when a test of a pure crate (the list in docker/mutants.sh) ran
# longer than half the per-test limit of the nextest `mutants` profile,
# read from a nextest JUnit report; run by docker/ci.sh after the tests.
# A test that slow could time out in the baseline of a mutation run.
# Fails too when the report lacks a test that profile starts last.
# --mutants <mutants.out> names the tests over that half in the logs of a
# mutation run instead, and never fails for them; run by
# docker/mutants.sh. The report cannot stand for them: the crates built
# together decide ropey's chunk size, and with it how long a test takes.
set -euo pipefail
shopt -s inherit_errexit

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

die() {
    echo "slow-tests: $*" >&2
    exit 1
}

# Seconds of a nextest duration such as "10s", "2m" or "500ms".
seconds_of() {
    awk -v d="$1" 'BEGIN {
        if (d ~ /^[0-9]+(\.[0-9]+)?ms$/) { sub(/ms$/, "", d); print d / 1000; exit }
        if (d ~ /^[0-9]+(\.[0-9]+)?s$/) { sub(/s$/, "", d); print d + 0; exit }
        if (d ~ /^[0-9]+(\.[0-9]+)?m$/) { sub(/m$/, "", d); print d * 60; exit }
        exit 1
    }'
}

# The seconds the `mutants` profile of a nextest config gives a test
# before killing it: period times terminate-after of its slow-timeout.
mutants_limit() {
    local config=$1 line period after seconds
    line=$(awk '
        /^[[:space:]]*\[/ { inside = ($0 ~ /^[[:space:]]*\[profile\.mutants\][[:space:]]*$/) }
        inside && /^[[:space:]]*slow-timeout[[:space:]]*=/ { print; exit }
    ' "$config")
    [ -n "$line" ] || die "no slow-timeout in the mutants profile of $config"
    period=$(sed -n 's/.*period[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' <<<"$line")
    after=$(sed -n 's/.*terminate-after[[:space:]]*=[[:space:]]*\([0-9][0-9]*\).*/\1/p' <<<"$line")
    if [ -z "$period" ] || [ -z "$after" ]; then
        die "the mutants slow-timeout in $config needs a period and terminate-after: $line"
    fi
    seconds=$(seconds_of "$period") || die "unknown duration $period in $config"
    awk -v s="$seconds" -v n="$after" 'BEGIN { print s * n }'
}

# "<binary> <test>" for every test the overrides of the `mutants` profile
# name. An override may set only a priority, as any other setting could
# change the limit, and its filter names one binary_id(=...) and its
# tests as test(=...).
prioritized_tests() {
    local config=$1
    awk '
        function refuse(why) {
            print "slow-tests: an override of the mutants profile in " FILENAME " " why > "/dev/stderr"
            failed = 1
            exit 1
        }
        function finish(    rest, token, binary, n, i, list) {
            if (!inside) return
            rest = filter
            while (match(rest, /(binary_id|test)\(=[^()]*\)/)) {
                token = substr(rest, RSTART, RLENGTH)
                rest = substr(rest, 1, RSTART - 1) substr(rest, RSTART + RLENGTH)
                if (token ~ /^binary_id/) {
                    if (binary != "") refuse("names two binaries")
                    binary = substr(token, 12, length(token) - 12)
                } else {
                    list[++n] = substr(token, 7, length(token) - 7)
                }
            }
            if (binary == "" || n == 0 || rest !~ /^[[:space:]()|&]*$/)
                refuse("needs a filter of one binary_id(=...) and its test(=...)")
            if (!priority) refuse("sets no priority")
            for (i = 1; i <= n; i++) print binary, list[i]
        }
        quoted {
            if (index($0, quote)) { sub(quote ".*", ""); quoted = 0 }
            filter = filter " " $0
            next
        }
        /^[[:space:]]*(#|$)/ { next }
        /^[[:space:]]*\[/ {
            finish()
            inside = ($0 ~ /^[[:space:]]*\[\[profile\.mutants\.overrides\]\]/)
            filter = ""
            priority = 0
            next
        }
        !inside { next }
        /^[[:space:]]*priority[[:space:]]*=/ { priority = 1; next }
        /^[[:space:]]*filter[[:space:]]*=/ {
            sub(/^[^=]*=[[:space:]]*/, "")
            quote = substr($0, 1, 3)
            if (quote != "\047\047\047" && quote != "\"\"\"") quote = substr($0, 1, 1)
            $0 = substr($0, length(quote) + 1)
            if (index($0, quote)) sub(quote ".*", "")
            else quoted = 1
            filter = $0
            next
        }
        { refuse("sets more than a priority: " $0) }
        END { if (!failed) finish() }
    ' "$config"
}

# "<seconds> <binary> <test>" for every test in a JUnit report.
report_tests() {
    awk '
        function attr(tag, name,    m) {
            if (match(tag, " " name "=\"[^\"]*\"")) {
                m = substr(tag, RSTART + length(name) + 3, RLENGTH - length(name) - 4)
                return m
            }
            return ""
        }
        BEGIN { RS = "<testcase" }
        NR > 1 {
            tag = substr($0, 1, index($0, ">"))
            gsub(/[\n\t]/, " ", tag)
            print attr(tag, "time"), attr(tag, "classname"), attr(tag, "name")
        }
    ' "$1"
}

# The tests of the crates in a JUnit report that took longer than budget
# seconds, slowest first.
slow_tests() {
    local junit=$1 budget=$2
    shift 2
    report_tests "$junit" | awk -v budget="$budget" -v crates="$*" '
        BEGIN {
            n = split(crates, list, " ")
            for (i = 1; i <= n; i++) pure[list[i]] = 1
        }
        {
            crate = $2
            sub(/::.*/, "", crate)
            if ((crate in pure) && $1 + 0 > budget + 0) print
        }
    ' | sort -k1,1gr
}

# The lines "<binary> <test>" of names that a JUnit report has no test for.
missing_tests() {
    local junit=$1 names=$2
    [ -n "$names" ] || return 0
    report_tests "$junit" | awk -v names="$names" '
        BEGIN { n = split(names, list, "\n") }
        { ran[$2 " " $3] = 1 }
        END { for (i = 1; i <= n; i++) if (!(list[i] in ran)) print list[i] }
    '
}

# "<seconds> <binary> <test>" for the tests in the logs of a mutation run
# that took longer than budget seconds, slowest first: without mutations,
# or as the median over the mutants no test caught, whose tests all ran.
slow_in_logs() {
    local logs=$1/log budget=$2 ran=() log
    for log in "$logs"/*.log; do
        if [ "$log" != "$logs/baseline.log" ] && [ -f "$log" ] &&
            grep -qE '^ +Summary \[.* passed' "$log" &&
            ! grep -qE '^ +Summary \[.*( failed|timed out)' "$log"; then
            ran+=("$log")
        fi
    done
    {
        if [ -f "$logs/baseline.log" ]; then
            test_times "$logs/baseline.log" | sed 's/^/baseline /'
        fi
        if [ ${#ran[@]} -gt 0 ]; then
            test_times "${ran[@]}" | sed 's/^/mutants /'
        fi
    } | sort -k1,1 -k3,4 -k2,2g | awk -v budget="$budget" '
        function finish(    median) {
            if (!n) return
            median = times[int((n + 1) / 2)]
            if (median > budget + 0 && median > worst[test] + 0) worst[test] = median
        }
        {
            if ($1 " " $3 " " $4 != group) { finish(); n = 0 }
            group = $1 " " $3 " " $4
            test = $3 " " $4
            times[++n] = $2 + 0
        }
        END { finish(); for (test in worst) printf "%.3f %s\n", worst[test], test }
    ' | sort -k1,1gr
}

# "<seconds> <binary> <test>" for each test that passed or ran out of time
# in nextest's output.
test_times() {
    sed -nE 's/^ +(PASS|TIMEOUT) \[ *([0-9.]+)s\] \([^)]*\) ([^ ]+) ([^ ]+)$/\2 \3 \4/p' "$@"
}

name_slow_in_logs() {
    local out=$1 limit budget slow
    [ -d "$out/log" ] || die "no logs in $out"
    limit=$(mutants_limit "$root/.config/nextest.toml")
    budget=$(awk -v l="$limit" 'BEGIN { print l / 2 }')
    slow=$(slow_in_logs "$out" "$budget")
    if [ -n "$slow" ]; then
        echo "tests over $budget s, half the $limit s a test gets; over the limit no mutant can be tested:"
        awk '{ printf "  %s s  %s %s\n", $1, $2, $3 }' <<<"$slow"
    fi
}

main() {
    if [ $# -eq 2 ] && [ "$1" = --mutants ]; then
        name_slow_in_logs "$2"
        return
    fi
    [ $# -eq 1 ] || die "usage: ci/slow-tests.sh <junit.xml> | --mutants <mutants.out>"
    local junit=$1 config=$root/.config/nextest.toml crates limit budget slow last missing
    [ -f "$junit" ] || die "no JUnit report at $junit"
    read -ra crates <<<"$(sed -n 's/^crates=(\(.*\))$/\1/p' "$root/docker/mutants.sh")"
    [ ${#crates[@]} -gt 0 ] || die "no crates=(...) line in docker/mutants.sh"
    last=$(prioritized_tests "$config")
    missing=$(missing_tests "$junit" "$last")
    if [ -n "$missing" ]; then
        echo "tests the mutants profile in .config/nextest.toml gives a priority, but no such test ran:" >&2
        awk '{ printf "  %s %s\n", $1, $2 }' <<<"$missing" >&2
        exit 1
    fi
    limit=$(mutants_limit "$config")
    budget=$(awk -v l="$limit" 'BEGIN { print l / 2 }')
    slow=$(slow_tests "$junit" "$budget" "${crates[@]}")
    if [ -n "$slow" ]; then
        echo "tests of pure crates over $budget s, half the $limit s a mutation run gives a test:" >&2
        awk '{ printf "  %s s  %s %s\n", $1, $2, $3 }' <<<"$slow" >&2
        exit 1
    fi
    echo "no test of a pure crate over $budget s"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
    main "$@"
fi
