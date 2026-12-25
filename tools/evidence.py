#!/usr/bin/env python3
"""Turns the passes in verification/runs/results into verification/evidence/<slug>.json.

    tools/evidence.py <commit> <slug...>

The commit is the one the tested bundle was built from. Name only slugs whose run you watched.
"""
import json, pathlib, sys

root = pathlib.Path(__file__).resolve().parent.parent / "verification"
commit, slugs = sys.argv[1], sys.argv[2:]
for slug in slugs:
    result = json.loads((root / "runs/results" / f"{slug}.json").read_text())
    if not result["pass"]:
        sys.exit(f"{slug} did not pass")
    evidence = {
        "commit": commit,
        "macos": result["macos"],
        "env": "vm",
        "steps": result["steps"],
        "observed": result["observed"],
        "artifacts": [result["artifact"], "verification/scripts/lib/desk.py", "verification/scripts/lib/desk.swift", "verification/scripts/lib/drive.py"],
    }
    (root / "evidence" / f"{slug}.json").write_text(json.dumps(evidence, indent=2, ensure_ascii=False) + "\n")
