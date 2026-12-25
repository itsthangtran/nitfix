"""Puts a shortcut into the Shortcuts app that copies the names of the files it gets."""
import json, plistlib, subprocess, time

import drive as d

NAME = "Nitfix Check"


def listed():
    return NAME in d.sh("shortcuts", "list", check=False).splitlines()


def install():
    if listed():
        return
    text = lambda name, output: {"Value": {"Type": "ActionOutput", "OutputName": name, "OutputUUID": output}, "WFSerializationType": "WFTextTokenAttachment"}
    names, joined = "11111111-1111-4111-8111-111111111111", "22222222-2222-4222-8222-222222222222"
    actions = [
        ("getitemname", {"UUID": names, "WFInput": {"Value": {"Type": "ExtensionInput"}, "WFSerializationType": "WFTextTokenAttachment"}}),
        ("text.combine", {"UUID": joined, "WFTextSeparator": "New Lines", "text": text("Name", names)}),
        ("setclipboard", {"WFInput": text("Combined Text", joined)}),
    ]
    flow = {
        "WFWorkflowActions": [{"WFWorkflowActionIdentifier": f"is.workflow.actions.{name}", "WFWorkflowActionParameters": options} for name, options in actions],
        "WFWorkflowClientVersion": "2607.0.4",
        "WFWorkflowMinimumClientVersion": 900,
        "WFWorkflowMinimumClientVersionString": "900",
        "WFWorkflowIcon": {"WFWorkflowIconStartColor": 463140863, "WFWorkflowIconGlyphNumber": 59511},
        "WFWorkflowImportQuestions": [],
        "WFWorkflowInputContentItemClasses": ["WFGenericFileContentItem", "WFStringContentItem"],
        "WFWorkflowTypes": [],
        "WFWorkflowHasShortcutInputVariables": True,
    }
    folder = d.fresh("shortcut")
    plain, signed = folder / "plain.shortcut", folder / f"{NAME}.shortcut"
    plain.write_bytes(plistlib.dumps(flow, fmt=plistlib.FMT_BINARY))
    d.sh("shortcuts", "sign", "--mode", "anyone", "--input", plain, "--output", signed)
    d.sh("open", signed)
    d.until("the import window", lambda: "Add Shortcut" in d.ui("texts", "Shortcuts", check=False), 40)
    d.ui("press", "Shortcuts", "Add Shortcut", "AXButton")
    d.until("the shortcut", listed, 20)
    subprocess.run(["killall", "Shortcuts"], capture_output=True)
