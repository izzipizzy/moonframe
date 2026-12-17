"""Balanced orders for five fresh processes per block. Supply the first and last block."""
import sys

ARMS = ("gpui", "rune", "defer", "control", "instant")


def order(block):
    if block not in range(10):
        raise ValueError("Use block 0 through 9")
    sequence = [ARMS[(i + block % 5) % len(ARMS)] for i in (0, 1, 4, 2, 3)]
    return sequence if block < 5 else sequence[::-1]


if __name__ == "__main__":
    first, last = map(int, sys.argv[1:])
    for block in range(first, last + 1):
        print(*order(block))
