"""Compare selection against the latest merged PRs, using historical CI job durations."""
import argparse
from collections import Counter
from datetime import datetime
import json
from pathlib import Path
import subprocess

from plan import plan


def history():
    return json.loads(subprocess.check_output([
        "gh", "pr", "list", "--state", "merged", "--limit", "100",
        "--json", "number,files,changedFiles,statusCheckRollup",
    ]))


def replay(prs):
    # Durations of jobs that would no longer be requested. New jobs have
    # no historical timings, so this is not a net savings estimate.
    prefixes = {
        "Lint and test (": "build",
        "Capability builds (": "features",
        "Rune build (": "rune",
        "Format, Luau types": "lint",
        "WASM guide": "guide",
        "Workflow security": "workflows",
    }
    elapsed = Counter()
    skipped = Counter()
    total = measured = smoke = matrices = 0
    for pr in prs:
        files = pr["files"]
        incomplete = len(files) != pr["changedFiles"] or any(f["changeType"] == "RENAMED" for f in files)
        jobs = plan(None if incomplete else [f["path"] for f in files])
        smoke += bool(jobs["smoke"])
        matrices += len(jobs["products"])
        removed = set()
        observed = False
        for job in pr["statusCheckRollup"]:
            if job.get("workflowName") != "CI" or job.get("conclusion") != "SUCCESS":
                continue
            key = next((v for k, v in prefixes.items() if job["name"].startswith(k)), None)
            if not key:
                continue
            observed = True
            seconds = (datetime.fromisoformat(job["completedAt"]) -
                       datetime.fromisoformat(job["startedAt"])).total_seconds()
            total += seconds
            if not jobs[key]:
                removed.add(key)
                elapsed[key] += seconds
                skipped[key] += 1
        measured += observed
        if removed:
            print(f"#{pr['number']} would skip", ", ".join(sorted(removed)))
    print(f"{len(prs)} PRs, {measured} with matching successful jobs, {total/60:.1f} runner-minutes")
    for key in sorted(skipped):
        print(f"{key}: {skipped[key]} jobs, {elapsed[key]/60:.1f} runner-minutes")
    print(f"Product work selected: {smoke} grouped headless jobs and {matrices} test or package jobs")
    print(f"Removed {skipped.total()} historical jobs ({elapsed.total()/60:.1f} minutes) before new checks")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("snapshot", type=Path, nargs="?")
    args = parser.parse_args()
    replay(json.loads(args.snapshot.read_text()) if args.snapshot else history())
