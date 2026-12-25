import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../system"))
from guest import *
TEXT = "alphabet soup is served here"
def trial(value, hold):
    sh("killall", "TextEdit"); time.sleep(.7)
    if value is None: sh("defaults", "delete", "-g", "NSDragAndDropTextDelay")
    else: sh("defaults", "write", "-g", "NSDragAndDropTextDelay", "-int", str(value))
    with open("/tmp/nitfix/drag.txt", "w") as file: file.write(TEXT)
    sh("open", "-F", "-e", "/tmp/nitfix/drag.txt"); time.sleep(2.5)
    osa('tell application "TextEdit"\nactivate\nset bounds of window 1 to {100, 100, 800, 400}\nend tell'); time.sleep(.5)
    mouse(5, 130, 138)
    for _ in range(2): click(130, 138)
    osa('tell application "System Events"\nkey code 126 using command down\nkey code 124 using {option down, shift down}\nend tell'); time.sleep(.4)
    drag(130, 138, 400, 138, hold=hold); time.sleep(.8)
    text = osa('tell application "TextEdit" to get text of document 1')
    marked = osa('tell application "System Events" to tell process "TextEdit" to get value of attribute "AXSelectedText" of text area 1 of scroll area 1 of window 1')
    print(value, hold, "moved" if text != TEXT else "stayed", repr(text), "selected", repr(marked), flush=True)
for value in (None, 100000, -1, None, 100000):
    for hold in (.05, .3, .9): trial(value, hold)
sh("defaults", "delete", "-g", "NSDragAndDropTextDelay"); sh("killall", "TextEdit")
sh("defaults", "write", "com.apple.dock", "wvous-br-corner", "-int", "2"); sh("killall", "Dock"); time.sleep(4)
print("screen", jxa("ObjC.import('Cocoa'); JSON.stringify($.NSScreen.mainScreen.frame)"))
quiet = {tuple(row) for row in windows()}
for step in range(30): mouse(6 if False else 5, 900 + step * 4.3, 650 + step * 4.1)
for _ in range(6): mouse(5, 1023.9, 767.9); time.sleep(.1)
time.sleep(2); shot("corner"); print("new windows", sorted(map(str, {tuple(row) for row in windows()} - quiet)))
key("escape"); time.sleep(1)
sh("defaults", "delete", "com.apple.dock", "wvous-br-corner"); sh("killall", "Dock")
