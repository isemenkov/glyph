#!/usr/bin/env bash
# cargo mutants over the pure crates, run by `make mutants` in the
# mutants compose service. Arguments go to cargo mutants, except
# --changed-since <rev|last>, which keeps the mutants of the functions
# changed since rev (last: the commit of the last run in
# docs/architecture/testing.md), chosen by ci/mutants-diff.py.
# --iterate resumes the run in mutants.out/. --shard k/n runs one part of
# n, k from 0, of the mutants the other arguments choose.
set -euo pipefail

# ci/mutants-due.sh reads the pure crates from this line.
crates=(glyph-agent glyph-core glyph-editor glyph-config glyph-lsp glyph-remote glyph-syntax)
mib=1048576
# One worker over glyph-editor (2026-11-04): memory.peak and its /tmp
# copy with target dir, each plus 25 %.
worker_memory=$((3200 * mib))
worker_disk=$((1600 * mib))
reserve=$((2048 * mib))
floor=$((1024 * mib))
max_jobs=8
cpus_per_job=2
# Largest peak RSS of a test process without mutations (568 MiB, 2026-12-03),
# times 2, rounded up to whole GiB: MUTANTS_TEST_MEM overrides it.
test_memory_gib=2
cgroup=/sys/fs/cgroup

gib() {
    awk -v b="$1" 'BEGIN { printf "%.1f GiB", b / 1073741824 }'
}

free_bytes() {
    df -Pk -- "$1" | awk 'NR == 2 { printf "%d", $4 * 1024 }'
}

# job_count <cpus> <memory> <free disk> [jobs the user asked for]
job_count() {
    local cpus=$1 memory=$2 free=$3 jobs=${4:-} spare
    if [ -n "$jobs" ]; then
        case "$jobs" in *[!0-9]* | 0) jobs=1 ;; esac
        echo "$jobs"
        return
    fi
    spare=$((free > reserve ? free - reserve : 0))
    jobs=$((cpus / cpus_per_job))
    jobs=$((memory / worker_memory < jobs ? memory / worker_memory : jobs))
    jobs=$((spare / worker_disk < jobs ? spare / worker_disk : jobs))
    jobs=$((jobs > max_jobs ? max_jobs : jobs))
    echo $((jobs < 1 ? 1 : jobs))
}

# The memory the kernel cannot take back. memory.peak would count the file
# cache too, which builds fill up to the limit.
used_memory() {
    awk '$1 ~ /^(anon|shmem|kernel|slab_reclaimable)$/ { v[$1] = $2 }
        END {
            if (!("anon" in v)) exit
            printf "%d\n", v["anon"] + v["shmem"] + v["kernel"] - v["slab_reclaimable"]
        }' "$cgroup/memory.stat" 2>/dev/null || true
}

# sample_memory <pid> <file>: appends each new highest value while pid runs.
sample_memory() {
    local used peak=0
    while kill -0 "$1" 2>/dev/null; do
        used=$(used_memory)
        [ -n "$used" ] || return 0
        if [ "$used" -gt "$peak" ]; then
            peak=$used
            echo "$peak" >>"$2"
        fi
        sleep 1
    done
}

# peak_line <file> <memory>
peak_line() {
    local peak
    peak=$(tail -n 1 "$1" 2>/dev/null || true)
    [ -n "$peak" ] || return 0
    echo "the run used at most $(gib "$peak") of $(gib "$2") of memory, read every second, without file cache"
}

if [[ "${BASH_SOURCE[0]}" != "$0" ]]; then
    return 0
fi

no_limit=false
user_jobs=""
changed_since=""
since_given=false
lists=false
shard=""
sharding=round-robin
resume=false
partial=false
args=()
prev=""
for arg in "$@"; do
    case "$prev" in
        --jobs | -j) user_jobs=$arg ;;
        --changed-since) changed_since=$arg; prev=""; continue ;;
        --shard) shard=$arg; prev=""; continue ;;
        --sharding) sharding=$arg; prev=""; continue ;;
    esac
    case "$arg" in
        --no-memory-limit) no_limit=true; prev=$arg; continue ;;
        --changed-since) since_given=true; prev=$arg; continue ;;
        --changed-since=*) since_given=true; changed_since=${arg#--changed-since=}; prev=$arg; continue ;;
        --shard | --sharding) prev=$arg; continue ;;
        --shard=*) shard=${arg#--shard=}; prev=$arg; continue ;;
        --sharding=*) sharding=${arg#--sharding=}; prev=$arg; continue ;;
        --list | --list-files) lists=true ;;
        --iterate) resume=true; prev=$arg; continue ;;
        --jobs=*) user_jobs=${arg#--jobs=} ;;
        -j?*) user_jobs=${arg#-j} ;;
        --shuffle) prev=$arg; continue ;;
        --jobs | -j) ;;
        *) case "$prev" in --jobs | -j) ;; *) partial=true ;; esac ;;
    esac
    args+=("$arg")
    prev=$arg
