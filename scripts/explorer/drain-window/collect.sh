# Inside the private guest after both batches.
set -euo pipefail
[[ $(sysctl -n hw.model) == VirtualMac* ]]
shasum -a 256 rune-{base,candidate}-parallel app/main.luau *.py *.sh *.m *.swift *.dylib gesture *.jsonl > guest.sha256
shasum -a 256 -c guest.sha256
COPYFILE_DISABLE=1 tar -czf results.tgz guest.sha256 *.jsonl
