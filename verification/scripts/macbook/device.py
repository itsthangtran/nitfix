"""Reads and sets screen, key light, volume and function keys of this Mac without Nitfix, and talks to the harness."""
import ctypes, ctypes.util, os, re, socket, subprocess

HOME = os.path.expanduser("~")
FOLDER = f"{HOME}/.cache/nitfix-run/harness"
CTL = f"{HOME}/Applications/Nitfix.app/Contents/MacOS/nitfixctl"
PRIVATE = "/System/Library/PrivateFrameworks/"
P, U32, U64, F, B = ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint64, ctypes.c_float, ctypes.c_bool

objc = ctypes.CDLL(ctypes.util.find_library("objc"))
ctypes.CDLL(PRIVATE + "CoreBrightness.framework/CoreBrightness")
display = ctypes.CDLL(PRIVATE + "DisplayServices.framework/DisplayServices")
graphics = ctypes.CDLL("/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices")
audio = ctypes.CDLL("/System/Library/Frameworks/CoreAudio.framework/CoreAudio")
objc.objc_getClass.restype = objc.sel_registerName.restype = P
objc.objc_getClass.argtypes = objc.sel_registerName.argtypes = [ctypes.c_char_p]
display.DisplayServicesSetBrightness.argtypes = [U32, F]
display.DisplayServicesGetBrightness.argtypes = [U32, P]
display.DisplayServicesAmbientLightCompensationEnabled.argtypes = [U32, P]
display.DisplayServicesEnableAmbientLightCompensation.argtypes = [U32, B]
display.DisplayServicesCanChangeBrightness.argtypes = [U32]
display.DisplayServicesCanChangeBrightness.restype = B
graphics.CGMainDisplayID.restype = U32


def sh(*command, timeout=30):
    done = subprocess.run(command, capture_output=True, text=True, errors="replace", timeout=timeout)
    return (done.stdout + done.stderr).strip()


def ctl(*args):
    return sh(CTL, *args)


def send(target, selector, *args, result=P, types=()):
    call = ctypes.cast(objc.objc_msgSend, ctypes.CFUNCTYPE(result, P, P, *types))
    return call(target, objc.sel_registerName(selector.encode()), *args)


class Screen:
    name = "screen brightness"

    def __init__(self):
        self.id = graphics.CGMainDisplayID()

    def there(self):
        return display.DisplayServicesCanChangeBrightness(self.id)

    def get(self):
        level = F(-1)
        display.DisplayServicesGetBrightness(self.id, ctypes.byref(level))
        return level.value

    def set(self, level):
        display.DisplayServicesSetBrightness(self.id, level)

    def automatic(self):
        on = B(False)
        display.DisplayServicesAmbientLightCompensationEnabled(self.id, ctypes.byref(on))
        return on.value

    def set_automatic(self, on):
        display.DisplayServicesEnableAmbientLightCompensation(self.id, on)


class KeyLight:
    name = "key light"

    def __init__(self):
        self.client, self.id = send(send(objc.objc_getClass(b"KeyboardBrightnessClient"), "alloc"), "init"), None
        ids = send(self.client, "copyKeyboardBacklightIDs")
        for index in range(send(ids, "count", result=ctypes.c_ulong) if ids else 0):
            number = send(ids, "objectAtIndex:", index, types=(ctypes.c_ulong,))
            one = send(number, "unsignedLongLongValue", result=U64)
            if send(self.client, "isKeyboardBuiltIn:", one, result=B, types=(U64,)):
                self.id = one

    def ask(self, selector, result):
        return send(self.client, selector, self.id, result=result, types=(U64,))

    def there(self):
        return self.id is not None

    def get(self):
        return self.ask("brightnessForKeyboard:", F)

    def set(self, level):
        send(self.client, "setBrightness:forKeyboard:", level, self.id, result=B, types=(F, U64))

    def automatic(self):
        return self.ask("isAutoBrightnessEnabledForKeyboard:", B)

    def set_automatic(self, on):
        send(self.client, "enableAutoBrightness:forKeyboard:", on, self.id, result=B, types=(B, U64))

    def state(self):
        return {name: self.ask(f"isBacklight{name}OnKeyboard:", B) for name in ("Saturated", "Dimmed", "Suppressed")}


def four(text):
    return int.from_bytes(text.encode(), "big")


class Address(ctypes.Structure):
    _fields_ = [("selector", U32), ("scope", U32), ("element", U32)]


class Volume:
    name = "volume"
    address = Address(four("vmvc"), four("outp"), 0)

    def device(self):
        found, size, output = U32(), U32(4), Address(four("dOut"), four("glob"), 0)
        audio.AudioObjectGetPropertyData(1, ctypes.byref(output), 0, None, ctypes.byref(size), ctypes.byref(found))
        return found

    def get(self):
        level, size = F(-1), U32(4)
        audio.AudioObjectGetPropertyData(self.device(), ctypes.byref(self.address), 0, None, ctypes.byref(size), ctypes.byref(level))
        return level.value

    def set(self, level):
        audio.AudioObjectSetPropertyData(self.device(), ctypes.byref(self.address), 0, None, 4, ctypes.byref(F(level)))

    def there(self):
        return self.get() >= 0

    def automatic(self):
        return None

    def set_automatic(self, on):
        pass


def function_mode():
    """The keyboard driver's own value: 1 when F1 to F12 are standard function keys."""
    found = re.search(r'"HIDFKeyMode"\s*=\s*(\d)', sh("ioreg", "-l", "-w0"))
    return int(found[1]) if found else None


def locked():
    root = sh("ioreg", "-n", "Root", "-d1", "-w0")
    return re.search(r'"IOConsoleLocked"\s*=\s*Yes', root) is not None or "CGSSessionScreenIsLocked" in root


def idle():
    """Seconds since someone used the keyboard or trackpad."""
    found = re.search(r'"HIDIdleTime"\s*=\s*(\d+)', sh("ioreg", "-c", "IOHIDSystem", "-d4", "-w0"))
    return int(found[1]) / 1e9 if found else 0


class Harness:
    def __init__(self):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(20)
        self.socket.connect(f"{FOLDER}/socket")
        self.lines = self.socket.makefile("r")

    def ask(self, line):
        self.socket.sendall((line + "\n").encode())
        reply = self.lines.readline().strip()
        if not reply or reply.startswith("error"):
            raise RuntimeError(f"harness: {line!r} gave {reply!r}")
        return reply

    def media(self, code, option=False):
        self.ask(f"media {code}" + (" alt" if option else ""))

    def frame(self, points, wait=8):
        self.ask(f"touch {wait} {len(points)} " + " ".join(f"{x:.3f} {y:.4f}" for x, y in points))

    def slide(self, x, start, end, fingers=1):
        for step in range(51):
            y = start + (end - start) * step / 50
            self.frame([(x + 0.1 * finger, y) for finger in range(fingers)])
        self.frame([])
