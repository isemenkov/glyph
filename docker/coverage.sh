#!/usr/bin/env bash
# Line coverage of the workspace's tests, run by `make coverage` and the
# Coverage workflow in the dev container. Writes the HTML report to
# coverage/html/ and Markdown tables, per crate and of the files with the
# most lines not run, to coverage/summary.md.
# Reports only: no threshold.
set -euo pipefail

usage() {
    echo "usage: docker/coverage.sh | docker/coverage.sh table <llvm-cov json>" >&2
}

# The table of `cargo llvm-cov report --json --summary-only` output, least
# covered crate first, then of the 20 files with the most lines not run.
table() {
    printf '## Line coverage\n\n| Crate | Lines | Covered | Share |\n|---|---|---|---|\n'
    jq -r '
        def row(name): "| \(name) | \(.count) | \(.covered) | \(
            if .count == 0 then "–" else (1000 * .covered / .count | round / 10 | tostring) + " %" end) |";
        [.data[0].files[]
            | (.filename | capture("/crates/(?<crate>[^/]+)/").crate) as $crate
            | {crate: $crate, count: .summary.lines.count, covered: .summary.lines.covered}]
        | (group_by(.crate)
            | map({crate: .[0].crate, count: (map(.count) | add), covered: (map(.covered) | add)})
            | sort_by(if .count == 0 then 2 else .covered / .count end)
            | .[] | row(.crate)),
          ({count: (map(.count) | add // 0), covered: (map(.covered) | add // 0)} | row("All"))
    ' "$1"
    printf '\n## Most lines not run\n\n| File | Lines | Not run |\n|---|---|---|\n'
    jq -r '
        [.data[0].files[]
            | {file: (.filename | capture("/crates/(?<file>.*)").file), lines: .summary.lines.count}
                + {missed: (.summary.lines.count - .summary.lines.covered)}
            | select(.missed > 0)]
        | sort_by(-.missed, .file)[:20][]
        | "| \(.file) | \(.lines) | \(.missed) |"
    ' "$1"
}

main() {
    case "${1:-}" in
        '') ;;
        table)
            [ $# -eq 2 ] || { usage; exit 2; }
            table "$2"
            return
            ;;
        *) usage; exit 2 ;;
    esac
    cd "$(dirname "$0")/.."
    rm -rf coverage
    mkdir coverage
    cargo llvm-cov clean --workspace
    # A failing test still leaves a report of the rest, then fails the run.
    local status=0
    cargo llvm-cov nextest --no-report --locked --workspace --profile coverage --no-tests=warn || status=$?
    cargo llvm-cov report --html --output-dir coverage
    cargo llvm-cov report --json --summary-only --output-path coverage/summary.json
    table coverage/summary.json | tee coverage/summary.md
    return "$status"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
    main "$@"
fi
