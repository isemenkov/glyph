export UID := $(shell id -u)
export GID := $(shell id -g)

DEV := docker compose run --rm dev
GUI := docker compose run --rm gui
PROFILE := docker compose run --rm profile
PERF_ARGS ?= -e cycles:u --user-callchains -F 999 --call-graph dwarf
MUTANTS_MEM_PERCENT ?= 90

.DEFAULT_GOAL := help
.PHONY: help build test lint fmt deny ci test-health bench bench-profile bench-check coverage fuzz fuzz-list deps-check hooks pkg mutants run profile profile-report shell gui-shell docker-build clean-target clean

help: ## List targets
	@grep -E '^[a-z-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  %-16s %s\n", $$1, $$2}'

build: ## Debug build of the workspace
	$(DEV) cargo build --workspace --all-targets

test: ## Run the tests
	$(DEV) cargo nextest run --workspace --no-tests=warn

lint: ## fmt check and clippy
	$(DEV) sh -c 'cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings'

fmt: ## Format the code
	$(DEV) cargo fmt --all

deny: ## License, advisory, ban and source checks
	$(DEV) cargo deny check

ci: ## Format, then every check of the CI workflow: scripts, workflows, Dockerfiles, TOML, spelling, doc links, unused dependencies, secrets in the history, clippy, tests, doc tests, cargo deny, cargo vet
	$(DEV) docker/ci.sh

test-health: ## Time the checks, run the tests RUNS (10) times under load, report flaky and slow tests
	$(DEV) docker/test-health.sh $(or $(RUNS),10)

bench: ## Large-file benchmarks of the text core: ARGS="..."
	$(DEV) cargo bench -p glyph-bench $(ARGS)

bench-profile: ## glyph-bench benches under perf into profile/: ARGS="<bench> [filter] [--hot] [--timings]" or ARGS="--all ..."
	mkdir -p profile
	docker compose run --rm bench-profile docker/bench-profile.sh $(ARGS)

bench-check: ## Typing latency against its budgets, non-zero exit on a miss
	$(DEV) env GLYPH_BENCH_BUDGET=1 cargo bench -p glyph-bench --bench typing -- full_

coverage: ## Line coverage of the tests: HTML report in coverage/html/, a table per crate
	$(DEV) docker/coverage.sh

fuzz: ## Fuzz one target until a crash or Ctrl-C: ARGS="<target> [input file] [-- libFuzzer flags]"
	docker compose run --rm fuzz docker/fuzz.sh run $(ARGS)

fuzz-list: ## List the fuzz targets
	docker compose run --rm fuzz docker/fuzz.sh list

deps-check: ## Report advisories, duplicate dependencies, crate audits (new imported ones go to supply-chain/), and the workflow, launcher and dev image pins against their newest tags
	$(DEV) sh -c 'cargo deny check advisories && cargo tree --workspace --duplicates && cargo vet prune && cargo vet --locked && ci/pins.sh'

hooks: ## Scan staged changes for secrets before every commit in this clone (turn off: git config --unset core.hooksPath)
	git config core.hooksPath .githooks

pkg: ## Arch package of HEAD built and checked in the Arch container, to target/pkg/
	docker compose run --rm arch docker/arch/pkg.sh

mutants: ## Mutation run over the pure crates (ARGS="--changed-since last": the functions changed since the last run), memory capped at MUTANTS_MEM_PERCENT (90)% of the host's and each test's data at MUTANTS_TEST_MEM (2) GiB; MUTANTS_SEED sets the property tests' seed, ARGS="--iterate" resumes a run: ARGS="..."
	@kib=$$(awk -v p=$(MUTANTS_MEM_PERCENT) '/^MemTotal:/ { printf "%d", $$2 * p / 100 }' /proc/meminfo); \
	echo "memory limit $$(awk -v k=$$kib 'BEGIN { printf "%.1f", k / 1048576 }') GiB ($(MUTANTS_MEM_PERCENT)% of the host's), no swap"; \
	MUTANTS_MEM=$${kib}k docker compose run --rm -e MUTANTS_TEST_MEM -e MUTANTS_SEED mutants docker/mutants.sh $(ARGS)

run: ## Run the editor on the host Wayland session: ARGS="<file>"
	$(GUI) cargo run -p glyph -- $(ARGS)

profile: ## Record the release editor under perf into profile/perf.data: ARGS="<file>", PERF_ARGS="..."
	mkdir -p profile
	$(PROFILE) sh -c 'cargo build --profile profiling -p glyph \
		&& perf record $(PERF_ARGS) -o profile/perf.data -- "$$CARGO_TARGET_DIR/profiling/glyph" $(ARGS)'

profile-report: ## Open perf report on profile/perf.data
	$(PROFILE) perf report -i profile/perf.data

shell: ## Shell in the dev container
	$(DEV) bash

gui-shell: ## Shell in the container with the host Wayland socket
	$(GUI) bash

docker-build: ## Rebuild the dev and Arch images
	docker compose build
	docker compose --profile pkg build arch

clean-target: ## Empty the target volume, keep downloads
	$(DEV) sh -c 'rm -rf "$$CARGO_TARGET_DIR"/* "$$CARGO_TARGET_DIR"/.[!.]*'
	rm -rf target

clean: ## Remove all build caches
	docker compose down --volumes
	rm -rf target
