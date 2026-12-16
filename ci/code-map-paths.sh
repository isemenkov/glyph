#!/usr/bin/env bash
# Checks that every file and folder the code map's tables name exists,
# run by docker/ci.sh. Needs awk.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)

die() {
    echo "code-map-paths: $*" >&2
    exit 1
}

# One line per path a table names: the map's line, the crate, the path
# as written, then the folders named before it in the same cell.
table_paths() {
    awk '
        function crate_of(cell) {
            return match(cell, /`glyph(-[a-z]+)?`/) ? substr(cell, RSTART + 1, RLENGTH - 2) : ""
        }
        function cells(line, out,    n) {
            sub(/^\|/, "", line)
            sub(/\|[ \t]*$/, "", line)
            return split(line, out, "|")
        }
        !/^\|/ { header = 1; next }
        /^\|[-| :]+\|[ \t]*$/ { next }
        header {
            header = 0
            delete column
            n = cells($0, c)
            for (i = 2; i <= n; i++) column[i] = crate_of(c[i])
            next
        }
        {
            n = cells($0, c)
            for (i = 2; i <= n; i++) {
                crate = (i in column && column[i] != "") ? column[i] : crate_of(c[1])
                if (crate == "") continue
                if (i == 2 && crate_of(c[1]) != "") print NR "\t" crate "\t"
                folders = ""
                rest = c[i]
                while (match(rest, /`[^`]+`/)) {
                    token = substr(rest, RSTART + 1, RLENGTH - 2)
                    rest = substr(rest, RSTART + RLENGTH)
                    sub(/<.*/, "", token)
                    if (token !~ /^[A-Za-z0-9_.\/-]+$/) continue
                    if (token !~ /\/$/ && token !~ /[^.\/]\.[A-Za-z0-9]+$/) continue
                    print NR "\t" crate "\t" token folders
                    if (token ~ /\/$/) folders = folders "\t" token
                }
            }
        }
    ' "$1"
}

# The lines of table_paths whose path is not under the crate's src/,
# under a folder named before it in the cell, or at the repository root.
missing_paths() {
    local map=$1 top=$2 line crate path src folder found
    local -a folders
    while IFS=$'\t' read -r line crate path rest; do
        src=$top/crates/$crate/src
        if [ -z "$path" ]; then
            [ -d "$src" ] || printf '%s\t%s\t%s\n' "$line" "$crate" "crates/$crate/src/"
            continue
        fi
        found=0
        if [ -e "$src/$path" ] || [ -e "$top/$path" ]; then
            found=1
        else
            IFS=$'\t' read -ra folders <<<"$rest"
            for folder in "${folders[@]}"; do
                if [ -e "$src/$folder$path" ]; then
                    found=1
                    break
                fi
            done
        fi
        [ "$found" -eq 1 ] || printf '%s\t%s\t%s\n' "$line" "$crate" "$path"
    done < <(table_paths "$map")
}

main() {
    [ $# -eq 0 ] || die "usage: ci/code-map-paths.sh"
    local map=$root/docs/architecture/code-map.md missing
    [ -f "$map" ] || die "no code map at $map"
    missing=$(missing_paths "$map" "$root")
    if [ -n "$missing" ]; then
        echo "paths in docs/architecture/code-map.md that do not exist:" >&2
        awk -F '\t' '{ printf "  line %s, %s: %s\n", $1, $2, $3 }' <<<"$missing" >&2
        exit 1
    fi
    echo "every path in docs/architecture/code-map.md exists"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
    main "$@"
fi
