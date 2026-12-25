#!/usr/bin/env python3
"""Adds shortcuts to the Shortcuts library of a VM.

Shortcuts files need an Apple signature, so this writes the library's database directly.
usage: make.py <spec.json>   spec: {"name": [{"action": "GetKeepAwake", "args": {...}}, ...]}
"input" as an argument value stands for the shortcut's input and "previous" for the result of the action before. Prints the identifier of each shortcut as JSON.
"""
import json, os, plistlib, sqlite3, sys, time, uuid

APP = "io.github.itsthangtran.nitfix"
DB = os.path.expanduser("~/Library/Shortcuts/Shortcuts.sqlite")
INPUT = {"Value": {"Type": "ExtensionInput"}, "WFSerializationType": "WFTextTokenAttachment"}


def step(entry, previous=None):
    name = entry["action"]
    before = {"Value": {"OutputName": "Result", "OutputUUID": previous, "Type": "ActionOutput"},
              "WFSerializationType": "WFTextTokenAttachment"}
    special = {"input": INPUT, "previous": before}
    args = {key: special.get(value, value) if isinstance(value, str) else value for key, value in entry.get("args", {}).items()}
    args["UUID"] = str(uuid.uuid4()).upper()
    if name.startswith("is.workflow"):
        return {"WFWorkflowActionIdentifier": name, "WFWorkflowActionParameters": args}
    bundle, app = entry.get("bundle", APP), entry.get("app", "Nitfix")
    args["AppIntentDescriptor"] = {
        "AppIntentIdentifier": name, "BundleIdentifier": bundle, "Name": app, "TeamIdentifier": "0000000000"}
    return {"WFWorkflowActionIdentifier": f"{bundle}.{name}", "WFWorkflowActionParameters": args}


def finish(steps):
    """Ends with an Output step, so `shortcuts run` prints the last action's result."""
    last = steps[-1]["WFWorkflowActionParameters"]["UUID"]
    output = {"Value": {"attachmentsByRange": {"{0, 1}": {
        "OutputName": "Result", "OutputUUID": last, "Type": "ActionOutput"}}, "string": "\ufffc"},
        "WFSerializationType": "WFTextTokenString"}
    return steps + [{"WFWorkflowActionIdentifier": "is.workflow.actions.output",
                     "WFWorkflowActionParameters": {"WFOutput": output}}]


def main():
    db = sqlite3.connect(DB, timeout=20)
    for count in range(1, 12):
        db.create_function("NSCoreDataDATriggerInsertUpdatedAffectedObjectValue", count, lambda *_: 0)
        db.create_function("NSCoreDataDATriggerUpdatedAffectedObjectValue", count, lambda *_: 0)
    columns = {row[1] for row in db.execute("PRAGMA table_info(ZSHORTCUT)")}
    entity = dict(db.execute("SELECT Z_NAME, Z_ENT FROM Z_PRIMARYKEY"))

    def key(name):
        db.execute("UPDATE Z_PRIMARYKEY SET Z_MAX = Z_MAX + 1 WHERE Z_NAME = ?", (name,))
        return db.execute("SELECT Z_MAX FROM Z_PRIMARYKEY WHERE Z_NAME = ?", (name,)).fetchone()[0]

    def insert(table, values):
        names = ", ".join(values)
        db.execute(f"INSERT INTO {table} ({names}) VALUES ({', '.join('?' * len(values))})", list(values.values()))

    now = time.time() - 978307200
    made = {}
    with db:
        db.execute("DELETE FROM ZSHORTCUT WHERE ZNAME LIKE 'nf-%'")
        for name, entries in json.load(open(sys.argv[1])).items():
            steps = []
            for entry in entries:
                steps.append(step(entry, steps[-1]["WFWorkflowActionParameters"]["UUID"] if steps else None))
            if entries[-1].get("returns", True):
                steps = finish(steps)
            made[name] = str(uuid.uuid4()).upper()
            shortcut, actions, icon = key("Shortcut"), key("ShortcutActions"), key("ShortcutIcon")
            insert("ZSHORTCUTICON", {"Z_PK": icon, "Z_ENT": entity["ShortcutIcon"], "Z_OPT": 1, "ZWORKFLOW": shortcut,
                                     "ZBACKGROUNDCOLORVALUE": 463140863, "ZGLYPHNUMBER": 61440})
            insert("ZSHORTCUTACTIONS", {"Z_PK": actions, "Z_ENT": entity["ShortcutActions"], "Z_OPT": 1,
                                        "ZSHORTCUT": shortcut, "ZDATA": plistlib.dumps(steps, fmt=plistlib.FMT_BINARY)})
            values = {
                "Z_PK": shortcut, "Z_ENT": entity["Shortcut"], "Z_OPT": 1, "ZNAME": name, "ZACTIONS": actions,
                "ZICON": icon, "ZACTIONCOUNT": len(steps), "ZWORKFLOWID": made[name],
                "ZCREATIONDATE": now, "ZMODIFICATIONDATE": now, "ZHASOUTPUTACTION": 1,
                "ZHASSHORTCUTINPUTVARIABLES": int(any("input" in e.get("args", {}).values() for e in entries)),
                "ZTOMBSTONED": 0, "ZHIDDENFROMLIBRARYANDSYNC": 0, "ZHIDDENFROMWIDGET": 0,
                "ZLASTSYNCEDHASH": 0,
                "ZLASTMIGRATEDCLIENTVERSION": "5206.0.6.501", "ZLASTSAVEDONDEVICENAME": "vm",
                # Shortcuts leaves out rows where one of these is missing.
                "ZDISABLEDONLOCKSCREEN": 0, "ZHASOUTPUTFALLBACK": 0, "ZHASUSERPROVIDEDNAMEORICON": 1,
                "ZMODIFIEDUSINGDAS": 0, "ZRECEIVESINPUTFROMSEARCH": 0, "ZRECEIVESONSCREENCONTENT": 0,
                "ZREMOTEQUARANTINESTATUSVALUE": 0, "ZSHOULDAUTOUPDATEASSOCIATEDAPPBUNDLEIDENTIFIER": 1,
                "ZSHOWINSEARCH": 1, "ZOUTPUTCLASSESDATA": plistlib.dumps([], fmt=plistlib.FMT_BINARY),
                "ZINPUTCLASSESDATA": plistlib.dumps(["WFGenericFileContentItem", "WFFolderContentItem"], fmt=plistlib.FMT_BINARY),
                "ZIMPORTQUESTIONSDATA": plistlib.dumps([], fmt=plistlib.FMT_BINARY),
            }
            insert("ZSHORTCUT", {name: value for name, value in values.items() if name in columns})
    print(json.dumps(made))


main()
