#!/usr/bin/env bash
# Every check of `make ci`, run in the dev container by `make ci` and by
# the CI workflow. Formats the code first; --check checks the formatting
# instead, as the workflow must not change the tree.
set -euo pipefail

fmt=(cargo fmt --all)
toml=(taplo fmt)
case "${1:-}" in
    '') ;;
    --check) fmt+=(--check); toml+=(--check) ;;
    *) echo "usage: docker/ci.sh [--check]" >&2; exit 2 ;;
esac

cd "$(dirname "$0")/.."

run() {
    echo "\$ $*"
    "$@"
}

run "${fmt[@]}"
run "${toml[@]}"
run taplo lint
run shellcheck -x ci/*.sh docker/*.sh docker/arch/*.sh .githooks/*
run actionlint
run zizmor --offline --quiet .github/workflows
run hadolint docker/dev/Dockerfile docker/arch/Dockerfile
run gitleaks git --redact --verbose --no-banner .
run typos
run lychee --config lychee.toml --offline --no-progress README.md CHANGELOG.md CLAUDE.md docs
run cargo machete
run ci/test.sh
run ci/code-map-paths.sh
run cargo clippy --locked --workspace --all-targets -- -D warnings
run cargo nextest run --locked --workspace --profile ci --no-tests=warn
# nextest keeps its store under the workspace's target/, not CARGO_TARGET_DIR.
run ci/slow-tests.sh target/nextest/ci/junit.xml
run cargo test --locked --workspace --doc
run cargo deny check
run cargo vet --locked
