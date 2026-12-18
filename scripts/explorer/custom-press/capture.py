#!/usr/bin/env python3
"""Capture only the GPUI rustc command line for subsequent isolated builds."""
import json
import os
from pathlib import Path
import sys

if "--crate-name" in sys.argv and sys.argv[sys.argv.index("--crate-name") + 1] == "gpui":
    keep = {k: v for k, v in os.environ.items()
            if k in {"CARGO_MANIFEST_DIR", "OUT_DIR", "CARGO_PKG_VERSION", "CARGO_PKG_NAME"}}
    Path(os.environ["GP_CAPTURE"]).write_text(json.dumps([sys.argv[1:], keep]))
os.execvp(sys.argv[1], sys.argv[1:])