done
if [ "$since_given" = true ] && [ -z "$changed_since" ]; then
    echo "--changed-since needs a revision, or last for the last run's commit" >&2
    exit 2
fi

if [ "$prev" = --shard ] || [ "$prev" = --sharding ]; then
    echo "$prev needs a value" >&2
    exit 2
fi
part=${shard:-0/1}
if ! [[ $part =~ ^(0|[1-9][0-9]{0,2})/([1-9][0-9]{0,2})$ ]] || [ "${BASH_REMATCH[1]}" -ge "${BASH_REMATCH[2]}" ]; then
    echo "--shard must be k/n with k from 0 to n - 1, not $part" >&2
    exit 2
fi
shard_args=()
if [ "${part#*/}" -gt 1 ]; then
    shard_args=(--shard "$part" --sharding "$sharding")
fi

here=$(cd "$(dirname "$0")" && pwd)
due=$here/../ci/mutants-due.sh
rev=""
if [ -n "$changed_since" ]; then
    rev=$("$due" since "$changed_since")
fi

if [ "$partial" = true ]; then
    scope=partial
elif [ -z "$changed_since" ]; then
    scope=full
elif [ "$changed_since" = last ]; then
    scope=changed
else
    scope=partial
fi

limit=$(cat "$cgroup/memory.max" 2>/dev/null || echo max)
case "$limit" in
    '' | max | 0)
        if [ "$no_limit" = false ]; then
            echo "mutants runs only with a memory limit: run it with make mutants, or pass --no-memory-limit" >&2
            exit 1
        fi
        memory=$(awk '/^MemTotal:/ { printf "%d", $2 * 1024 }' /proc/meminfo)
        echo "no memory limit; $(gib "$memory") of memory"
        ;;
    *)
        memory=$limit
        echo "memory limit $(gib "$memory")"
        ;;
esac

tmp=${TMPDIR:-/tmp}
free=$(free_bytes "$tmp")
cpus=$(nproc)
jobs_args=()
jobs=$(job_count "$cpus" "$memory" "$free" "$user_jobs")
if [ -z "$user_jobs" ]; then
    jobs_args=(--jobs "$jobs")
fi

if [ "$lists" = false ]; then
    needed=$((jobs * worker_disk + reserve))
    if [ "$free" -lt "$needed" ]; then
        echo "$jobs jobs need $(gib "$needed") free in $tmp ($(gib "$worker_disk") per job and $(gib "$reserve") to spare), $(gib "$free") is free" >&2
        exit 1
    fi
fi

host=$(rustc -vV | awk '/^host:/ { print $2 }')
runner_var=CARGO_TARGET_$(tr 'a-z-' 'A-Z_' <<<"$host")_RUNNER
if [ -n "${!runner_var:-}" ]; then
    echo "$runner_var is already set; mutants runs each test under its own runner to limit its memory" >&2
    exit 1
fi
test_memory=${MUTANTS_TEST_MEM:-$test_memory_gib}
case "$test_memory" in
    '' | *[!0-9]* | 0)
        echo "MUTANTS_TEST_MEM must be a whole number of GiB, not $test_memory" >&2
        exit 2
        ;;
esac
test_data=$((test_memory * 1024 * mib))
echo "data memory limit per test process: $test_memory GiB"

