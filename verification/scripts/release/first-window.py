"""Closes the first-launch window both ways, on fresh launches, and checks that Nitfix stays."""
import json, os, shutil, subprocess, time

import drive as d

APP = "Nitfix"
DATA = os.path.expanduser("~/Library/Application Support/Nitfix")


def windows():
    return json.loads(d.ui("windows", APP))


def pid():
    return d.sh("pgrep", "-x", "nitfix", check=False).strip()


failed = 0
for turn in range(6):
    how = ("red button", "Command+W")[turn % 2]
    subprocess.run(["pkill", "-x", "nitfix"])
    d.until("the old copy to end", lambda: not pid())
    shutil.rmtree(DATA, ignore_errors=True)
    err = f"/tmp/nitfix/out/first-{turn}.txt"
    d.sh("open", "--stderr", err, "--stdout", err, "/Applications/Nitfix.app")
    try:
        d.until("the first window", windows, 15)
        time.sleep(0.5 if turn < 2 else 3)
        before = pid()
        if how == "Command+W":
            d.ui("key", 13, "cmd")
        else:
            frame = windows()[0]
            d.ui("click", str(int(frame["x"] + 23)), str(int(frame["y"] + 24)))
        time.sleep(4)
        after, left = pid(), windows() if pid() else []
        verdict = "PASS" if before == after and not left else "FAIL"
        print(verdict, turn, how, f"pid {before} -> {after or 'ended'}, windows left {len(left)}", flush=True)
        failed += verdict == "FAIL"
        if verdict == "FAIL":
            d.shot(f"first-{turn}")
            print(open(err).read()[-1500:])
            print(d.sh("bash", "-c", "log show --last 8s --style compact --predicate 'process == \"nitfix\" OR (eventMessage CONTAINS \"nitfix\" AND (process == \"launchd\" OR process == \"runningboardd\" OR process == \"loginwindow\"))' | grep -iE 'terminat|exit|quit|close|kill|signal' | cut -c1-240 | tail -25", check=False), flush=True)
    except Exception as error:
        failed += 1
        print("FAIL", turn, how, error, "pid", pid() or "none", os.listdir(DATA) if os.path.isdir(DATA) else "no data", flush=True)
        print(open(err).read()[-800:] if os.path.exists(err) else "no output file")
        d.shot(f"first-{turn}")
raise SystemExit(failed)
