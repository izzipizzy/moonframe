set -eo pipefail
test "$(wc -l < main.jsonl)" -eq 24
test "$(wc -l < pilot.jsonl)" -eq 4
python3 - <<'PY'
import json
for name in ("pilot","main"):
    for line in open(name+".jsonl"):
        r=json.loads(line)
        assert len(r["worker"])==2 and r["worker"][0]["parent"]==r["pid"]
        assert r["worker"][1]["result"]["count"]==16384
        assert r["frames"][-1][1:7]==[0,0,255,255,0,0]
    print(name,"complete")
PY
find toolbox -type f |LC_ALL=C sort|while read -r f; do shasum -a 256 "$f"; done | shasum -a 256 > toolbox.sha256
shasum -a 256 rune-*-parallel app/main.luau app/providers/searcher/* *.py *.sh *.m *.swift *.dylib gesture guest.txt toolbox.sha256 *.jsonl > guest.sha256
shasum -a 256 -c guest.sha256 | tail -6
COPYFILE_DISABLE=1 tar -czf results.tgz guest.sha256 guest.txt toolbox.sha256 *.jsonl
