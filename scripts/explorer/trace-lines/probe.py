"""Stress the benchmark's actual C and Rust writers on one shared regular file."""
import csv
import gzip
import hashlib
from io import StringIO
from pathlib import Path
import re
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parents[1]
RAW = HERE / "raw/trace-lines"
COUNT = 4096
ORDER = ("original", "buffered", "buffered", "original") * 2


def sources():
    # Substitute a counter for the private runtime's guard expression.
    diff = (HERE / "raw/trace-lines/candidate.patch").read_text().splitlines()
    original, = [s[1:].strip() for s in diff if s.startswith("-") and 'eprintln!("drain {} guard' in s]
    statement = original.split("self.queue.len()", 1)[0] + "i);"
    buffered = statement.replace('eprintln!("drain {} guard {}",', 'let line = format!("drain {} guard {}\\n",')
    buffered += " std::io::Write::write_all(&mut std::io::stderr().lock(), line.as_bytes())?;"
    rust = """
fn main() -> std::io::Result<()> {
    let buffered = std::env::args().nth(1).as_deref() == Some("buffered");
    println!("ready");
    std::io::stdin().read_line(&mut String::new())?;
    for i in 1..=COUNT {
        if buffered { BUFFERED } else { ORIGINAL }
    }
    Ok(())
}
"""
    source = (HERE / "frame-submit/Submit.m").read_text()
    logger = source[source.index("static void logTime"):source.index("static int number")]
    c = '#include <stdio.h>\n#include <unistd.h>\n' + logger + """
int main(void) {
    puts("ready"); fflush(stdout);
    if (getchar() == EOF) return 1;
    for (int i = 1; i <= COUNT; i++) logTime("complete", i, i, 4, 12288);
    return 0;
}
"""
    return (rust.replace("COUNT", str(COUNT)).replace("BUFFERED", buffered)
            .replace("ORIGINAL", statement), c.replace("COUNT", str(COUNT)))


def capture():
    if (RAW/"samples.csv").exists():
        raise ValueError("use a new output directory")
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)
        rust, c = sources()
        for name, cmd, source in (("drain", ["rustc", "-O", "-"], rust),
                                  ("submit", ["clang", "-O2", "-x", "c", "-"], c)):
            subprocess.run(cmd + ["-o", root/name], input=source.encode(), check=True, timeout=30)
        for i, arm in enumerate(ORDER):
            with tempfile.TemporaryFile() as file:
                options = dict(stdout=subprocess.PIPE, stdin=subprocess.PIPE, stderr=file)
                with (subprocess.Popen([root/"drain", arm], **options) as drain,
                      subprocess.Popen([root/"submit"], **options) as submit):
                    processes = (drain, submit) if i % 2 else (submit, drain)
                    for p in processes:
                        if p.stdout.readline() != b"ready\n":
                            raise ValueError("writer not ready")
                    for p in processes:
                        p.stdin.write(b"\n")
                        p.stdin.flush()
                    for p in processes:
                        if p.wait(timeout=10):
                            raise ValueError("writer failed")
                file.seek(0)
                with (RAW/f"{i}.log.gz").open("xb") as out:
                    out.write(gzip.compress(file.read(), mtime=0))


def replay():
    output = StringIO()
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(["trial", "arm", "first_released", "per_writer", "rust_missing", "c_missing", "mixed_lines"])
    for i, arm in enumerate(ORDER):
        raw = gzip.decompress((RAW/f"{i}.log.gz").read_bytes())
        # Match the guest parser, which searches the whole stream even if a line is split.
        guards = list(map(int, re.findall(rb"drain \d+ guard (\d+)", raw)))
        submits = list(map(int, re.findall(rb"submit complete (\d+) \d+ 4 12288", raw)))
        mixed = sum(b"submit" in line and b"drain" in line for line in raw.splitlines())
        if raw.count(b"\n") != COUNT*2 or submits != list(range(1, COUNT+1)):
            raise ValueError("incomplete stress input")
        if arm == "buffered" and (guards != submits or mixed):
            raise ValueError("buffered records split")
        writer.writerow([i, arm, "rust" if i % 2 else "c", COUNT, COUNT-len(guards), COUNT-len(submits), mixed])
    return output.getvalue()


if __name__ == "__main__":
    if [hashlib.sha256(s.encode()).hexdigest() for s in sources()] != [
        "86dcc89ef64f2df132f8ec9696bfac3078379b4bb0b5335cd14c4ea9fe171d9b",
        "e041fc435a24fefb5eed0550c43e9a0ffe9fa73613135b284b51d4b44c31fa1f",
    ]:
        raise ValueError("writer source changed")
    if len(sys.argv) == 2:
        RAW = Path(sys.argv[1])
        capture()
        (RAW / "samples.csv").write_text(replay())
    if (RAW / "samples.csv").read_text() != replay():
        raise ValueError("stress results differ")
    print(replay(), end="")
