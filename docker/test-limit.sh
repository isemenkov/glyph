#!/usr/bin/env bash
# Cargo's target runner for test binaries in mutation runs, set by
# docker/mutants.sh. GLYPH_TEST_DATA=<bytes> runs the test under that
# RLIMIT_DATA and lets it write only to /dev/null and its own empty TMPDIR
# under GLYPH_TEST_TMP, so it cannot change the tree the next mutants are
# tested in; GLYPH_TEST_DATA=measure:<file> runs it without limits and
# appends its peak RSS in KiB and its command line to file.
set -euo pipefail

limit=${GLYPH_TEST_DATA:?GLYPH_TEST_DATA is not set}
case "$limit" in
    measure:*)
        exec python3 -c '
import os, signal, sys
log, argv = sys.argv[1], sys.argv[2:]
pid = os.fork()
if pid == 0:
    signal.signal(signal.SIGPIPE, signal.SIG_DFL)
    os.execvp(argv[0], argv)
_, status, usage = os.wait4(pid, 0)
with open(log, "a") as f:
    f.write(" ".join([str(usage.ru_maxrss)] + argv) + "\n")
if os.WIFSIGNALED(status):
    signal.signal(os.WTERMSIG(status), signal.SIG_DFL)
    os.kill(os.getpid(), os.WTERMSIG(status))
sys.exit(os.waitstatus_to_exitcode(status))
' "${limit#measure:}" "$@"
        ;;
    '' | *[!0-9]*)
        echo "GLYPH_TEST_DATA must be a number of bytes or measure:<file>, not $limit" >&2
        exit 2
        ;;
esac

# One directory per crate, worker and nextest slot, emptied here and not
# after the test, which may be killed.
base=${GLYPH_TEST_TMP:?GLYPH_TEST_TMP is not set}
own=$base/${PWD//\//_}-${NEXTEST_TEST_GLOBAL_SLOT:-list}
shopt -s nullglob dotglob
left=("$own"/*)
if [ ${#left[@]} -gt 0 ]; then
    rm -rf "$own" 2>/dev/null || own=$(mktemp -d "$base/XXXXXX")
fi
[ -d "$own" ] || mkdir -p "$own"
export TMPDIR=$own

# The kernel refuses directory rights on a file such as /dev/null.
file=write-file,truncate
dir=$file,remove-dir,remove-file,make-char,make-dir,make-reg,make-sock,make-fifo,make-block,make-sym,refer
isolate=(setpriv --landlock-access "fs:$dir"
    --landlock-rule "path-beneath:$dir:$own" --landlock-rule "path-beneath:$file:/dev/null")

if command -v prlimit >/dev/null; then
    exec prlimit --data="$limit" -- "${isolate[@]}" -- "$@"
fi
# ulimit -d takes KiB.
ulimit -d $((limit / 1024))
exec "${isolate[@]}" -- "$@"
