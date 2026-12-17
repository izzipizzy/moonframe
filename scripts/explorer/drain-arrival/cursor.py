from ctypes import *
from pathlib import Path
import subprocess
import sys
if not subprocess.check_output(["sysctl", "-n", "hw.model"]).startswith(b"VirtualMac"):
    raise SystemExit("Dedicated guest required")
class Point(Structure):
    _fields_ = [("x", c_double), ("y", c_double)]
cg = CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")
cg.CGEventCreate.restype = c_void_p
cg.CGEventGetLocation.argtypes = [c_void_p]
cg.CGEventGetLocation.restype = Point
def position():
    pt = cg.CGEventGetLocation(cg.CGEventCreate(None))
    return pt.x, pt.y
saved = Path("cursor")
if sys.argv[1] == "save":
    with saved.open("x") as out:
        print(*position(), file=out)
elif sys.argv[1] == "restore":
    expected = tuple(map(float, saved.read_text().split()))
    if cg.CGWarpMouseCursorPosition(Point(*expected)) or position() != expected:
        raise ValueError("cursor restoration")
    print("pointer restored")
else:
    raise ValueError("save or restore")
