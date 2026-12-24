#!/usr/bin/env bash
# Hetzner Cloud servers for one workflow run each, every server running
# one just-in-time GitHub runner, used by the Mutants, Profile and Fuzz
# workflows; the reaper deletes those left past their deadline.
set -Eeuo pipefail

HCLOUD_VERSION=v1.71.0
RUNNER_VERSION=v2.338.2

LABEL=glyph-ci
RUNNER_UID=1001
# Hetzner mails a root password for a server created without an SSH key.
# Nobody holds the private half of this one, and the firewall drops all
# inbound traffic anyway. Hetzner takes each public key once per project,
# whatever its name: a copy of this script needs a new one.
SSH_PUBLIC_KEY="ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIHkbxDegv/OGDKVEOzISkUS6++gy36xw0YX/JV0eDvX4 glyph-ci-no-private-key"

usage() {
    cat <<'EOF'
usage: ci/hetzner.sh <command>

  install                     download the pinned hcloud CLI into ~/.local/bin
  ci-passed <sha> [minutes]   exit 0 when the newest CI run of the commit
                              succeeded; wait while it is queued or running,
                              up to <minutes> (default 45), polling every
                              POLL seconds (default 30); fail otherwise
  types <kind> [min-cores]    list matching server types and locations,
                              best first, with the ones over MAX_PRICE
  up <name> <kind|type> [<hours>] [--perf]
                              create a server running one just-in-time
                              GitHub runner labelled <name>, wait until it
                              is online; with SERVERS set, that many
                              servers, <name>-0 and on, or none
  cost <name> <hourly>        print the billed hours and net EUR of the
                              server so far
  down <name>                 delete the server and its runner registration;
                              with SERVERS set, those of all its servers
  reap [--dry-run]            delete glyph-ci servers past their deadline

kind: mutants (lowest price per vCPU-hour, at least 1 GiB per vCPU, 8 or
more vCPUs) or profile (dedicated vCPUs, 4 of them, cheapest); any other
value is a server type name.

MAX_PRICE caps the net EUR per hour of the server (default: 0.05 for
mutants, 0.15 for profile, none for a named type). When every type and
location under it is sold out, up waits a minute and tries again, 5
times, then fails. A type over a limit of the Hetzner project is not
tried again; when that stops every type, up fails at once.

SERVERS (1 to 9) makes up create <name>-0 to <name>-<SERVERS - 1>, all of
one type at one price, in any location. A type that cannot give all of
them is given up and its servers are deleted. When up fails, for a runner
that does not come online too, it deletes every server it created.

MAX_COST caps the net EUR of one run: each type may live
floor(MAX_COST / its hourly price) started hours, at most 24, and a type
that cannot afford MIN_HOURS (1 to 24, default 1) is skipped; <hours> is
then not needed. When no type is left, up fails without creating
anything and names the MAX_COST that would do. The SERVERS share MAX_COST
evenly. Without MAX_COST the server lives <hours> started hours and
MIN_HOURS is refused. up outputs the hours and job-minutes (hours * 60 -
10, less the minutes between the first server and the last) for the job
timeout.

ci-passed reads GH_TOKEN (Actions: read) and GITHUB_REPOSITORY; up and
down read HCLOUD_TOKEN, GH_TOKEN (Administration: write on the
repository) and GITHUB_REPOSITORY.
EOF
}

die() {
    echo "hetzner: $*" >&2
    exit 1
}

need() {
    for tool in "$@"; do
        command -v "$tool" >/dev/null || die "$tool not found"
    done
}

need_env() {
    for var in "$@"; do
        [ -n "${!var:-}" ] || die "$var is not set"
    done
}

output() {
    echo "$1=$2"
    if [ -n "${GITHUB_OUTPUT:-}" ]; then
        echo "$1=$2" >>"$GITHUB_OUTPUT"
    fi
}

cmd_install() {
    need curl sha256sum tar
    local dir="$HOME/.local/bin" tmp
    tmp=$(mktemp -d)
    local base="https://github.com/hetznercloud/cli/releases/download/$HCLOUD_VERSION"
    curl -fsSL -o "$tmp/hcloud-linux-amd64.tar.gz" "$base/hcloud-linux-amd64.tar.gz"
    curl -fsSL -o "$tmp/checksums.txt" "$base/checksums.txt"
    (cd "$tmp" && grep ' hcloud-linux-amd64.tar.gz$' checksums.txt | sha256sum -c --quiet -)
    mkdir -p "$dir"
    tar -xzf "$tmp/hcloud-linux-amd64.tar.gz" -C "$dir" hcloud
    rm -rf "$tmp"
    if [ -n "${GITHUB_PATH:-}" ]; then
        echo "$dir" >>"$GITHUB_PATH"
    fi
    "$dir/hcloud" version
}

