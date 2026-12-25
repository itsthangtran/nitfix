"""Nitfix must know the front app right after each of twelve switches, with nothing else going on."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from guest import *

APPS = {"com.apple.Terminal": "toggle-terminal", "com.apple.finder": "toggle-finder"}
sh("open", "-a", "Terminal")
osa('tell application "Finder" to make new Finder window')
with Case("front-app") as case:
    for turn in range(12):
        bundle = list(APPS)[turn % 2]
        osa(f'tell application id "{bundle}" to activate')
        outside = until(lambda: bundle in sh("bash", "-c", "lsappinfo info -only bundleid $(lsappinfo front)"), 5)
        said = {slug: state(slug) for slug in APPS.values()}
        right = {slug: "on" if app == bundle else "off" for app, slug in APPS.items()}
        case.check(f"switch {turn + 1} to {bundle}", bool(outside) and said == right, (outside, said))
finish("front-app")
