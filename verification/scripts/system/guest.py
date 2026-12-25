"""Helpers for the guest side of the toggles, apple-apps, system and shortcuts scripts."""
import ctypes, json, os, subprocess, sys, time

OUT = os.environ.get("OUT", "/tmp/nitfix/out")
CG = ctypes.CDLL("/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices")
SKY = ctypes.CDLL("/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight")
FLAGS = {"shift": 0x20000, "ctrl": 0x40000, "opt": 0x80000, "cmd": 0x100000}
CODES = {"k": 40, "a": 0, "c": 8, "n": 45, "d": 2, "q": 12, "return": 36, "escape": 53, "delete": 51, "3": 20, "f1": 122, "space": 49, "tab": 48}


class Point(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]


for name, result, args in [
    ("CGEventCreateMouseEvent", ctypes.c_void_p, [ctypes.c_void_p, ctypes.c_uint32, Point, ctypes.c_uint32]),
    ("CGEventCreateKeyboardEvent", ctypes.c_void_p, [ctypes.c_void_p, ctypes.c_uint16, ctypes.c_bool]),
    ("CGEventSetFlags", None, [ctypes.c_void_p, ctypes.c_uint64]),
    ("CGEventPost", None, [ctypes.c_uint32, ctypes.c_void_p]),
]:
    function = getattr(CG, name)
    function.restype, function.argtypes = result, args
SKY.SLSGetActiveSpace.restype = ctypes.c_uint64


def sh(*command, timeout=30, stdin=None):
    """Output of a command, with its errors, never an exception."""
    try:
        done = subprocess.run(command, capture_output=True, text=True, errors="replace", timeout=timeout, input=stdin)
    except subprocess.TimeoutExpired:
        return "TIMEOUT"
    return (done.stdout + done.stderr).strip()


def ctl(*args): return sh("nitfixctl", *args)
def state(slug, wanted="get"): return ctl("run", slug, "--args", json.dumps({"state": wanted}))
def osa(script, timeout=20): return sh("osascript", "-", stdin=script, timeout=timeout)
def jxa(script, timeout=20): return sh("osascript", "-l", "JavaScript", "-", stdin=script, timeout=timeout)
def default(domain, key): return sh("defaults", "read", domain, key)
def space(): return SKY.SLSGetActiveSpace(SKY.SLSMainConnectionID())
def front(): return jxa("ObjC.import('AppKit'); ObjC.unwrap($.NSWorkspace.sharedWorkspace.frontmostApplication.bundleIdentifier) || ''")


def shot(name):
    sh("screencapture", "-x", f"{OUT}/{name}.png")
    return f"{name}.png"


def key(name, *mods):
    flags = sum(FLAGS[mod] for mod in mods)
    for down in (True, False):
        event = CG.CGEventCreateKeyboardEvent(None, CODES[name], down)
        CG.CGEventSetFlags(event, flags)
        CG.CGEventPost(0, event)
        time.sleep(0.03)


def mouse(kind, x, y, *mods):
    event = CG.CGEventCreateMouseEvent(None, kind, Point(x, y), 0)
    CG.CGEventSetFlags(event, sum(FLAGS[mod] for mod in mods))
    CG.CGEventPost(0, event)
    time.sleep(0.04)


def click(x, y, *mods):
    for kind in (5, 1, 2): mouse(kind, x, y, *mods)


def drag(x1, y1, x2, y2, hold=0.0):
    mouse(5, x1, y1)
    mouse(1, x1, y1)
    time.sleep(hold)
    for step in range(1, 13): mouse(6, x1 + (x2 - x1) * step / 12, y1 + (y2 - y1) * step / 12)
    mouse(2, x2, y2)


def until(probe, seconds=8):
    end = time.time() + seconds
    while time.time() < end:
        found = probe()
        if found: return found
        time.sleep(0.2)
    return probe()


def windows(owner=""):
    """Windows on the screen, as owner, title, layer, x, y, width, height."""
    said = jxa("""ObjC.import('CoreGraphics');
      const all = ObjC.deepUnwrap(ObjC.castRefToObject($.CGWindowListCopyWindowInfo(1, 0)));
      JSON.stringify(all.map(w => { const b = w.kCGWindowBounds;
        return [w.kCGWindowOwnerName || '', w.kCGWindowName || '', w.kCGWindowLayer, b.X, b.Y, b.Width, b.Height] }))""")
    try:
        rows = json.loads(said)
    except ValueError:
        print("   windows:", said[:300])
        return []
    return [row for row in rows if owner in row[0]]


def tree(process, depth=9):
    """Every element of a process: role, title, description, identifier, value, position, size."""
    return jxa("""
      const p = Application('System Events').processes.byName(%s); const out = [];
      const get = f => { try { const v = f(); return v === null ? '' : String(v) } catch (e) { return '' } };
      const walk = (e, n) => { let kids = []; try { kids = e.uiElements() } catch (x) {}
        for (const k of kids) {
          out.push('  '.repeat(n) + [get(k.role), get(k.title), get(k.description),
            get(() => k.attributes.byName('AXIdentifier').value()), get(k.value).slice(0, 80), get(k.position), get(k.size)].join('|'));
          if (n < %d) walk(k, n + 1) } };
      walk(p, 0); out.join('\\n')""" % (json.dumps(process), depth), timeout=60)


class Case:
    """One feature. Collects steps and checks, then prints and records the verdict."""
    results = {}

    def __init__(self, slug):
        self.start = time.time()
        self.slug, self.steps, self.seen, self.bad, self.files = slug, [], [], [], []

    def __enter__(self):
        print(f"-- {self.slug}", flush=True)
        return self

    def step(self, text): self.steps.append(text)
    def shot(self, name=""): self.files.append(shot(f"{self.slug}{'-' + name if name else ''}"))

    def check(self, what, passed, got=None):
        (self.seen if passed else self.bad).append(what)
        if not passed: print(f"   no: {what}; got {str(got)[:500]!r}", flush=True)
        return passed

    def equal(self, what, got, wanted): return self.check(f"{what}: {wanted}", got == wanted, got)

    def __exit__(self, kind, error, _):
        if kind: self.bad.append(f"the script stopped: {kind.__name__} {error}")
        if self.bad: self.shot("fail")
        print(("FAIL " if self.bad else "PASS ") + self.slug + "  " + "; ".join(self.bad or self.seen), flush=True)
        Case.results[self.slug] = {
            "passed": not self.bad, "steps": self.steps, "observed": self.seen, "failed": self.bad, "shots": self.files}
        print(f"   {time.time() - self.start:.0f} s", flush=True)
        return kind is not KeyboardInterrupt


def wanted(slug): return len(sys.argv) < 2 or slug in sys.argv[1:]


def finish(group):
    with open(f"{OUT}/results-{group}.json", "w") as file: json.dump(Case.results, file, indent=1)
    sys.exit(any(not result["passed"] for result in Case.results.values()))


# Alerts of earlier scripts and the VM's monthly screen recording reminder cover the screen.
for _ in range(6):
    alert = tree("UserNotificationCenter", 2)
    button = next((name for name in ("Allow", "OK") if f"AXButton|{name}|" in alert), None)
    if button is None: break
    osa(f'tell application "System Events" to tell process "UserNotificationCenter" to click button "{button}" of window 1')
    time.sleep(0.5)
