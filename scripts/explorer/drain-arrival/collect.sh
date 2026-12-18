set -eo pipefail
find toolbox -type f |LC_ALL=C sort |xargs shasum -a 256 | shasum -a 256 > toolbox.sha256
shasum -a 256 rune-*-parallel app/main.luau app/providers/searcher/* *.py *.sh *.m *.swift *.dylib gesture guest.txt toolbox.sha256 *.jsonl > guest.sha256
shasum -a 256 -c guest.sha256 | tail -6
COPYFILE_DISABLE=1 tar -czf results.tgz guest.sha256 guest.txt toolbox.sha256 *.jsonl
