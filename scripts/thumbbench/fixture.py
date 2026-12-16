#!/usr/bin/env python3
"""Generate a seeded, redistributable JPEG fixture for `just thumbbench`.

No personal files and no network. Distinct base images are synthesised from a
seed (gradients, bars, noise, varied dimensions), encoded to JPEG with macOS
`sips` (or ImageMagick `convert`), then replicated under unique names. The
manifest records every file's sha256, dimensions and the generator seed, so a
run can be reproduced and the manifest hash published.

    python3 scripts/thumbbench/fixture.py --out target/thumbbench/fixture --count 2000
"""
import argparse, hashlib, json, os, random, shutil, struct, subprocess, sys, tempfile, zlib

SIZES = [(4032, 3024), (3024, 4032), (1920, 1080), (2560, 1707), (6000, 4000)]


def png(w, h, rng):
    """A small-seeded procedural PNG (pure stdlib), rendered at reduced size then scaled by sips."""
    base = [rng.randrange(256) for _ in range(3)]
    kx, ky = rng.randrange(1, 9), rng.randrange(1, 9)
    rows = []
    for y in range(h):
        row = bytearray([0])
        for x in range(w):
            for c in range(3):
                v = base[c] + (x * kx * (c + 1) + y * ky * (3 - c)) // 3
                if (x // 16 + y // 16) % 2:
                    v += 40
                row.append((v + rng.randrange(24)) & 255)
        rows.append(bytes(row))
    raw = zlib.compress(b"".join(rows), 6)
    def chunk(t, d):
        c = struct.pack(">I", len(d)) + t + d
        return c + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", raw) + chunk(b"IEND", b""))


def encode(src, dst, w, h):
    if shutil.which("sips"):
        cmd = ["sips", "-s", "format", "jpeg", "-s", "formatOptions", "85", "-z", str(h), str(w), src, "--out", dst]
    elif shutil.which("convert"):
        cmd = ["convert", src, "-resize", f"{w}x{h}!", "-quality", "85", dst]
    else:
        sys.exit("need sips or ImageMagick convert to encode JPEG")
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="target/thumbbench/fixture")
    ap.add_argument("--count", type=int, default=2000)
    ap.add_argument("--bases", type=int, default=40, help="distinct encoded images; the rest are copies under new names")
    ap.add_argument("--seed", type=int, default=1)
    a = ap.parse_args()
    rng = random.Random(a.seed)
    os.makedirs(a.out, exist_ok=True)
    bases = []
    with tempfile.TemporaryDirectory() as tmp:
        for i in range(a.bases):
            w, h = SIZES[i % len(SIZES)]
            src = os.path.join(tmp, f"b{i}.png")
            with open(src, "wb") as f:
                f.write(png(160, 120, rng))  # small source, scaled up so the JPEG is full size
            dst = os.path.join(tmp, f"b{i}.jpg")
            encode(src, dst, w, h)
            bases.append((dst, w, h))
        entries = []
        for n in range(a.count):
            src, w, h = bases[n % len(bases)]
            name = f"IMG_{n:06d}.jpg"
            shutil.copyfile(src, os.path.join(a.out, name))
            entries.append({"name": name, "w": w, "h": h, "codec": "jpeg", "orientation": 1,
                            "sha256": hashlib.sha256(open(src, "rb").read()).hexdigest()})
    manifest = {"seed": a.seed, "count": a.count, "bases": a.bases, "files": entries}
    body = json.dumps(manifest, sort_keys=True, indent=1)
    with open(os.path.join(a.out, "manifest.json"), "w") as f:
        f.write(body)
    print(f"{a.count} files in {a.out}; manifest sha256 {hashlib.sha256(body.encode()).hexdigest()}")


if __name__ == "__main__":
    main()
