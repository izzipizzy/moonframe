set -eo pipefail
test "$(wc -l < main.jsonl)" -eq 24
test "$(wc -l < pilot.jsonl)" -eq 2
test "$(wc -l < pilot2.jsonl)" -eq 4
python3 - <<'PY'
import json
for name in ("pilot2","main"):
    for line in open(name+".jsonl"):
        r=json.loads(line)
        print(name,r["block"],r["arm"],len(r["posts"]),len(r["receipts"]),
              len(r["worker"])-1,r["frames"][-1][1:7])
PY
find toolbox -type f |LC_ALL=C sort |xargs shasum -a 256 | shasum -a 256 > toolbox.sha256
shasum -a 256 rune-*-parallel app/main.luau app/providers/searcher/* *.py *.sh *.m *.swift *.dylib gesture initial-gesture pilot.sha256 guest.txt toolbox.sha256 *.jsonl > guest.sha256
shasum -a 256 -c guest.sha256 | tail -6
COPYFILE_DISABLE=1 tar -czf results.tgz pilot.sha256 guest.sha256 guest.txt toolbox.sha256 *.jsonl
