"""How soon the call that Nitfix uses for "is this app hidden" is right after an app hides and comes back."""
import ctypes, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from guest import *

sh("open", "-a", "TextEdit")
time.sleep(3)
pid = int(sh("pgrep", "-x", "TextEdit").split()[0])
serial = (ctypes.c_uint32 * 2)()
CG.GetProcessForPID(pid, serial)
CG.IsProcessVisible.restype = ctypes.c_uint8
CG.IsProcessVisible.argtypes = [ctypes.c_void_p]
slowest = 0
with Case("hidden-app") as case:
    for turn in range(12):
        visible = turn % 2
        osa(f'tell application "System Events" to set visible of process "TextEdit" to {"true" if visible else "false"}')
        start, now = time.time(), None
        while time.time() - start < 5:
            now = CG.IsProcessVisible(serial)
            if now == visible: break
            time.sleep(0.005)
        took = time.time() - start
        slowest = max(slowest, took)
        case.check(f"change {turn + 1}: visible {visible}", now == visible and took < 0.25, (now, round(took, 3)))
print(f"slowest {slowest:.3f} s")
finish("hidden-app")
