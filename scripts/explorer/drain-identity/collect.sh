set -eo pipefail
test "$(wc -l < pilot.jsonl)" -eq 4
test "$(wc -l < first.jsonl)" -eq 8
test "$(wc -l < second.jsonl)" -eq 8
python3 - <<'PY'
import json,glob,collections
for p in sorted(glob.glob("*.jsonl")):
 for l in open(p):
    r=json.loads(l)
    print(p,r["block"],r["explicit"],r["service_ms"],r.get("failure"),len(r["receipts"]),len(r["worker"])-1,len(r["guards"]),len(r["moves"]) if "moves" in r else 0,collections.Counter(k for t,k in r["ran"]),collections.Counter(tuple(k) for t,n,k in r["guards"] if len(k)>1))
PY
find toolbox -type f |LC_ALL=C sort |xargs shasum -a 256 | shasum -a 256 > toolbox.sha256
shasum -a 256 rune-*-parallel app/main.luau app/providers/searcher/* *.py *.sh *.m *.swift *.dylib gesture guest.txt toolbox.sha256 *.jsonl > guest.sha256
shasum -a 256 -c guest.sha256 | tail -6
COPYFILE_DISABLE=1 tar -czf results.tgz guest.sha256 guest.txt toolbox.sha256 *.jsonl
