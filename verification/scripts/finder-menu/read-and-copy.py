"""Finder menu rows that show facts, copy text or compare files."""
import binascii, datetime, hashlib, json, os, re, subprocess, time

import drive as d
from items import absent, copied, off, on, pick, rows

ME = "finder-menu/read-and-copy.py"


def copy_path(slug):
    f = d.fresh(slug)
    a, b = d.write(f / "a b.txt"), d.write(f / "ü.txt")
    on(slug)
    copied(["Copy Path"], f"{a}\n{b}", [a, b])
    copied(["Copy Path"], str(f), container=f)
    off(slug, "Copy Path", [a])
    return "two selected files gave two full paths, one per line; the empty area gave the open folder's path"


def copy_filename(slug):
    f = d.fresh(slug)
    a, b = d.write(f / "one.txt"), d.write(f / "two.tar.gz")
    on(slug)
    copied(["Copy Filename"], "one.txt", [a])
    copied(["Copy Filenames"], "one.txt\ntwo.tar.gz", [a, b])
    off(slug, "Copy Filename", [a])
    return "one file gave one.txt; the row for two files read Copy Filenames and gave both names with extensions"


def copy_file_url(slug):
    f = d.fresh(slug)
    a, b = d.write(f / "a b.txt"), d.write(f / "c#d.txt")
    on(slug)
    base = f.as_uri()
    copied(["Copy File URL"], f"{base}/a%20b.txt\n{base}/c%23d.txt", [a, b])
    archive = d.write(f / "x y.zip", b"PK\x05\x06" + bytes(18))
    copied(["Copy File URL"], f"{base}/x%20y.zip", [archive])
    d.step("open that URL in Safari and read the Finder selection")
    d.show(d.HOME)
    d.sh("open", "-a", "Safari", f"{base}/x%20y.zip")
    d.until("the file selected in Finder", lambda: d.selection() == [str(archive)], 20)
    subprocess.run(["killall", "Safari"])
    off(slug, "Copy File URL", [a])
    return "two encoded file URLs, one per line; opening one in Safari selected the archive in Finder"


def copy_markdown_link(slug):
    f = d.fresh(slug)
    a, b = d.write(f / "a [1].txt"), d.write(f / "b (2).txt")
    on(slug)
    base = f.as_uri()
    copied(["Copy Markdown Link"], f"[a \\[1\\].txt]({base}/a%20%5B1%5D.txt)\n[b (2).txt]({base}/b%20%282%29.txt)", [a, b])
    off(slug, "Copy Markdown Link", [a])
    return "two [name](file URL) links, one per line, with brackets and parentheses escaped"


def copy_contents(slug):
    f = d.fresh(slug)
    a = d.write(f / "a.txt", "naïve ✓\nline two\n")
    pdf, pages, image = d.write(f / "b.pdf", "%PDF-1.4\n"), d.write(f / "c.pages", b"PK\x03\x04\x00"), f / "d.png"
    d.ui("image", image, 10, 10)
    on(slug)
    copied(["Copy Contents"], "naïve ✓\nline two\n", [a])
    for other in (pdf, pages, image):
        absent("Copy Contents", [other])
    off(slug, "Copy Contents", [a])
    return "the text file's contents were copied; the row is absent for a PDF, a Pages document and a PNG"


def copy_checksum(slug):
    f = d.fresh(slug)
    data = b"nitfix checksum\n" * 5000
    a = d.write(f / "a.bin", data)
    folder = f / "folder"
    folder.mkdir()
    on(slug)
    wanted = {title: hashlib.new(title.replace("-", "").lower(), data).hexdigest() for title in ("SHA-1", "SHA-256", "SHA-384", "SHA-512", "MD5")}
    wanted["CRC32"] = f"{binascii.crc32(data):08x}"
    for title, sum in wanted.items():
        copied(["Copy Checksum", title], sum, [a])
    absent("Copy Checksum", [folder])
    off(slug, "Copy Checksum", [a])
    return "all six submenu rows copied the value hashlib computes; the row is absent for a folder"


def dimensions(slug):
    f = d.fresh(slug)
    image, video, text = f / "image.png", f / "video.mov", d.write(f / "z.txt")
    d.ui("image", image, 640, 480)
    d.sh("screencapture", "-x", "-V", "1", video)
    size = d.sh("bash", "-c", f"mdimport '{video}'; sleep 2; mdls -raw -name kMDItemPixelWidth '{video}'; echo; mdls -raw -name kMDItemPixelHeight '{video}'").split()
    on(slug)
    # The photo is stored rotated, and people see it upright.
    copied(["Dimensions: 480 × 640"], "480 × 640", [image])
    title = next((t for t in d.titles(rows([video])) if t.startswith("Dimensions: ")), None)
    d.expect("no dimensions row for the video", title)
    if size[0].isdigit():
        d.same("video size", title, f"Dimensions: {size[0]} × {size[1]}")
    copied([title], title.removeprefix("Dimensions: "), [video])
    absent("Dimensions", [text])
    absent("Dimensions", [image, video])
    off(slug, "Dimensions", [image])
    return f"480 × 640 for a photo stored rotated and {title.removeprefix('Dimensions: ')} for a screen recording, each copied by a click; absent for text and for two files"


