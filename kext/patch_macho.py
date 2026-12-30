#!/usr/bin/env python3
"""Patch ld64.lld's MH_BUNDLE output into an x86_64 MH_KEXT_BUNDLE.

lld 22.x ignores -kext's file type request and emits MH_BUNDLE (8).  PureDarwin
kextload requires MH_KEXT_BUNDLE (0xb), so update the 32-bit filetype field in
the Mach-O header and verify the result.  This does not touch code or symbols.
"""

import struct
import sys

MH_MAGIC_64 = 0xFEEDFACF
CPU_TYPE_X86_64 = 0x01000007
MH_BUNDLE = 8
MH_KEXT_BUNDLE = 0xB


def main() -> int:
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} <kext-binary>", file=sys.stderr)
        return 2
    path = sys.argv[1]
    with open(path, "rb") as fh:
        data = bytearray(fh.read())
    if len(data) < 32:
        print(f"{path}: too small to be Mach-O", file=sys.stderr)
        return 1
    magic, cputype, _cpusub, filetype = struct.unpack_from("<IIII", data, 0)
    if magic != MH_MAGIC_64:
        print(f"{path}: not a 64-bit little-endian Mach-O", file=sys.stderr)
        return 1
    if cputype != CPU_TYPE_X86_64:
        print(f"{path}: cputype 0x{cputype:x} is not x86_64", file=sys.stderr)
        return 1
    if filetype not in (MH_BUNDLE, MH_KEXT_BUNDLE):
        print(f"{path}: unexpected filetype {filetype}", file=sys.stderr)
        return 1
    if filetype == MH_BUNDLE:
        struct.pack_into("<I", data, 12, MH_KEXT_BUNDLE)
        with open(path, "wb") as fh:
            fh.write(data)
    print(f"{path}: MH_KEXT_BUNDLE x86_64")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
