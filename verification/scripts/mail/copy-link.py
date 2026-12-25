"""mail-copy-link with messages from the VM's own mail server. Run through lib/guest.sh."""
import os, pathlib, subprocess, time

import drive as d
import mail_account

ME = "verification/scripts/mail/copy-link.py"
HOTKEY = ("cmd+ctrl+opt+shift+k", 40, "cmd+ctrl+alt+shift")
FIRST, OTHER = "Nitfix first & <second>", "Nitfix other"
LINKS = {FIRST: "message://%3cnitfix%2Bone%2F2@example.com%3e", OTHER: "message://%3cnitfix-two@example.com%3e"}


def deliver():
    """Puts both messages straight into the mailbox of the server."""
    box = next((path for path in pathlib.Path("/tmp/dove/mail").glob("*/cur")), pathlib.Path("/tmp/dove/mail/tester/cur")).parent
    for part in ("cur", "new", "tmp"):
        (box / part).mkdir(parents=True, exist_ok=True)
    for number, (subject, key) in enumerate(((FIRST, "nitfix+one/2@example.com"), (OTHER, "nitfix-two@example.com"))):
        text = f"From: Sender <sender@example.com>\nTo: tester@localhost.test\nSubject: {subject}\nDate: Fri, 25 Dec 2026 09:0{number}:00 +0000\nMessage-ID: <{key}>\nMIME-Version: 1.0\nContent-Type: text/plain; charset=utf-8\n\nBody of {subject}\n"
        (box / "new" / f"{int(time.time())}.nitfix{number}.vm").write_text(text)


def mail(text, timeout=40):
    return d.script(f'tell application "Mail"\n{text}\nend tell', timeout=timeout)


def selected():
    said = mail('set out to ""\nrepeat with one in (get selection)\nset out to out & (subject of one) & linefeed\nend repeat\nreturn out')
    return sorted(line for line in said.splitlines() if line)


def pick(subject):
    """Clicks a message in the list."""
    mail("activate")
    lines = [line for line in d.ui("dump", "com.apple.mail").splitlines() if subject[:12] in line and "[" in line and "AXMenu" not in line]
    places = [d.rect(line) for line in lines]
    x, y, w, h = next(place for place in places if place[0] < 600 and 0 < place[3] < 40)
    d.ui("click", x + 20, y + h // 2)
    d.until(f"{subject} selected", lambda: selected() == [subject])


def press():
    d.set_clipboard("before")
    d.ui("key", *HOTKEY[1:])
    d.until("a link on the clipboard", lambda: d.clipboard().startswith("message://"))
    return d.clipboard().splitlines()


def copy_link(slug):
    if os.environ.get("WITHOUT_ACCESSIBILITY"):
        d.step("deny Nitfix Accessibility and start it again")
    mail_account.account()
    if FIRST not in mail("subject of every message of inbox"):
        deliver()
        mail("check for new mail")
    d.until("the messages", lambda: OTHER in mail("subject of every message of inbox"), 60)
    mail("set selected mailboxes of message viewer 1 to {inbox}")
    time.sleep(1)
    # Mail sorts new messages into categories and shows only one of them until this is off.
    if '"Turn Off"' in d.ui("dump", "com.apple.mail", check=False):
        d.ui("press", "com.apple.mail", "Turn Off", "AXButton")
        time.sleep(1)
    d.ctl("hotkey", slug, HOTKEY[0])
    pick(FIRST)
    d.step(f"select “{FIRST}” in Mail and press the hotkey")
    d.same("the link", press(), [LINKS[FIRST]])
    d.shot("mail-copy-link")
    html = d.sh("osascript", "-l", "JavaScript", "-e", "ObjC.import('AppKit'); ObjC.unwrap($.NSPasteboard.generalPasteboard.stringForType('public.html')) || ''")
    d.expect("the rich text link is titled by the subject", ">Nitfix first &amp; &lt;second&gt;</a>" in html)
    d.ui("key", 0, "cmd")
    d.until("both selected", lambda: selected() == sorted([FIRST, OTHER]))
    d.step("select both messages and press the hotkey")
    d.same("the links", sorted(press()), sorted(LINKS.values()))
    pick(OTHER)
    d.step("select the other message, then open the first link")
    d.sh("open", LINKS[FIRST])
    d.until("the first message opens", lambda: any("Nitfix first" in name for name in mail("name of every window").split(", ")), 12)
    d.shot("mail-copy-link-opened")
    d.ctl("hotkey", slug, "none")
    subprocess.run(["killall", "Mail"], capture_output=True)
    return "One selected message gave its message:// link titled by the subject, two gave two links, and opening the first link showed that message"


d.run_cases({"mail-copy-link": copy_link}, ME)
