# Native palette tests use the submitted programs

**All four SHA-256 hashes match.** [Trial](../crates/moonframe/src/e2e/palette_sources.rs#L8)
builds the shared starter from the embedded base and action patch, then
uses the exact edits from the [ordinary](../scripts/explorer/raw/authoring/palette-ordinary-attempt-v1.json)
and [declarative](../scripts/explorer/raw/authoring/palette-declarative-attempt-v1.json)
records. No app source, process or file read is needed to construct the
strings at test time. The patch reader handles only the frozen zero-context
fixture. [Full hashes](../scripts/explorer/raw/live/pick-7-sources.json)
cover both starters, submissions, decoded unified diffs and controls.

| Arm | Starter bytes | Submission bytes | Comparison with [control](../scripts/explorer/raw/live/seven-7-controls.json) |
| --- | ---: | ---: | --- |
| Ordinary | 19,100 | 19,259 | 13 bytes larger. The author used interpolation and tested disabled in the condition. |
| Declarative | 19,347 | 19,359 | Byte-identical. Both changed the prefix and keepDetail. |

The [session log](../scripts/explorer/raw/authoring/palette-sessions-v1.json)
records one submission per arm, zero feedback rounds and no second attempts.
Both had prepared directories, instruction-only isolation and a four-minute
budget. The declarative starter already included the requested options at
a cost of 247 extra bytes. Matching that control establishes source identity.
These two observations cannot rank author speed or measure corrections,
tokens, human review or discovery from a live pick. Keep Luau.

Both reconstructed pairs also passed the existing [headless checker](../crates/moonframe-docs/examples/palette_authoring.rs#L234)
in four looks each. This used the local debug executable, SHA-256
`8b220bd4b3a5a80e8002c0e4b6a59ce5608075e1d4e8d334bf94e3993870620a`.
It does not verify native focus, approval or presentation. For the native
sequence, distinguish two reasons B is current. After the swap the cursor
follows B by ID despite the old stored index 2. Editing “run” to “ru”
resets to the first match, now B at index 1. B remains disabled and
unselected. Down should move to A. The earlier headless checker moves to
A **before** undo, so it cannot prove the new native sequence.

## Reproduce the byte check

Run from the repository root with Python 3.10+, rustc and patch. Building
the standalone module avoids both host builds. The reference generator
uses system patch for the starter. Compare lengths, hashes and regenerated
unified diffs, then apply each author's diff independently with zero fuzz.

```sh
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
python3 - <<'PY'
from pathlib import Path
from hashlib import sha256
import json, runpy, subprocess, tempfile

root = Path("scripts/explorer")
trial = runpy.run_path(str(root / "authoring/palette/trial.py"))
controls = json.loads((root / "raw/live/seven-7-controls.json").read_bytes())
evidence = json.loads((root / "raw/live/pick-7-sources.json").read_bytes())
module = Path("crates/moonframe/src/e2e/palette_sources.rs").resolve()
driver = f'#[path = "{module}"] mod sources;\n' + """
fn main() -> std::io::Result<()> {
    for t in [sources::Trial::ordinary(), sources::Trial::declarative()] {
        std::fs::write(format!("{}.before", t.arm), t.starter)?;
        std::fs::write(format!("{}.after", t.arm), t.candidate)?;
    }
    Ok(())
}
"""
with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp)
    subprocess.run(["rustc", "--edition=2024", "-Dwarnings", "-", "-o", path/"trial"],
                   input=driver.encode(), check=True)
    subprocess.run([path/"trial"], cwd=path, check=True)
    for arm, starter in trial["starters"]().items():
        record = json.loads((root/f"raw/authoring/palette-{arm}-attempt-v1.json").read_bytes())
        before, after = path/f"{arm}.before", path/f"{arm}.after"
        assert before.read_bytes() == starter.encode()
        assert trial["describe"](starter, after.read_bytes().decode()).items() <= record.items()
        patch = record["diff"].encode()
        assert sha256(patch).hexdigest() == evidence[arm]["diff_sha256"]
        (path/"copy").write_bytes(before.read_bytes())
        subprocess.run(["patch", "-s", "-F", "0", "copy"], cwd=path, input=patch, check=True)
        assert (path/"copy").read_bytes() == after.read_bytes()
        control = trial["solution"](arm, starter).encode()
        assert sha256(control).hexdigest() == controls["arms"][arm]["submission_sha256"]
        assert (control == after.read_bytes()) == evidence[arm]["same_as_control"]
        print(arm, "verified", record["starter_sha256"], record["submission_sha256"])
PY
```
