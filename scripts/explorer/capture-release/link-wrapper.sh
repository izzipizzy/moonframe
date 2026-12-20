#!/bin/bash
# ThinLTO emits thousands of objects. Use the existing macOS file-list linker.
set -eu
case " $* " in
  *" --test "*) exec "$@" -C "linker=$MF_CAPTURE_LINKER" ;;
  *) exec "$@" ;;
esac
