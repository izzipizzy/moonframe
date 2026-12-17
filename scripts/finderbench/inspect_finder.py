"""Print a static Finder evidence index. See plans/cabinet-finder.md.

Reads the installed system bundle only. Never unarchives objects into AppKit.
Requires Python 3.10+ and Apple otool with arm64e Objective-C stub support.
"""

import argparse
import hashlib
import plistlib
import re
import struct
import subprocess
from io import BytesIO
from pathlib import Path

CONTENTS = Path("/System/Library/CoreServices/Finder.app/Contents")
BINARY = CONTENTS / "MacOS/Finder"
MENU = CONTENTS / "Resources/Base.lproj/MenuBar.nib"


def read_menu(data):
    """Read the indexed object graph in this compiled MenuBar.nib format."""
    stream = BytesIO(data)
    magic, major, minor, count, objects, nkeys, keys, nvals, values, ntypes, types = (
        struct.unpack("<10s10I", stream.read(50))
    )
    if (magic, major, minor) != (b"NIBArchive", 1, 10):
        raise ValueError("Unexpected MenuBar.nib format")

    def number():
        # NIBArchive sets the high bit on the last byte.
        result = 0
        for shift in range(0, 35, 7):
            byte = stream.read(1)[0]
            result |= (byte & 127) << shift
            if byte & 128:
                return result
        raise ValueError("Invalid NIB integer")

    def value():
        tag = stream.read(1)[0]
        if tag == 8:
            return stream.read(number())
        if tag in (4, 5, 9):
            return {4: True, 5: False, 9: None}[tag]
        # Object references (10) stay as indices. Only dereference known keys.
        fmt = "<" + {0: "B", 1: "H", 2: "I", 3: "Q", 6: "f", 7: "d", 10: "I"}[tag]
        return struct.unpack(fmt, stream.read(struct.calcsize(fmt)))[0]

    stream.seek(types)
    classes = []
    for _ in range(ntypes):
        size = number()
        stream.read(number() * 4)
        classes.append(stream.read(size).rstrip(b"\0").decode())
    stream.seek(keys)
    names = [stream.read(number()).decode() for _ in range(nkeys)]
    if stream.tell() != values:
        raise ValueError("Invalid NIB key table")
    fields = [(names[number()], value()) for _ in range(nvals)]
    if stream.tell() != types:
        raise ValueError("Invalid NIB value table")
    stream.seek(objects)
    graph = []
    for _ in range(count):
        cls, first, length = number(), number(), number()
        graph.append((classes[cls], fields[first:first + length]))
    if stream.tell() != keys:
        raise ValueError("Invalid NIB object table")
    return graph


def menu_rows(graph):
    def prop(index, key):
        return dict(graph[index][1]).get(key)

    def label(index, key):
        ref = prop(index, key)
        return prop(ref, "NS.bytes").decode() if ref is not None else ""

    actions = {
        prop(i, "NSSource"): label(i, "NSLabel")
        for i, (cls, _) in enumerate(graph) if cls == "NSNibControlConnector"
    }
    for i, (cls, _) in enumerate(graph):
        if cls != "NSMenu":
            continue
        for field, item in graph[prop(i, "NSMenuItems")][1]:
            if field != "UINibEncoderEmptyKey" or item not in actions:
                continue
            key = label(item, "NSKeyEquiv").encode("unicode_escape").decode()
            mask = prop(item, "NSKeyEquivModMask")
            yield ("menu", str(item), label(i, "NSTitle"), actions[item],
                   key or "<none>", hex(mask) if mask is not None else "<none>")


def section(text, name):
    return text.split(name + ") section\n", 1)[1].split("Contents of (", 1)[0]


def methods(metadata, refs):
    """Resolve relative method entries via their selector reference slots."""
    owner = selector = None
    for line in section(metadata, "__objc_classlist").splitlines():
        if match := re.fullmatch(r"        name +0x\w+ (\S+)", line):
            owner = match[1]
        elif match := re.fullmatch(r"            name +0x\w+ \((0x\w+)\)", line):
            selector = refs.get(int(match[1], 16))
        elif match := re.fullmatch(r"            imp +0x\w+ \((0x\w+)\)", line):
            if owner and selector:
                yield "method", match[1], owner, selector
            selector = None


def message_stubs(dump, refs):
    # Finder 1865 uses 32-byte stubs. ADRP x1, page followed by
    # LDR x1, [x1, #offset] loads the selector for the dispatch.
    lines = section(dump, "__objc_stubs").splitlines()
    for line in lines[::2]:
        pc, adrp, ldr, *_ = (int(word, 16) for word in line.split())
        if adrp & 0x9F00001F != 0x90000001 or ldr & 0xFFC003FF != 0xF9400021:
            raise ValueError(f"Unexpected Objective-C stub at {pc:#x}")
        pages = ((adrp >> 5) & 0x7FFFF) << 2 | ((adrp >> 29) & 3)
        if pages & (1 << 20):
            pages -= 1 << 21
        slot = (pc & ~4095) + pages * 4096 + ((ldr >> 10) & 4095) * 8
        yield hex(pc), refs[slot]


