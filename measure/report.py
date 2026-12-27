import collections, json, os, sys
d = sys.argv[1]
runs = {f[:-5]: json.load(open(f"{d}/{f}")) for f in os.listdir(d) if f.endswith(".json")}
base = runs.get("now")
if not base:
    sys.exit("no result for the present setting")
print("| Setting | Whole, min | Without the first, min | Change | Verdicts | Differ from now |\n|---|---|---|---|---|---|")
for n in ["now", "jobs3", "jobs4", "nodebug", "wrapper", "now-again"]:
    if n not in runs:
        continue
    r = runs[n]
    names = base["verdicts"].keys() | r["verdicts"].keys()
    diff = [m for m in names if base["verdicts"].get(m) != r["verdicts"].get(m)]
    counts = ", ".join(f"{v} {k}" for k, v in sorted(collections.Counter(r["verdicts"].values()).items()))
    print(f"| {n} | {r['whole']/60:.1f} | {r['rest']/60:.1f} | {100*(r['rest']/base['rest']-1):+.1f} % | {counts} | {len(diff)} |")
    for m in sorted(diff):
        print(f"  - {n}: {m}: {base['verdicts'].get(m)} -> {r['verdicts'].get(m)}", file=sys.stderr)