def file_size(slug):
    f = d.fresh(slug)
    a, b = d.write(f / "a.bin", b"x" * 1_200_000), d.write(f / "b.bin", b"x" * 300_000)
    folder = f / "folder"
    d.write(folder / "in/deep.bin", b"x" * 4000)
    on(slug)
    copied(["Size: 1.2 MB"], "1.2 MB", [a])
    copied(["Size: 1.5 MB"], "1.5 MB", [a, b])
    copied(["Size: 4 KB"], "4 KB", [folder])
    off(slug, "Size: ", [a])
    return "1.2 MB for one file, 1.5 MB for two together and 4 KB for a folder's nested file, shown in the menu"


def date(label, stamp=None):
    def case(slug):
        f = d.fresh(slug)
        a, b = d.write(f / "a.txt"), d.write(f / "b.txt")
        if stamp:
            d.sh("touch", "-t", stamp, a)
        on(slug)
        title = next((t for t in d.titles(rows([a])) if t.startswith(f"{label}: ")), None)
        d.expect(f"no {label} row", title)
        shown = title.split(": ", 1)[1]
        day = datetime.datetime.strptime(stamp, "%Y%m%d%H%M") if stamp else datetime.datetime.now()
        for part in (str(day.year), str(day.day), f"{day:%b}"):
            d.expect(f"{shown!r} does not show {part}", part in shown)
        if stamp:
            d.expect(f"{shown!r} does not show the time", f"{day:%M}" in shown)
        copied([title], shown, [a])
        absent(f"{label}: ", [a, b])
        off(slug, f"{label}: ", [a])
        return f"the row read {title!r} for {'a file dated ' + str(day) if stamp else 'a file added today'} and a click copied the date"

    return case


def folder_tree(slug):
    f = d.fresh(slug)
    root = f / "root"
    d.write(root / "a.txt")
    d.write(root / "z/b.txt")
    d.write(root / ".hidden")
    d.write(root / "App.app/Contents/Info.plist")
    big = f / "zbig"
    for number in range(1005):
        d.write(big / f"{number:04}.txt")
    on(slug)
    tree = "root/\n├── z/\n│   └── b.txt\n├── a.txt\n└── App.app"
    copied(["Copy Folder Tree"], tree, [root])
    copied(["Copy Folder Tree"], tree, container=root)
    pick(["Copy Folder Tree"], [big])
    d.until("the shortened tree", lambda: d.clipboard().endswith("└── …\n(first 1000 items)"))
    off(slug, "Copy Folder Tree", [root])
    return "a box-drawing tree with folders first, no hidden file and the app as one line; 1005 files stopped after 1000"


def small_app(folder):
    """The Applications folder is too long to show Nitfix without scrolling, so check with an app of our own."""
    app = folder / "Small.app"
    d.write(app / "Contents/Info.plist", d.plistlib.dumps({"CFBundleIdentifier": "example.nitfix.small", "CFBundleShortVersionString": "3.2.1", "CFBundleVersion": "77", "CFBundlePackageType": "APPL"}))
    return app


def bundle_id(slug):
    f = d.fresh(slug)
    app = small_app(f)
    (f / "folder").mkdir()
    on(slug)
    copied(["Bundle ID: example.nitfix.small"], "example.nitfix.small", [app])
    absent("Bundle ID", [f / "folder"])
    off(slug, "Bundle ID", [app])
    return "the row showed the app's bundle id and a click copied it; absent for a folder"


def version(slug):
    app = small_app(d.fresh(slug))
    on(slug)
    number = "3.2.1"
    copied([f"Version: {number}"], number, [app])
    off(slug, "Version: ", [app])
    return f"the row showed version {number}, equal to Info.plist, and a click copied it"


def store_app(folder):
    """A bundle with the id of an app that is on the App Store."""
    app = folder / "WhatsApp.app"
    d.write(app / "Contents/Info.plist", d.plistlib.dumps({"CFBundleIdentifier": "net.whatsapp.WhatsApp", "CFBundleName": "WhatsApp", "CFBundlePackageType": "APPL", "CFBundleExecutable": "x"}))
    d.write(app / "Contents/MacOS/x", "#!/bin/sh\n")
    return app