stage=$(mktemp -d "$tmp/glyph-mutants.XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/tests" "$stage/run"
"$due" run-config >"$stage/mutants.toml"

set_packages() {
    local crate
    packages=()
    for crate in "${crates[@]}"; do
        packages+=(-p "$crate")
    done
}
set_packages
if [ -n "$rev" ]; then
    cargo mutants --list "${packages[@]}" >"$stage/names.txt" &
    names=$!
    cargo mutants --list --json --config "$stage/mutants.toml" "${packages[@]}" >"$stage/all.json"
    wait "$names"
    touched=$("$here/../ci/mutants-diff.py" "$rev" "$stage/all.json" "$stage/names.txt" "$stage/changed.diff")
    if [ -z "$touched" ]; then
        echo "nothing to mutate: no function with mutants changed since $rev"
        if [ "$scope" = changed ] && [ "$lists" = false ]; then
            "$due" record-line changed "$(date -u +%F)" "$(git rev-parse HEAD)"
        fi
        exit 0
    fi
    mapfile -t crates <<<"$touched"
    set_packages
    args+=(--in-diff "$stage/changed.diff")
fi
if [ "$lists" = true ]; then
    cargo mutants "${packages[@]}" "${args[@]}" "${shard_args[@]}"
    exit
fi

isolated() {
    GLYPH_TEST_DATA=$test_data GLYPH_TEST_TMP=$stage/tests "$here/test-limit.sh" "$@"
}
# shellcheck disable=SC2016 # the inner shell expands it
if ! isolated sh -c 'echo x >"$TMPDIR/x"' || isolated sh -c 'echo x >"$0"' "$stage/outside" 2>/dev/null; then
    echo "tests cannot be kept from writing to the mutants' trees: this needs setpriv and a kernel with Landlock" >&2
    exit 1
fi

commit=$(git rev-parse HEAD)
seed=$("$due" seed "$commit")
case "$seed" in
    '' | *[!0-9]*)
        echo "MUTANTS_SEED must be a whole number, not $seed" >&2
        exit 2
        ;;
esac
echo "seed of the property tests: $seed"

cargo mutants --list "${packages[@]}" "${args[@]}" | LC_ALL=C sort >"$stage/excluded.txt"
cargo mutants --list --config "$stage/mutants.toml" "${packages[@]}" "${args[@]}" |
    LC_ALL=C sort >"$stage/whole.txt"