def binary_rows(arch):
    def otool(*args):
        return ["otool", "-arch", arch, *args, str(BINARY)]

    headers = subprocess.check_output(otool("-l"), text=True)
    info = headers.split("sectname __objc_selrefs\n", 1)[1].split("offset", 1)[0].split()
    base = int(info[info.index("addr") + 1], 16)
    size = int(info[info.index("size") + 1], 16)
    metadata = subprocess.check_output(otool("-ov"), text=True)
    lines = section(metadata, "__objc_selrefs").splitlines()
    if len(lines) * 8 != size:
        raise ValueError("Incomplete selector table")
    refs = {base + i * 8: line.split()[1] for i, line in enumerate(lines)}
    yield from methods(metadata, refs)
    dump = subprocess.check_output(otool("-s", "__TEXT", "__objc_stubs"), text=True)
    stubs = dict(message_stubs(dump, refs))
    with subprocess.Popen(otool("-tvV"), stdout=subprocess.PIPE, text=True) as proc:
        for line in proc.stdout:
            if "\tbl\t" not in line and "\tb\t" not in line:
                continue
            address, opcode, target, *rest = line.split()
            if target in stubs:
                yield "send", hex(int(address, 16)), opcode, stubs[target]
            elif rest[:4] == [";", "symbol", "stub", "for:"]:
                yield "import", hex(int(address, 16)), opcode, rest[4]
        if proc.wait():
            raise subprocess.CalledProcessError(proc.returncode, proc.args)


# Focus the checked-in index on the workflows discussed in the field notes.
FOCUS = {
    "method": re.compile(
        r"shouldDelayNextPreviewPane|^previewPaneDisplayDelay$|^leftButtonIsSkipButton$|"
        r"^showKeepBothByDefault$|^historyEntryForTargetPath:|^setPendingNodesToSelect:|"
        r"^saveScrollPosition$|^loadCustomViewStyle$|^columnPropertiesInOrder$|"
        r"^filteredSortedCompletionNodesAndNames$|^receivePromiseDrag:|^waitForPromisedNodesAsync$|"
        r"^formatPathnameForNode:|^springLoadingActivated:|shouldTypeSelectForEvent:|"
        r"^cmd(DownloadNow|RemoveDownload|Pin):|^updateDropOnNode:|^setCancelButtonFunctor:$|"
        r"^handleMoveToTrashOrPutBackCommand:|^setNeedToReselectNode:|^cmdRestoreTo:|"
        r"^browser:sizeToFitWidthOfColumn:|^outlineView:typeSelectStringForTableColumn:"
    ),
    "send": re.compile(
        r"^(shouldDelayNextPreviewPane|previewPaneDisplayDelay$|delayNextPreviewPaneRetarget$|"
        r"generateBestRepresentationForRequest:|cancelRequest:$|synchronousGenerateThumbnail|"
        r"initWith(FileAtURL|FPItem):size:scale:representationTypes:|coordinateReadingItemAtURL:|"
        r"readObjectsForClasses:|invalidateThumbnailForKeyNodes:|localizedStandardCompare:|"
        r"leftButtonIsHiddenHint$|optionKeyDown$|showKeepBothByDefault$|leftButtonIsSkipButton$)"
    ),
    "import": re.compile(
        r"^_(MDQuery(Create|Execute|SetSearchScope|Stop)|FSEventStream(Create|SetDispatchQueue)|"
        r"Node(DSCreateOperation_v2|CancelOperation|CopyOriginalPath|CopyResumableCopySourcePath|"
        r"AbortResumableCopy|NewEventQueueWithTickleBlock|EventGetNextEvent|InlineProgressCancel))$"
    ),
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--arch", choices=["arm64e", "arm64e.x1"], default="arm64e")
    parser.add_argument("--all", action="store_true", help="Include unfiltered binary rows")
    args = parser.parse_args()
    version = plistlib.loads((CONTENTS / "version.plist").read_bytes())
    menu = MENU.read_bytes()
    print("# Finder", version["CFBundleShortVersionString"], version["CFBundleVersion"], args.arch)
    print("# universal sha256", hashlib.sha256(BINARY.read_bytes()).hexdigest())
    print("# MenuBar.nib sha256", hashlib.sha256(menu).hexdigest())
    print("# menu\tobject\tparent\taction\tkey\tmodifier_mask")
    for row in menu_rows(read_menu(menu)):
        print("\t".join(row))
    print("# kind\taddress\tclass_or_branch\tselector_or_symbol")
    seen = set()
    for row in binary_rows(args.arch):
        if args.all or FOCUS[row[0]].search(row[3]):
            print("\t".join(row))
            seen.add(row[0])
    if seen != FOCUS.keys():
        raise ValueError("Missing evidence category, check otool output")


if __name__ == "__main__":
    main()
