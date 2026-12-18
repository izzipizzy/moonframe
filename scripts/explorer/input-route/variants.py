"""Derive the unsuccessful pilot inputs without carrying copies of the whole probe."""
from pathlib import Path


def variants():
    here = Path(__file__).resolve().parent
    match = (here / "Match.m").read_text()
    pilot = (match.replace("enabled;\n\nstatic BOOL fromHost",
                           "enabled;\nstatic const void *image;\nstatic BOOL fromHost")
                  .replace('strstr(info.dli_fname, "-parallel")', "info.dli_fbase == image")
                  .replace("\n\n    enabled = YES;", "\n    image = _dyld_get_image_header(0);\n    enabled = YES;"))
    return {"Pilot.m": pilot,
            "Typed.m": pilot.replace("__DATA,__interpose", "__DATA,__interpose,interposing"),
            "Rename.m": pilot.replace("__DATA,__interpose", "__DATA,__test"),
            "pilot.py": (here / "match.py").read_text(),
            "route.py": (here / "match.py").read_text().replace("rune-skip", "rune-hold")
                                                     .replace("rune-fallback", "gpui-hold")}


if __name__ == "__main__":
    for path, content in variants().items():
        with Path(path).open("x") as output:
            output.write(content)
