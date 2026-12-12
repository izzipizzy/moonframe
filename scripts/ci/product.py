"""One checkout, independent product workspaces and release binaries."""
import argparse
import json
import os
import platform
import subprocess
import sys

from plan import MAC, PRODUCTS, ROOT, TYPED


def run(*args):
    subprocess.run(args, cwd=directory, check=True)


def package():
    if app == "moonmail":
        run("just", "bundle")
        (directory / "dist").mkdir(exist_ok=True)
        run("ditto", "-c", "-k", "--keepParent", "target/bundle/Moonmail.app", "dist/Moonmail-macos-arm64.zip")
        return
    binary = "msgvault-moonframe" if app == "msgvault" else app
    if sys.platform == "darwin":
        targets = ["aarch64-apple-darwin", "x86_64-apple-darwin"]
        run("rustup", "target", "add", *targets)
        for target in targets:
            run("cargo", "build", "--release", "--locked", "--target", target)
        run("bash", "scripts/release/package-macos.sh", "dist",
            *(f"target/{t}/release/{binary}" for t in targets))
    else:
        win = sys.platform == "win32"
        arch = "aarch64" if platform.machine() in ("arm64", "aarch64") else "x86_64"
        target = f"{arch}-" + ("pc-windows-msvc" if win else "unknown-linux-gnu")
        run("cargo", "build", "--release", "--locked", "--target", target)
        run("bash", "scripts/release/package-archive.sh", target,
            f"target/{target}/release/{binary}" + (".exe" if win else ""), "dist")


def execute():
    if task == "matrix":
        rows = [{"app": app, "runner": runner, "task": args.mode}
                for runner in runners if args.runner in ("all", runner)]
        if not rows:
            parser.error("unsupported platform for this product")
        print(json.dumps(rows))
    elif task == "build":
        run("cargo", "build", "--release", "--locked")
    elif task == "package":
        package()
    elif task in ("test", "ui"):
        if sys.platform == "darwin":
            if app in TYPED:
                run("just", "types")
            if task == "test":
                run("just", "format-check")
        if task == "test":
            run("cargo", "clippy", "--locked", "--workspace", "--all-targets", "--", "-D", "warnings")
            run("cargo", "test", "--locked", "--workspace")
            if app == "moonmux" and sys.platform in ("darwin", "linux"):
                run("just", "features")
            if app == "moonbase":
                run("cargo", "clippy", "--locked", "-p", "moonbase", "--no-default-features",
                    "--all-targets", "--", "-D", "warnings")
                run("cargo", "test", "--locked", "-p", "moonbase", "--no-default-features")
            if app == "moonmail":
                run("cargo", "clippy", "--locked", "-p", "moonmail-app", "--all-targets",
                    "--features", "read-only", "--", "-D", "warnings")
                run("cargo", "test", "--locked", "-p", "moonmail-network", "-p",
                    "moonmail-calendar", "--lib", "--features", "read-only")
            run("just", "check")
        else:
            # The headless checks share a target directory in CI. Skip the
            # individual workspaces' interactive graphics optimizations.
            if app == "msgvault":
                os.environ["MSGVAULT_DEMO"] = "1"
            run("cargo", "--config", 'profile.dev.package."*".opt-level=0',
                "run", "--locked", "--", "--check", "--no-user")
    else:
        run("just", task, *args.extra)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", choices=sorted(PRODUCTS))
    parser.add_argument("task", nargs="?", default="run")
    parser.add_argument("--runner", default="all")
    parser.add_argument("--mode", choices=["build", "test", "package"], default="build")
    parser.add_argument("extra", nargs="*")
    args = parser.parse_args()
    app, task = args.app, args.task
    directory = ROOT / "apps" / app
    runners = PRODUCTS[app]
    if app == "moonmail" and args.mode == "package":
        runners = (MAC,)
    try:
        execute()
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode)
