"""Insert the two archived reader bodies, changing only their function names."""
import argparse
import gzip
import json
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from stage import ROOT, HERE, SRC, FIELDS

LIB = SRC + "lib.rs"
MODULE = SRC + "module.rs"
MAIN = SRC + "bin/reader_pairs.rs"
FIXTURE = "scripts/explorer/reader-hosts/main.luau"
ASSETS = [FIXTURE, "app/style.luau"] + [
    "app/components/" + k + ".luau" for k in ("avatar", "count-bubble", "conversation-list")]
INPUTS = ["Cargo.lock", "Cargo.toml", "crates/moonframe-core/Cargo.toml", LIB, MODULE,
          SRC + "node/read.rs", SRC + "vm.rs", SRC + "component.rs", *ASSETS]
SWITCH = """    pub(crate) fn choose_reader(prior: bool) {
        PRIOR.set(prior);
    }

    fn table(table: &Table, cx: &Cx<'p>, keys: &[&[&'static str]]) -> Result<Self, Error> {
        if PRIOR.get() {
            Self::prior(table, cx, keys)
        } else {
            Self::current(table, cx, keys)
        }
    }

"""


def body(text):
    return text[text.index("    fn table("):text.index("    /// Where the element was built")]


def changes(inputs):
    old, new = (inputs[arm + "/" + FIELDS] for arm in ("baseline", "candidate"))
    assert old.split("    fn table(")[0] == new.split("    fn table(")[0]
    after = "    /// Where the element was built"
    assert old.split(after)[1].split("#[cfg(test)]")[0] == new.split(after)[1].split("#[cfg(test)]")[0]
    fields = new.replace(body(new), SWITCH + body(old).replace("fn table(", "fn prior(", 1)
                         + body(new).replace("fn table(", "fn current(", 1))
    fields += "\nthread_local! { static PRIOR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }\n"
    return {
        FIELDS: fields,
        MODULE: inputs[MODULE] + "\n" + inputs["paired.rs"],
        LIB: inputs[LIB] + """
pub fn paired_main() -> Result<(), Box<dyn std::error::Error>> {
    module::reader_paired()
}
""",
        MAIN: """fn main() -> Result<(), Box<dyn std::error::Error>> {
    moonframe_core::paired_main()
}
""",
        **{"fixture/" + Path(k).name: inputs[k] for k in ASSETS},
    }


def inputs():
    files = {k: (ROOT / k).read_text() for k in INPUTS}
    files["paired.rs"] = (HERE / "paired.rs").read_text()
    previous = json.loads(gzip.decompress((HERE.parent / "raw/reader-hosts/sources.json.gz").read_bytes()))
    for arm in ("baseline", "candidate"):
        k = arm + "/" + FIELDS
        files[k] = previous[k]
    assert files["candidate/" + FIELDS] == (ROOT / FIELDS).read_text()
    for src in ASSETS:
        before = src if src != FIXTURE else "app/mods/inbox/main.luau"
        assert files[src] == previous["payload/" + before]
    return files


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("project", type=Path)
    args = parser.parse_args()
    root = args.project.resolve()
    if not __debug__ or root.is_relative_to(ROOT) or not (root / LIB).exists():
        raise SystemExit("use staged scratch workspace")
    for key, text in changes(inputs()).items():
        path = root / key
        assert path.resolve().is_relative_to(root)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    print("reader bodies and fixture verified against reader-hosts")