def app_store_url(slug):
    f = d.fresh(slug)
    app, mine = store_app(f), f / "Mine.app"
    d.write(mine / "Contents/Info.plist", d.plistlib.dumps({"CFBundleIdentifier": "example.nitfix.none", "CFBundlePackageType": "APPL"}))
    on(slug)
    pick(["App: Copy App Store URL"], [app])
    link = d.until("a link", lambda: re.fullmatch(r"https://apps\.apple\.com/app/id\d+", d.clipboard()), 25).group()
    number = link.rsplit("id")[-1]
    title = json.loads(d.sh("curl", "-s", "--max-time", "20", f"https://itunes.apple.com/lookup?id={number}"))["results"][0]["trackName"]
    d.expect(f"{link} is {title!r}", "WhatsApp" in title)
    d.step("pick the row for an app that is not on the store")
    pick(["App: Copy App Store URL"], [mine])
    text = d.alert(25)
    d.expect(f"alert {text}", any("not on the App Store" in part for part in text))
    d.shot("alert-app-store")
    d.answer("OK")
    off(slug, "App: Copy App Store URL", [app])
    return f"copied {link}, which Apple lists as {title!r}; an unknown app gave an alert"


def app_store_show(slug):
    f = d.fresh(slug)
    app = store_app(f)
    on(slug)
    pick(["App: Show on App Store"], [app])
    d.until("the App Store in front", lambda: d.ui("front") == "com.apple.AppStore", 40)
    time.sleep(5)
    if "Continue" in d.ui("texts", "com.apple.AppStore"):
        d.ui("press", "com.apple.AppStore", "Continue", "AXButton")
        d.step("close the App Store's welcome window")
    texts = d.until("the WhatsApp page", lambda: [t for t in json.loads(d.ui("texts", "com.apple.AppStore")) if "WhatsApp" in t], 60)
    d.shot("app-store-show")
    subprocess.run(["killall", "App Store"])
    off(slug, "App: Show on App Store", [app])
    return f"the App Store app came forward on the page with {texts[0][:80]!r}"


def scan_qr(slug):
    f = d.fresh(slug)
    code, blank, text = f / "code.png", f / "blank.png", d.write(f / "z.txt")
    d.ui("qr", code, "https://example.com/nitfix?q=1")
    d.ui("image", blank, 200, 200)
    on(slug)
    copied(["Scan QR Code"], "https://example.com/nitfix?q=1", [code])
    absent("Scan QR Code", [text])
    pick(["Scan QR Code"], [blank])
    d.expect("no alert text", any("No QR code was found" in part for part in d.alert()))
    d.answer("OK")
    off(slug, "Scan QR Code", [code])
    return "the decoded link was copied; absent for a text file; an image without a code gave an alert"


def is_identical(slug):
    f = d.fresh(slug)
    a, b, c, e = d.write(f / "a.txt", "same"), d.write(f / "b.md", "same"), d.write(f / "c.txt", "sane"), d.write(f / "e.txt", "longer")
    d.sh("touch", "-t", "202001010000", b)
    on(slug)
    seen = []
    for other, wanted in ((b, "Identical"), (c, "Not identical")):
        pick(["Is Identical?"], [a, other])
        text = d.alert()
        d.expect(f"alert {text}", wanted in text)
        d.shot(f"alert-identical-{other.stem}")
        seen.append(wanted)
        d.answer("OK")
    shown = d.titles(rows([a, e]))
    d.expect(f"no Not Identical row in {shown}", "Not Identical" in shown and "Is Identical?" not in shown)
    absent("Is Identical?", [a])
    off(slug, "Is Identical?", [a, b])
    return "equal contents with other names and dates: Identical; same size but other contents: Not identical; another size: the row itself reads Not Identical"


def compare_window(slug):
    f = d.fresh(slug)
    a, b, c, e = d.write(f / "a.txt", "same"), d.write(f / "b.txt", "same"), d.write(f / "c.txt", "other"), d.write(f / "e.txt", "same")
    on(slug)
    pick(["Is Identical…"], [a, b, c])

    def shown():
        dump = d.ui("dump", "Nitfix")
        return "\n".join(line for line in dump.splitlines() if "AXTextArea" in line)

    first = d.until("the grouped result", lambda: (t := shown()) and "Identical: 2 files" in t and "Unique: 1 file" in t and t)
    d.shot("compare-window")
    d.step("drag e.txt from Finder onto the window")
    d.sh("osascript", "-e", 'tell application "System Events" to tell process "Nitfix" to set position of window "Compare files" to {480, 200}')
    d.script('tell application "Finder" to activate')
    d.script('tell application "Finder" to set selection to {}')
    x, y = d.row_of("e.txt")
    d.ui("drag", x, y, 850, 450)
    second = d.until("three identical files", lambda: (t := shown()) and "Identical: 3 files" in t and "Unique: 1 file" in t and t)
    d.shot("compare-window-dropped")
    d.ui("press", "Nitfix", "Clear", "AXButton")
    d.until("an empty window", lambda: "No files yet" in shown())
    d.ui("key", 13, "cmd")
    off(slug, "Is Identical…", [a, b])
    return "the window showed 2 identical files and 1 unique; dropping a third copy from Finder made it 3; Clear emptied it"


