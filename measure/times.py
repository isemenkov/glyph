import json, os, sys
from datetime import datetime
d, name, skip = sys.argv[1], sys.argv[2], int(sys.argv[3])
o = json.load(open(f"{d}/outcomes.json"))
start = datetime.fromisoformat(json.load(open(f"{d}/lock.json"))["start_time"].replace("Z", "+00:00")).timestamp()
rows = []
for x in o["outcomes"]:
    if x["scenario"] == "Baseline":
        continue
    rows.append((x["scenario"]["Mutant"]["name"], x["summary"], os.stat(f"{d}/{x['log_path']}").st_mtime,
                 {p["phase"]: p["duration"] for p in x["phase_results"]}))
order = {m["name"]: i for i, m in enumerate(json.load(open(f"{d}/mutants.json")))}
rows.sort(key=lambda r: order[r[0]])
end = max(r[2] for r in rows)
warm = max([r[2] for r in rows[:skip]], default=start)
phases = {}
for r in rows[skip:]:
    for k, v in r[3].items():
        phases[k] = phases.get(k, 0) + v
print(json.dumps({"name": name, "whole": end - start, "rest": end - warm, "phases": phases,
                  "verdicts": {r[0]: r[1] for r in rows}}))
