"""Gives Apple Mail a working account inside the VM, served by dovecot and postfix on this machine.

Mail starts no message until an account exists.
"""
import pathlib, subprocess, time

import drive as d

APP = "com.apple.mail"
CONF = """dovecot_config_version = 2.4.0
dovecot_storage_version = 2.4.0
protocols = imap
listen = 127.0.0.1
default_vsz_limit = unlimited
ssl = no
auth_allow_cleartext = yes
base_dir = /tmp/dove/run
log_path = /tmp/dove/log
default_internal_user = _dovecot
default_login_user = _dovenull
default_internal_group = mail
mail_driver = maildir
mail_path = /tmp/dove/mail/%{user}
passdb static {
  password = nitfix
}
userdb static {
  fields {
    uid = admin
    gid = staff
    home = /tmp/dove/home
  }
}
service imap-login {
  chroot =
}
service anvil {
  chroot =
}
"""


def serve():
    if not pathlib.Path("/opt/homebrew/sbin/dovecot").exists():
        d.sh("bash", "-c", "brew install -q dovecot >/tmp/brew.log 2>&1", timeout=220)
    d.sh("mkdir", "-p", "/tmp/dove/run", "/tmp/dove/mail", "/tmp/dove/home")
    pathlib.Path("/tmp/dove/conf").write_text(CONF)
    # The servers would hold this script's output open, so theirs goes to files.
    d.sh("bash", "-c", "sudo pkill dovecot; sleep 1; sudo /opt/homebrew/sbin/dovecot -c /tmp/dove/conf </dev/null >/tmp/dove/out 2>&1; sudo postfix start </dev/null >/tmp/dove/post 2>&1; sleep 1", check=False)
    answer = d.sh("bash", "-c", "(printf 'a login tester nitfix\\r\\nb logout\\r\\n'; sleep 1) | nc -w 3 127.0.0.1 143", check=False)
    d.expect(f"the mail server answers: {answer} {d.sh('bash', '-c', 'sudo tail -4 /tmp/dove/log', check=False)}", "a OK" in answer)


def sheet():
    return d.ui("dump", APP, check=False).split("AXSheet")[-1]


def fill(key, text):
    line = next((line for line in sheet().splitlines() if "AXTextField" in line and key in line), None)
    d.expect(f"a field {key}", line)
    x, y, w, h = d.rect(line)
    d.ui("click", x + w // 2, y + h // 2)
    time.sleep(0.3)
    d.ui("key", 0, "cmd")
    d.ui("type", text)
    time.sleep(0.3)


def welcome():
    """Answers the privacy screen Mail shows once after the first account."""
    if "Mail Privacy Protection" in d.ui("texts", APP, check=False):
        d.ui("click", 698, 516)  # Don't protect Mail activity
        time.sleep(0.6)
        d.ui("click", 512, 604)  # Continue
        time.sleep(3)


def ready():
    """New Message works only with an account."""
    return any('"New Message"' in line and "disabled" not in line for line in d.ui("dump", APP, check=False).splitlines())


def account():
    serve()
    subprocess.run(["killall", "Mail"], capture_output=True)
    time.sleep(1)
    d.sh("open", "-a", "Mail")
    time.sleep(8)
    welcome()
    if ready():
        return
    d.until("the account sheet", lambda: "Add Account" in d.ui("texts", APP, check=False), 20)
    d.ui("click", 398, 293)  # choose from a list
    time.sleep(3)
    d.ui("scroll", 540, 450, 400)
    time.sleep(1)
    d.ui("press", APP, "Other Mail Account", "AXButton")
    d.until("the first form", lambda: "Password:" in sheet(), 15)
    fill('"Email Address:"', "tester@localhost.test")
    fill('"Password:"', "nitfix")
    d.ui("press", APP, "Sign In", "AXButton")
    d.until("the server form", lambda: "Incoming Mail Server:" in sheet(), 60)
    fill('"User Name:"', "tester")
    fill('"_NS:18"', "127.0.0.1")
    fill('"_NS:33"', "127.0.0.1")
    d.shot("mail-form")
    d.ui("press", APP, "Sign In", "AXButton")
    for _ in range(20):
        time.sleep(3)
        welcome()
        if ready():
            break
        lines = d.ui("dump", APP, check=False).splitlines()
        for button in ("Continue", "Done", "Sign In"):
            # Forms below an alert still list their own, disabled buttons.
            line = next((line for line in lines if "AXButton" in line and f'"{button}"' in line and "disabled" not in line), None)
            if line:
                x, y, w, h = d.rect(line)
                d.ui("click", x + w // 2, y + h // 2)
                break
    d.shot("mail-account")
    d.expect("Mail has an account", ready())


def drafts():
    """Windows of new messages."""
    return [window for window in d.json.loads(d.ui("windows", APP, check=False) or "[]") if window["title"] and "Inbox" not in window["title"]]


def visible(name):
    """The lines of Mail's windows that show this name on screen."""
    lines = [line for line in d.ui("dump", APP).splitlines() if "AXMenu" not in line and name in line and "[" in line]
    return [line for line in lines if min(d.rect(line)[2:]) > 5]


def attached(names, picture):
    """Waits for one new message that holds these files, then throws it away."""
    d.until("a new message", drafts, 30)
    d.until(f"attachments {names}", lambda: all(visible(name) for name in names), 25)
    d.same("new messages", len(drafts()), 1)
    time.sleep(4)
    d.shot(picture)
    print("\n".join(line.strip()[:200] for name in names for line in visible(name)), flush=True)
    d.step(f"Mail shows one new message with {', '.join(names)} attached")
    subprocess.run(["killall", "-9", "Mail"], capture_output=True)
    d.sh("rm", "-rf", pathlib.Path.home() / "Library/Saved Application State/com.apple.mail.savedState")
    time.sleep(1)