LC_ALL=C comm -13 "$stage/excluded.txt" "$stage/whole.txt" >"$stage/run/controls.txt"
if [ ${#shard_args[@]} -gt 0 ]; then
    cp "$stage/whole.txt" "$stage/run/whole.txt"
    cargo mutants --list --config "$stage/mutants.toml" "${packages[@]}" "${args[@]}" "${shard_args[@]}" |
        LC_ALL=C sort >"$stage/run/all.txt"
else
    cp "$stage/whole.txt" "$stage/run/all.txt"
fi
cat >"$stage/run/run.json" <<EOF
{
  "commit": "$commit",
  "seed": "$seed",
  "scope": "$scope",
  "part": "$part",
  "date": "$(date -u +%F)"
}
EOF
if [ ${#shard_args[@]} -gt 0 ]; then
    echo "part $part of $(wc -l <"$stage/whole.txt") mutants"
fi
echo "mutants: $(wc -l <"$stage/run/all.txt"), $(LC_ALL=C comm -12 "$stage/run/all.txt" "$stage/run/controls.txt" | wc -l) of them controls"
if [ "$resume" = true ]; then
    "$due" resumable mutants.out "$commit" "$stage/run/all.txt" "$part"
    args+=(--iterate)
    if [ ${#shard_args[@]} -gt 0 ]; then
        # cargo-mutants drops the caught mutants before it takes the shard,
        # so --shard would now pick others. The other parts' mutants count
        # as caught before instead.
        LC_ALL=C comm -23 "$stage/whole.txt" "$stage/run/all.txt" >>mutants.out/previously_caught.txt
        shard_args=()
    fi
elif [ ! -s "$stage/run/all.txt" ] && [ ${#shard_args[@]} -gt 0 ]; then
    echo "part $part has no mutants"
    rm -rf mutants.out.old
    if [ -e mutants.out ]; then
        mv mutants.out mutants.out.old
    fi
    mkdir mutants.out
    cp "$stage"/run/* mutants.out/
    exit 0
fi

threads=$((cpus / jobs > 1 ? cpus / jobs : 1))
echo "$(gib "$free") free in $tmp; jobs: $jobs, test threads per job: $threads"

command=(cargo mutants --config "$stage/mutants.toml" --shuffle "${packages[@]}" "${jobs_args[@]}" "${args[@]}" "${shard_args[@]}")
echo "\$ ${command[*]}"

before=$(stat -c %i mutants.out 2>/dev/null || true)
# Parallel workers sharing one target dir test each other's builds: each
# copy of the tree needs its own.
env -u CARGO_TARGET_DIR NEXTEST_PROFILE=mutants NEXTEST_TEST_THREADS="$threads" \
    "$runner_var=$here/test-limit.sh" GLYPH_TEST_DATA="$test_data" GLYPH_TEST_TMP="$stage/tests" \
    PROPTEST_RNG_SEED="$seed" \
    "${command[@]}" &
pid=$!

# A run that is cut off must leave these too, so they are added as soon as
# cargo-mutants has moved the previous mutants.out/ away.
keep_record() {
    while [ ! -e mutants.out/lock.json ] || [ "$(stat -c %i mutants.out)" = "$before" ]; do
        kill -0 "$pid" 2>/dev/null || return 0
        sleep 0.2
    done
    if [ "$resume" = true ]; then
        mv mutants.out.old mutants.out/earlier || return 1
    fi
    cp "$stage"/run/* mutants.out/
}

low_disk=false
watch() {
    while kill -0 "$pid" 2>/dev/null; do
        if [ "$(free_bytes "$tmp")" -lt "$floor" ]; then
            # cargo-mutants stops its workers and keeps mutants.out/ on SIGINT.
            kill -INT "$pid" 2>/dev/null || true
            echo low > "$tmp/glyph-mutants-low-disk"
            return
        fi
        sleep 5
    done
}
rm -f "$tmp/glyph-mutants-low-disk"
watch &
watcher=$!
sample_memory "$pid" "$stage/memory-peak" &
sampler=$!
trap 'kill -INT "$pid" 2>/dev/null || true' INT TERM
if ! keep_record; then
    echo "the run's commit, seed and controls cannot be saved in mutants.out/" >&2
    kill -INT "$pid" 2>/dev/null || true
fi

status=0
wait "$pid" || status=$?
kill "$watcher" "$sampler" 2>/dev/null || true
wait "$watcher" "$sampler" 2>/dev/null || true
if [ -e "$tmp/glyph-mutants-low-disk" ]; then
    low_disk=true
    rm -f "$tmp/glyph-mutants-low-disk"
fi

peak_line "$stage/memory-peak" "$memory"
kills=$(awk '$1 == "oom_kill" { print $2 }' "$cgroup/memory.events" 2>/dev/null || true)
if [ -n "$kills" ] && [ "$kills" -gt 0 ]; then
    echo "the memory limit killed $kills processes; their mutants show as caught or unviable"
fi
# A test that nextest already stopped for its time may still abort on the
# limit while it is terminated; its mutant counts as a timeout.
aborts=0
for log in mutants.out/log/*.log; do
    if [ -e "$log" ] && grep -q "memory allocation of .* failed" "$log" && ! grep -q "TIMEOUT" "$log"; then
        aborts=$((aborts + 1))
    fi
done
if [ "$aborts" -gt 0 ]; then
    echo "$aborts tests ran out of their $test_memory GiB; their mutants count as caught"
fi
"$due" failed-tests mutants.out || echo "the failed tests of each mutant cannot be saved in mutants.out/" >&2
"$here/../ci/slow-tests.sh" --mutants mutants.out || echo "the slow tests of the run cannot be named" >&2
verdict=""
if [ -e mutants.out/run.json ]; then
    verdict=$("$due" summary mutants.out | sed -n 3p)
    echo "$verdict"
    if [ "$status" -eq 2 ] &&
        [ -z "$(LC_ALL=C sort mutants.out/missed.txt | LC_ALL=C comm -23 - mutants.out/controls.txt)" ]; then
        status=0
    fi
fi
if [ "$low_disk" = true ]; then
    echo "stopped: less than $(gib "$floor") free for the mutants' copies; mutants.out/ keeps the mutants tested so far" >&2
    exit 1
fi
case "$status" in
    0) ;;
    2) echo "some mutants were missed; ci/mutants-due.sh summary lists them without the controls" >&2 ;;
    3) echo "some mutants timed out; see mutants.out/timeout.txt" >&2 ;;
    4) echo "the tests fail without mutations; see mutants.out/log/baseline.log" >&2 ;;
    *) echo "${command[*]} failed (exit $status)" >&2 ;;
esac
case "$status $verdict" in
    "0 Does not hold"*) status=1 ;;
esac
exit "$status"
