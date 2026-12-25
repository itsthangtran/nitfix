"""Proves mail-copy-link with a mail account that lives only in the guest."""
import os, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "../system"))
from guest import *

server = subprocess.Popen([sys.executable, os.path.join(HERE, "pop_server.py")], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
ACCOUNT = "Nitfix probe"


def mail(script, timeout=25): return osa(f'tell application "Mail"\n{script}\nend tell', timeout)


def pick(*subjects):
    """Selects messages in Mail's list and returns how many are selected."""
    names = ", ".join(f'"{subject}"' for subject in subjects)
    return mail(f"""set found to {{}}
        repeat with one in (messages of inbox)
            if subject of one is in {{{names}}} then set end of found to contents of one
        end repeat
        set selected messages of message viewer 1 to found
        delay 1
        count (get selection)""")


with Case("mail-copy-link") as case:
    sh("open", "-a", "Mail")
    time.sleep(6)
    said = mail(f"""activate
        make new pop account with properties {{name:"{ACCOUNT}", user name:"probe", password:"probe", server name:"127.0.0.1", port:11110, uses ssl:false, full name:"Probe", email addresses:{{"probe@example.com"}}}}
        name of every account""", 40)
    print("   account:", said[:300])
    time.sleep(2)
    case.shot("start")
    mail("check for new mail")
    ready = until(lambda: "Nitfix other" in mail("subject of every message of inbox"), 40)
    case.check("the test account received its messages", ready, mail("subject of every message of inbox"))
    mail("if (count message viewers) is 0 then make new message viewer\nset selected mailboxes of message viewer 1 to {inbox}\nactivate")
    time.sleep(2)
    case.step("select one message, press the hotkey of mail-copy-link")
    ctl("hotkey", "mail-copy-link", "cmd+ctrl+opt+shift+k")
    time.sleep(0.5)

    def copied(*subjects):
        chosen = pick(*subjects)
        sh("pbcopy", stdin="before")
        mail("activate")
        time.sleep(0.5)
        key("k", "cmd", "ctrl", "opt", "shift")
        time.sleep(3)
        text = sh("pbpaste")
        # Other text on the clipboard is never printed.
        return text if text.startswith("message://") else f"no link, {chosen} selected"

    one = "message://%3cnitfix%2Bone%2F2@example.com%3e"
    two = "message://%3cnitfix-two@example.com%3e"
    first = copied("Nitfix first & <second>")
    case.equal("the clipboard for one message", first, one)
    case.shot("selected")
    if first == one:
        title = jxa("ObjC.import('AppKit'); ObjC.unwrap($.NSPasteboard.generalPasteboard.stringForType('public.html')) || ''")
        case.check("rich text has the subject as its title", ">Nitfix first &amp; &lt;second&gt;</a>" in title, title)
    both = copied("Nitfix first & <second>", "Nitfix other")
    case.check("two messages give two links", sorted(both.splitlines()) == sorted([one, two]), both)
    if first == one:
        pick("Nitfix other")
        case.step("select the other message, then open the copied link")
        sh("open", first)
        shown = until(lambda: "Nitfix first" in mail("name of every window"), 10)
        case.check("the link opens that message", shown, mail("name of every window"))
        case.shot("opened")
    ctl("hotkey", "mail-copy-link", "none")
    ctl("disable", "mail-copy-link")
    mail(f'delete (every account whose name is "{ACCOUNT}")')
    sh("killall", "Mail")
server.kill()
finish("mail")
