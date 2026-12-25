import os, sys
sys.argv = ["run.py", "none"]
HERE = os.path.dirname(os.path.abspath(__file__))
exec(open(f"{HERE}/run.py").read().split("os.makedirs(WORK, exist_ok=True)\n")[0].replace("__file__", repr(f"{HERE}/run.py")))
import desk
os.makedirs(WORK, exist_ok=True); IDS = install()
for slug, bundle in (("toggle-finder", "com.apple.finder"), ("toggle-terminal", "com.apple.Terminal")):
    desk.desk("activate", bundle); time.sleep(1.5); print("==", slug, "front before", desk.front())
    process = subprocess.Popen(["shortcuts", "run", IDS[f"nf-{slug}"]], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    until(lambda: next((r for r in windows("Shortcuts") if r[1] == "Privacy"), None), 8)
    print("question, front", desk.front()); allow(); start = time.time(); last = None
    while time.time() - start < 4:
        now = desk.front()
        if now != last: print(f"  {time.time() - start:.2f}s {now} ended={process.poll() is not None}"); last = now
    print("said", process.communicate(timeout=10)[0], "front at the end", desk.front())
