#!/usr/bin/env python3
"""The mutants of the functions changed since a revision, as a diff for
`cargo mutants --in-diff`, which alone takes only those on changed lines.

usage: ci/mutants-diff.py <rev> <all.json> <names.txt> <out.diff>

all.json is `cargo mutants --list --json` with the configuration of a run
(`ci/mutants-due.sh run-config`), names.txt is `cargo mutants --list` with
the committed one; what only the first has are the controls. The diff marks
every line of the chosen functions as new. Prints the crates it touches, one
per line, and the counts on stderr. Run it in the repository.
"""

import json
import re
import subprocess
import sys
from collections import Counter, defaultdict

MIN_CONTROLS = 10
HUNK = re.compile(rb"@@ -\d+(?:,(\d+))? \+(\d+)(?:,(\d+))? @@")


def git(*args):
    return subprocess.run(["git", *args], check=True, stdout=subprocess.PIPE).stdout


def changed_hunks(rev):
    """(first new line, count) per hunk by path; a count of 0 is a deletion
    after that line. Compares the working tree, which is what is mutated."""
    out = git(
        "-c", "core.quotePath=false",
        "diff", "--no-ext-diff", "--no-textconv", "--no-color", "--text", "-M",
        "--unified=0", "--inter-hunk-context=0",
        "--src-prefix=a/", "--dst-prefix=b/", rev, "--", "crates",
    )
    hunks = defaultdict(list)
    path = None
    body = 0
    for line in out.split(b"\n"):
        if body and line[:1] in (b"+", b"-"):
            body -= 1
        elif line.startswith(b"+++ "):
            name = line[4:].rstrip(b"\t").decode(errors="surrogateescape")
            path = name.removeprefix("b/")
        elif match := HUNK.match(line):
            old, start, new = match.groups()
            new = int(new or 1)
            body = int(old or 1) + new
            hunks[path].append((int(start), new))
    untracked = git("ls-files", "-z", "--others", "--exclude-standard", "--", "crates")
    for name in untracked.split(b"\0"):
        if name:
            hunks[name.decode(errors="surrogateescape")].append((1, sys.maxsize))
    return hunks


def lines_of(span):
    return span["start"]["line"], span["end"]["line"]


def touches(hunk, unit):
    start, count = hunk
    first, last = unit
    if count == 0:
        return first <= start < last
    return start <= last and first < start + count


def add_controls(units, chosen, crates):
    """Adds the cheapest functions with controls, to the crate with the
    fewest of them first: a crate's controls speak for its own tests."""
    have = Counter()
    for key in chosen:
        have[crates[key]] += units[key][1]
    changed = {crates[key] for key in chosen}
    waiting = sorted(
        (key for key, (_, controls) in units.items() if controls and key not in chosen),
        key=lambda key: ((units[key][0] - units[key][1]) / units[key][1], key),
    )
    added = []
    while sum(have.values()) < MIN_CONTROLS and waiting:
        key = min(waiting, key=lambda key: (crates[key] not in changed, have[crates[key]]))
        waiting.remove(key)
        added.append(key)
        have[crates[key]] += units[key][1]
    return added


def merged(ranges):
    out = []
    for first, last in sorted(ranges):
        if out and first <= out[-1][1] + 1:
            out[-1][1] = max(out[-1][1], last)
        else:
            out.append([first, last])
    return out


def diff_of(path, ranges):
    with open(path, encoding="utf-8", newline="") as file:
        text = file.read()
    lines = text.split("\n")
    if lines[-1] == "":
        lines.pop()
    out = [f"--- a/{path}", f"+++ b/{path}"]
    before = 0
    for first, last in merged(ranges):
        count = last - first + 1
        out.append(f"@@ -{first - 1 - before},0 +{first},{count} @@")
        out += ["+" + line for line in lines[first - 1 : last]]
        before += count
        if last == len(lines) and not text.endswith("\n"):
            out.append("\\ No newline at end of file")
    return "\n".join(out) + "\n"


def main():
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    rev, all_json, names_txt, out_diff = sys.argv[1:]
    with open(all_json, encoding="utf-8") as file:
        mutants = json.load(file)
    with open(names_txt, encoding="utf-8") as file:
        counted = set(file.read().splitlines())

    hunks = changed_hunks(rev)
    units = defaultdict(lambda: [0, 0])
    crates = {}
    for mutant in mutants:
        # Outside functions, as in a constant, the mutant stands for itself.
        unit = mutant["function"] or mutant
        key = (mutant["file"], *lines_of(unit["span"]))
        units[key][0] += 1
        units[key][1] += mutant["name"] not in counted
        crates[key] = mutant["package"]

    chosen = [
        key for key in units if any(touches(hunk, key[1:]) for hunk in hunks.get(key[0], ()))
    ]
    added = add_controls(units, chosen, crates) if chosen else []

    by_path = defaultdict(list)
    for path, first, last in chosen + added:
        by_path[path].append((first, last))
    with open(out_diff, "w", encoding="utf-8", newline="") as file:
        for path in sorted(by_path):
            file.write(diff_of(path, by_path[path]))

    taken = sum(units[key][0] for key in chosen)
    extra = sum(units[key][0] for key in added)
    controls = sum(units[key][1] for key in chosen + added)
    print(
        f"changed since {rev}: {taken} mutants in {len(chosen)} functions and constants; "
        f"{extra} more in {len(added)} functions added for controls; {controls} controls",
        file=sys.stderr,
    )
    print("\n".join(sorted({crates[key] for key in chosen + added})), end="\n" if chosen else "")


if __name__ == "__main__":
    main()
