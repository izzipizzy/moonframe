set -euo pipefail
[[ $(sysctl -n hw.model) == VirtualMac* ]]
clang -Wall -Wextra -Werror -O2 -dynamiclib -framework AppKit -framework QuartzCore Receipt.m -o Receipt.dylib
clang -Wall -Wextra -Werror -Wno-deprecated-declarations -O2 -dynamiclib -framework AppKit -framework QuartzCore -framework CoreVideo -fobjc-arc -framework Metal Observe.m -o Restart.dylib
swiftc -O -D PIXEL -parse-as-library gesture.swift stamps.swift -o gesture
shasum -a 256 Receipt.dylib Restart.dylib gesture