default_max_price() {
    case $1 in
    mutants) echo 0.05 ;;
    profile) echo 0.15 ;;
    *) echo 1000 ;;
    esac
}

# Prints "<type> <location> <net EUR per hour> <vCPUs>" for every type of
# the kind in every location that orders it at or under max, best first;
# with "over", only the ones above max instead.
candidates() {
    local kind=$1 max=$2 which=${3:-within} min_cores=${4:-8}
    need hcloud jq
    hcloud server-type list -o json | rank "$kind" "$max" "$which" "$min_cores"
}

rank() {
    jq -r --arg kind "$1" --argjson max "$2" --arg which "$3" --argjson min "${4:-8}" '
        map(select(.architecture == "x86"
            and ((.deprecated // false) | not)
            and (.deprecation == null)))
        | (if $kind == "mutants" then
            map(select(.memory >= .cores and .cores >= $min))
        elif $kind == "profile" then
            map(select(.cpu_type == "dedicated" and .cores == 4))
        else
            map(select(.name == $kind))
        end)
        | [.[] as $t
            | ([$t.locations // [] | .[] | select(.deprecation == null) | .name]) as $orderable
            | $t.prices[]
            | select(($t.locations == null) or (.location as $l | $orderable | any(. == $l)))
            | {
                name: $t.name,
                location: .location,
                cores: $t.cores,
                hourly: ((.price_hourly.net | tonumber) + 0)
            }]
        | map(select(if $which == "over" then .hourly > $max else .hourly <= $max end))
        | (if $kind == "mutants" then sort_by(.hourly / .cores, -.cores, .hourly) else sort_by(.hourly) end)
        | .[] | "\(.name) \(.location) \(.hourly) \(.cores)"'
}

cmd_types() {
    [ $# -ge 1 ] || die "types needs a kind"
    need_env HCLOUD_TOKEN
    local kind=$1 min_cores=${2:-8} max
    max=${MAX_PRICE:-$(default_max_price "$kind")}
    echo "at most $max EUR/h net:"
    candidates "$kind" "$max" within "$min_cores"
    echo "over $max EUR/h net:"
    candidates "$kind" "$max" over "$min_cores"
}

ensure_resources() {
    hcloud firewall describe "$LABEL" >/dev/null 2>&1 ||
        hcloud firewall create --name "$LABEL" --label "$LABEL=true" >/dev/null ||
        hcloud firewall describe "$LABEL" >/dev/null
    hcloud ssh-key describe "$LABEL" >/dev/null 2>&1 ||
        hcloud ssh-key create --name "$LABEL" --label "$LABEL=true" --public-key "$SSH_PUBLIC_KEY" >/dev/null ||
        hcloud ssh-key describe "$LABEL" >/dev/null
}

user_data() {
    local jit=$1 perf=$2 version=${RUNNER_VERSION#v}
    cat <<EOF
#!/bin/bash
set -Eeuo pipefail
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends make git
if [ "$perf" = 1 ]; then
    sysctl -w kernel.perf_event_paranoid=1
fi
useradd -m -u $RUNNER_UID -s /bin/bash -G docker runner
install -d -o runner -g runner /home/runner/actions-runner
cd /home/runner/actions-runner
curl -fsSL "https://github.com/actions/runner/releases/download/$RUNNER_VERSION/actions-runner-linux-x64-$version.tar.gz" | tar -xz
./bin/installdependencies.sh
chown -R runner:runner /home/runner/actions-runner
sudo -u runner -H ./run.sh --jitconfig '$jit'
EOF
}

runner_ids() {
    gh api --paginate "repos/$GITHUB_REPOSITORY/actions/runners" \
        --jq ".runners[] | select(.name == \"$1\") | .id"
}

delete_runner() {
    local id
    for id in $(runner_ids "$1"); do
        gh api -X DELETE "repos/$GITHUB_REPOSITORY/actions/runners/$id" >/dev/null || true
    done
}

delete_server() {
    if hcloud server describe "$1" >/dev/null 2>&1; then
        hcloud server delete "$1"
    fi
}

# Appends the started hours each candidate may live: <hours> as given,
# or what its share of MAX_COST affords at its price (at most 24),
# dropping the ones that cannot afford MIN_HOURS.
with_hours() {
    awk -v fixed="$1" -v budget="${MAX_COST:-}" -v min="${MIN_HOURS:-1}" -v servers="${SERVERS:-1}" '{
        if (budget == "") h = fixed
        else { h = int(budget / servers / $3 + 1e-9); if (h > 24) h = 24 }
        if (h >= min + 0) print $0, h
    }'
}

# Prints the least MAX_COST, in whole cents, that buys the cheapest
# candidate for MIN_HOURS, SERVERS times.
cost_needed() {
    awk -v min="${MIN_HOURS:-1}" -v servers="${SERVERS:-1}" '
        NR == 1 || $3 < hourly { hourly = $3 }
        END {
            cents = hourly * min * servers * 100
            whole = int(cents + 1e-6)
            if (cents - whole > 1e-6) whole++
            printf "%.2f\n", whole / 100
        }'
}

check_servers() {
    [[ ${SERVERS:-1} =~ ^[1-9]$ ]] || die "SERVERS must be a whole number from 1 to 9, not $SERVERS"
}

server_names() {
    local i
    if [ -z "${SERVERS:-}" ]; then
        echo "$1"
        return
    fi
    for ((i = 0; i < SERVERS; i++)); do
        echo "$1-$i"
    done
}

# Joins the candidates of one type at one price, which differ in their
# location only: "<type> <hourly> <vCPUs> <hours> <location>...", in the
# order of their first ones.
by_type() {
    awk '{
        key = $1 " " $3 " " $4 " " $5
        if (!(key in locations)) order[++n] = key
        locations[key] = locations[key] " " $2
    } END { for (i = 1; i <= n; i++) print order[i] locations[order[i]] }'
}

# State of up, global for its EXIT trap: the names of all its servers, a
# directory with a runner id and user data per name, the message of the
# project limit that stopped the last type, the locations of the servers
# and the seconds between the first and the last of them.
UP_NAMES=()
UP_DIR=""
UP_LIMIT=""
UP_LOCATIONS=()
UP_SPREAD=0

delete_all() {
    local name
    for name in "$@"; do
        delete_server "$name" || echo "could not delete server $name" >&2
        delete_runner "$name" || echo "could not delete runner $name" >&2
    done
}

abandon() {
    local status=$?
    trap '' INT TERM
    trap - EXIT
    set +e
    delete_all "${UP_NAMES[@]}"
    rm -rf "$UP_DIR"
    exit "$status"
}

register() {
    local name=$1 perf=$2 jit
    jit=$(gh api -X POST "repos/$GITHUB_REPOSITORY/actions/runners/generate-jitconfig" \
        -f name="$name" -F runner_group_id=1 -f 'labels[]=self-hosted' -f "labels[]=$name" \
        -f work_folder=_work) || return
    jq -r .runner.id <<<"$jit" >"$UP_DIR/$name.id" || return
    user_data "$(jq -r .encoded_jit_config <<<"$jit")" "$perf" >"$UP_DIR/$name"
}

# Creates every server of up as this type, or leaves none and fails, with
# UP_LIMIT set when a limit of the project was the reason.
create_servers() {
    local perf=$1 type=$2 hourly=$3 cores=$4 hours=$5
    shift 5
    local name location now first="" created=()
    UP_LIMIT=""
    UP_LOCATIONS=()
    for name in "${UP_NAMES[@]}"; do
        [ -f "$UP_DIR/$name" ] || register "$name" "$perf" || die "no runner config for $name"
        for location in "$@"; do
            now=$(date +%s)
            echo "creating $name: $type in $location, $hourly EUR/h net, $cores vCPUs, up to $hours h"
            if hcloud server create --name "$name" --type "$type" --image docker-ce \
                --location "$location" --ssh-key "$LABEL" --firewall "$LABEL" \
                --label "$LABEL=true" --label "run=${GITHUB_RUN_ID:-local}" \
                --label "deadline=$((now + hours * 3600 + 900))" \
                --user-data-from-file "$UP_DIR/$name" >/dev/null 2>"$UP_DIR/error"; then
                created+=("$name")
                UP_LOCATIONS+=("$location")
                UP_SPREAD=$((now - ${first:=$now}))
                continue 2
            fi
            cat "$UP_DIR/error" >&2
            delete_server "$name" || true
            UP_LIMIT=$(grep -m 1 resource_limit_exceeded "$UP_DIR/error" || true)
            [ -z "$UP_LIMIT" ] || break
        done
        if [ ${#created[@]} -gt 0 ]; then
            echo "$type gave ${#created[@]} of ${#UP_NAMES[@]} servers; deleting them"
            delete_all "${created[@]}"
            # The deleted servers may have used their runner configs, which
            # work once.
            rm -f "${created[@]/#/"$UP_DIR/"}"
        fi
        return 1
    done
}

cmd_up() {
    [ $# -ge 2 ] || die "up needs a name and a kind or type"
    local name=$1 kind=$2 hours="" perf=0 arg
    shift 2
    for arg in "$@"; do
        case $arg in
        --perf) perf=1 ;;
        *) hours=$arg ;;
        esac
    done
    check_servers
    if [ -n "${MAX_COST:-}" ]; then
        [[ $MAX_COST =~ ^[0-9]+(\.[0-9]+)?$ ]] || die "MAX_COST must be a number of EUR, not $MAX_COST"
        [[ ${MIN_HOURS:-1} =~ ^([1-9]|1[0-9]|2[0-4])$ ]] ||
            die "MIN_HOURS must be a whole number from 1 to 24, not $MIN_HOURS"
    else
        [ -z "${MIN_HOURS:-}" ] || die "MIN_HOURS needs MAX_COST"
        [[ $hours =~ ^[1-9][0-9]*$ ]] || die "hours must be a positive whole number, not ${hours:-none}"
    fi
    need_env HCLOUD_TOKEN GH_TOKEN GITHUB_REPOSITORY
    need hcloud gh jq

    local max list over needed shared="" what="a server" advice="raise the limit"
    if [ "${SERVERS:-1}" -gt 1 ]; then
        shared=" shared by $SERVERS servers"
        what="$SERVERS servers of one type"
        advice="use fewer servers or raise the limit"
    fi
    max=${MAX_PRICE:-$(default_max_price "$kind")}
    [[ $max =~ ^[0-9]+(\.[0-9]+)?$ ]] || die "MAX_PRICE must be a number of EUR per hour, not $max"
    list=$(candidates "$kind" "$max")
    over=$(candidates "$kind" "$max" over | awk '{ printf " %s/%s %s", $1, $2, $3 }')
    [ -n "$list" ] || die "no x86 server type of $kind orders at $max EUR/h net or less; over it:$over"
    needed=$(cost_needed <<<"$list")
    list=$(with_hours "$hours" <<<"$list")
    [ -n "$list" ] || die "no x86 server type of $kind at $max EUR/h net or less runs ${MIN_HOURS:-1} h for $MAX_COST EUR$shared; the cheapest needs MAX_COST $needed"
    echo "at most $max EUR/h net, best first, with the hours each may run:"
    echo "$list"
    ensure_resources

    mapfile -t UP_NAMES < <(server_names "$name")
    UP_DIR=$(mktemp -d)
    trap abandon EXIT
    trap 'exit 1' INT TERM

    local entries left entry type hourly cores locations round limited=" " limit=""
    mapfile -t entries < <(by_type <<<"$list")
    for round in 1 2 3 4 5; do
        left=()
        for entry in "${entries[@]}"; do
            read -r type hourly cores hours locations <<<"$entry"
            [[ $limited != *" $type "* ]] || continue
            # shellcheck disable=SC2086 # one argument per location
            if create_servers "$perf" "$type" "$hourly" "$cores" "$hours" $locations; then
                break 2
            fi
            if [ -n "$UP_LIMIT" ]; then
                limited+="$type "
                limit=${UP_LIMIT#hcloud: }
            else
                left+=("$entry")
            fi
        done
        [ ${#left[@]} -gt 0 ] ||
            die "the limits of the Hetzner project do not allow $what at $max EUR/h net or less: $limit; $advice (Hetzner console, Limits)"
        entries=("${left[@]}")
        [ "$round" -lt 5 ] ||
            die "$what at $max EUR/h net or less could not be created in 5 tries${limit:+; other types: $limit}; over it:$over"
        echo "$what at $max EUR/h net or less is not available; trying again in a minute"
        sleep 60
    done

    local waiting=("${UP_NAMES[@]}") offline status
    for _ in $(seq 60); do
        offline=()
        for name in "${waiting[@]}"; do
            status=$(gh api "repos/$GITHUB_REPOSITORY/actions/runners/$(<"$UP_DIR/$name.id")" --jq .status 2>/dev/null || true)
            if [ "$status" = online ]; then
                echo "runner $name online"
            else
                offline+=("$name")
            fi
        done
        waiting=("${offline[@]}")
        [ ${#waiting[@]} -gt 0 ] || break
        sleep 10
    done
    [ ${#waiting[@]} -eq 0 ] || die "not online within 10 minutes: runner ${waiting[*]}"

    output server-type "$type"
    output location "$(printf '%s\n' "${UP_LOCATIONS[@]}" | sort -u | paste -sd ,)"
    output price-hourly "$hourly"
    output hours "$hours"
    output job-minutes "$((hours * 60 - 10 - UP_SPREAD / 60))"
    trap - EXIT INT TERM
    rm -rf "$UP_DIR"
}

# Prints "<status> <conclusion or -> <url>" of the newest CI run of the
# commit, nothing when it has none.
ci_run() {
    gh run list -R "$GITHUB_REPOSITORY" --workflow CI --commit "$1" --limit 1 \
        --json status,conclusion,url \
        --jq '.[0] // empty | "\(.status) \(if (.conclusion // "") == "" then "-" else .conclusion end) \(.url)"'
}

cmd_ci_passed() {
    [ $# -ge 1 ] || die "ci-passed needs a commit"
    local sha=$1 minutes=${2:-45} poll=${POLL:-30} run status conclusion url deadline
    [[ $minutes =~ ^[0-9]+$ ]] || die "minutes must be a whole number, not $minutes"
    need_env GH_TOKEN GITHUB_REPOSITORY
    need gh
    deadline=$((SECONDS + minutes * 60))
    while :; do
        if run=$(ci_run "$sha"); then
            [ -n "$run" ] || die "no CI run on $sha: push it to master or run CI on it first"
            read -r status conclusion url <<<"$run"
            if [ "$status" = completed ]; then
                [ "$conclusion" = success ] || die "CI on $sha ended $conclusion: $url"
                echo "CI passed on $sha: $url"
                return 0
            fi
            echo "CI on $sha is $status: $url"
        else
            echo "could not read the CI runs of $sha; trying again"
        fi
        [ "$SECONDS" -lt "$deadline" ] || die "CI on $sha did not finish within $minutes minutes"
        sleep "$poll"
    done
}

# Hetzner bills each started hour, at least one.
billed() {
    awk -v seconds="$1" -v hourly="$2" 'BEGIN {
        h = int((seconds + 3599) / 3600); if (h < 1) h = 1
        printf "Server cost: %d h × %s EUR/h = %.4f EUR net\n", h, hourly, h * hourly
    }'
}

cmd_cost() {
    [ $# -eq 2 ] || die "cost needs the name and the hourly price"
    local name=$1 hourly=$2 created
    [[ $hourly =~ ^[0-9]+(\.[0-9]+)?$ ]] || die "the hourly price must be a number of EUR, not $hourly"
    need_env HCLOUD_TOKEN
    need hcloud jq
    created=$(hcloud server describe "$name" -o json 2>/dev/null | jq -r .created) ||
        die "no server $name"
    created=$(date -d "$created" +%s)
    billed "$(($(date +%s) - created))" "$hourly"
}

cmd_down() {
    [ $# -eq 1 ] || die "down needs the name"
    check_servers
    need_env HCLOUD_TOKEN GH_TOKEN GITHUB_REPOSITORY
    need hcloud gh
    local name failed=0
    for name in $(server_names "$1"); do
        delete_server "$name" || failed=1
        delete_runner "$name" || failed=1
    done
    [ "$failed" = 0 ] || die "could not delete everything of $1"
}

cmd_reap() {
    local dry=0
    [ "${1:-}" = --dry-run ] && dry=1
    need_env HCLOUD_TOKEN
    need hcloud jq
    local now name deadline
    now=$(date +%s)
    hcloud server list -l "$LABEL" -o json |
        jq -r '.[] | "\(.name) \(.labels.deadline // 0)"' |
        while read -r name deadline; do
            [[ $deadline =~ ^[0-9]+$ ]] || deadline=0
            if [ "$deadline" -lt "$now" ]; then
                if [ "$dry" = 1 ]; then
                    echo "would delete $name (deadline $deadline)"
                else
                    echo "deleting $name (deadline $deadline)"
                    hcloud server delete "$name"
                fi
            fi
        done
}

main() {
    [ $# -ge 1 ] || {
        usage
        exit 1
    }
    local command=$1
    shift
    case $command in
    install) cmd_install "$@" ;;
    ci-passed) cmd_ci_passed "$@" ;;
    types) cmd_types "$@" ;;
    up) cmd_up "$@" ;;
    cost) cmd_cost "$@" ;;
    down) cmd_down "$@" ;;
    reap) cmd_reap "$@" ;;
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
