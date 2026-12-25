#!/usr/bin/env python3
"""Turns a run's results into evidence files, on the host.

usage: evidence.py <group> <script> <slug>...
Name only slugs whose run and screenshots you have looked at.
Set COMMIT when the bundle was built from an earlier commit than the current one.
"""
import json, os, subprocess, sys

root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../..")
group, script, *slugs = sys.argv[1:]
with open(f"{root}/verification/runs/results-{group}.json") as file:
    results = json.load(file)
commit = subprocess.run(["git", "-C", root, "rev-parse", "--short", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
commit = os.environ.get("COMMIT", commit)
os.makedirs(f"{root}/verification/evidence", exist_ok=True)
for slug in slugs:
    result = results[slug]
    if not result["passed"]:
        sys.exit(f"{slug} did not pass: {result['failed']}")
    record = {
        "commit": commit, "macos": "27.3 (26C62)", "env": "vm", "steps": result["steps"],
        "observed": "; ".join(result["observed"]), "artifacts": [script]}
    with open(f"{root}/verification/evidence/{slug}.json", "w") as file:
        json.dump(record, file, indent=2, ensure_ascii=False)
        file.write("\n")
    print("evidence", slug)