def invert(slug):
    f = d.fresh(slug)
    all = [d.write(f / name) for name in ("a.txt", "b.txt", "c.txt", "é.txt")]
    d.write(f / ".hidden")
    on(slug)
    pick(["Invert Selection"], all[:2])
    d.until("the other two selected", lambda: d.selection() == sorted(map(str, all[2:])))
    pick(["Invert Selection"], [all[0]])
    d.until("three selected", lambda: d.selection() == sorted(map(str, all[1:])))
    off(slug, "Invert Selection", [all[0]])
    return "with two of four files selected, exactly the other two became selected; hidden files stayed out"


def symlink_original(slug):
    f = d.fresh(slug)
    target = d.write(f / "deep/target.txt", "x")
    link = f / "link.txt"
    os.symlink("deep/target.txt", link)
    plain = d.write(f / "plain.txt")
    on(slug)
    pick(["Show Original"], [link])
    d.until("the target selected", lambda: d.selection() == [str(target)])
    absent("Show Original", [plain])
    count = lambda: d.titles(rows([link])).count("Show Original")
    shown = count()
    d.ctl("disable", slug)
    d.same("rows after turning it off", count(), shown - 1)
    d.step(f"turned {slug} off: only Finder's own rows stay")
    return "Finder showed deep/target.txt selected; the row is absent for an ordinary file"


def git_repo(slug):
    f = d.fresh(slug)
    repo = f / "repo"
    file = d.write(repo / "docs/a b.md", "x")
    git = ["git", "-C", repo, "-c", "user.name=v", "-c", "user.email=v@example.com"]
    d.sh("git", "init", "-q", repo)
    d.sh(*git, "add", "-A")
    d.sh(*git, "commit", "-qm", "one")
    d.sh(*git, "remote", "add", "origin", "git@github.com:itsthangtran/nitfix.git")
    return repo, file, d.sh(*git, "rev-parse", "HEAD"), d.write(f / "outside.txt")


def git_root(slug):
    repo, file, _, outside = git_repo(slug)
    on(slug)
    pick(["Git: Go to Root"], [file])
    front = 'tell application "Finder" to return POSIX path of (target of front Finder window as alias)'
    d.until("the root in the window", lambda: d.script(front).rstrip("/") == str(repo))
    d.same("window count", d.script('tell application "Finder" to return count of Finder windows'), "1")
    absent("Git: Go to Root", [outside])
    off(slug, "Git: Go to Root", [file])
    return "the same window moved from docs to the repository root; absent outside a repository"


def git_github(slug):
    repo, file, commit, outside = git_repo(slug)
    on(slug)
    pick(["Git: Show on GitHub"], [file])
    wanted = f"https://github.com/itsthangtran/nitfix/blob/{commit}/docs/a%20b.md"
    url = 'tell application "Safari" to return URL of front document'
    d.until("Safari on that page", lambda: d.script(url) == wanted, 40)
    absent("Git: Show on GitHub", [outside])
    d.sh("git", "-C", repo, "remote", "set-url", "origin", "https://gitlab.com/a/b.git")
    absent("Git: Show on GitHub", [file])
    subprocess.run(["killall", "Safari"])
    off(slug, "Git: Show on GitHub", [file])
    return f"Safari opened {wanted}; absent outside a repository and for a GitLab remote"


d.run_cases({
    "finder-menu.copy-path": copy_path,
    "finder-menu.copy-filename": copy_filename,
    "finder-menu.copy-file-url": copy_file_url,
    "finder-menu.copy-markdown-link": copy_markdown_link,
    "finder-menu.copy-contents": copy_contents,
    "finder-menu.copy-checksum": copy_checksum,
    "finder-menu.dimensions": dimensions,
    "finder-menu.file-size": file_size,
    "finder-menu.date-created": date("Created", "202103040517"),
    "finder-menu.date-modified": date("Modified", "202204051628"),
    "finder-menu.date-added": date("Added"),
    "finder-menu.copy-folder-tree": folder_tree,
    "finder-menu.app-bundle-id": bundle_id,
    "finder-menu.app-version": version,
    "finder-menu.app-store-url": app_store_url,
    "finder-menu.app-store-show": app_store_show,
    "finder-menu.scan-qr-code": scan_qr,
    "finder-menu.is-identical": is_identical,
    "finder-menu.is-identical-interactive": compare_window,
    "finder-menu.invert-selection": invert,
    "finder-menu.show-symlink-original": symlink_original,
    "finder-menu.git-root": git_root,
    "finder-menu.git-github": git_github,
}, ME)
