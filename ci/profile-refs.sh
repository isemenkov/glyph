#!/usr/bin/env bash
# The two commits a Profile run compares, and whether the benches they
# build are the same, in which case profiling both says nothing.
set -euo pipefail
shopt -s inherit_errexit

usage() {
    cat <<'USAGE'
usage: ci/profile-refs.sh <repo> [<base>] [<last>]

  repo   a checkout of head with its history
  base   a branch or revision; empty: last, or head's parent when last is
         empty or not an ancestor of head
  last   the commit of the last successful Profile run

Prints head=, base=, same= (true when both build the same code) and
reason= (a Markdown sentence) as lines for $GITHUB_OUTPUT.
USAGE
}

die() {
    echo "profile-refs: $*" >&2
    exit 1
}

commit_of() {
    git -C "$repo" rev-parse --verify -q "$1^{commit}"
}

# Without the version every change bumps: the workspace's in Cargo.toml.
manifest_code() {
    awk '
        /^\[/ { own = ($0 ~ /^\[workspace\.package\]/) }
        own && /^version *=/ { next }
        { print }
    '
}

# The same for Cargo.lock: packages without a source are the workspace's.
lock_code() {
    awk '
        function flush(    i) {
            for (i = 1; i <= n; i++) {
                if (package && !sourced && line[i] ~ /^version = /) continue
                print line[i]
            }
            n = 0
            package = sourced = 0
        }
        /^\[/ { flush() }
        /^\[\[package\]\]/ { package = 1 }
        /^source = / { sourced = 1 }
        { line[++n] = $0 }
        END { flush() }
    '
}

# Everything that decides what the benches compile to.
code_of() {
    local commit=$1
    git -C "$repo" ls-tree -r "$commit" -- \
        crates .cargo/config.toml rust-toolchain.toml docker/dev
    git -C "$repo" show "$commit:Cargo.toml" | manifest_code
    git -C "$repo" show "$commit:Cargo.lock" | lock_code
}

main() {
    case "${1:-}" in
        -h | --help | help) usage; return ;;
    esac
    if [ $# -lt 1 ] || [ $# -gt 3 ]; then
        usage >&2
        exit 2
    fi
    repo=$1
    local named=${2:-} last=${3:-} head base origin same=false reason head_code base_code
    head=$(commit_of HEAD) || die "no commit checked out in $repo"
    if [ -n "$named" ]; then
        base=$(commit_of "refs/remotes/origin/$named" || commit_of "$named") ||
            die "no commit named $named"
        origin="as asked for"
    elif [ -n "$last" ] && git -C "$repo" merge-base --is-ancestor "$last" "$head" 2>/dev/null; then
        base=$(commit_of "$last")
        origin="the last profiled commit"
    else
        base=$(commit_of "$head~1") || die "head $head has no parent to compare with"
        if [ -n "$last" ]; then
            origin="head's parent: the last profiled commit, \`${last:0:7}\`, is not an ancestor of head"
        else
            origin="head's parent: no earlier successful run"
        fi
    fi
    if [ "$base" = "$head" ]; then
        same=true
        reason="Base ($origin) and head are one commit, \`${head:0:7}\`: head profiled alone, no change column."
    else
        head_code=$(code_of "$head")
        base_code=$(code_of "$base")
        if [ "$head_code" = "$base_code" ]; then
            same=true
            reason="Base \`${base:0:7}\` ($origin) and head \`${head:0:7}\` build the same code: head profiled alone, no change column."
        else
            reason="Base \`${base:0:7}\` ($origin), head \`${head:0:7}\`."
        fi
    fi
    printf '%s\n' "head=$head" "base=$base" "same=$same" "reason=$reason"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
    main "$@"
fi
