#!/usr/bin/env python3
"""Ad-hoc sign a Mach-O with XML entitlements matching PureDarwin's ldid layout."""
import hashlib, struct, sys

CSMAGIC_EMBEDDED_SIGNATURE = 0xfade0cc0
CSMAGIC_CODEDIRECTORY = 0xfade0c02
CSMAGIC_EMBEDDED_ENTITLEMENTS = 0xfade7171
CSSLOT_CODEDIRECTORY = 0
CSSLOT_ENTITLEMENTS = 5

def align8(n): return (n + 7) & ~7

def sign(path, entitlements_path, out_path):
    data = bytearray(open(path, 'rb').read())
    ncmds = struct.unpack_from('<I', data, 16)[0]
    off = 32
    sig_lc = None
    for _ in range(ncmds):
        cmd, cmdsize = struct.unpack_from('<II', data, off)
        if cmd == 0x1d:  # LC_CODE_SIGNATURE
            sig_lc = off
        off += cmdsize
    if sig_lc is None:
        raise SystemExit('no LC_CODE_SIGNATURE; link with -adhoc_codesign')
    dataoff, datasize = struct.unpack_from('<II', data, sig_lc + 8)
    old_sb = bytes(data[dataoff:dataoff + datasize])
    magic, length, count = struct.unpack_from('>III', old_sb, 0)
    if magic != CSMAGIC_EMBEDDED_SIGNATURE:
        raise SystemExit('bad superblob')
    cd_off = None
    for i in range(count):
        t, o = struct.unpack_from('>II', old_sb, 12 + i*8)
        if t == CSSLOT_CODEDIRECTORY:
            cd_off = o
    if cd_off is None:
        raise SystemExit('no code directory')
    old_cd = old_sb[cd_off:]
    magic, cd_len, version, flags, hash_off, ident_off, nspecial, ncode, codelimit = struct.unpack_from('>IIIIIIIII', old_cd, 0)
    if magic != CSMAGIC_CODEDIRECTORY:
        raise SystemExit('bad code directory')
    hash_size, hash_type, platform, page_size, spare2 = struct.unpack_from('>BBBB I', old_cd, 36)
    if hash_type != 2 or hash_size != 32:
        raise SystemExit('only SHA-256 supported')
    header = old_cd[:88]
    old_ident = old_cd[ident_off:hash_off]
    # strip old special slots (if any) and keep identifier bytes up to hash area
    # old special slots sit directly before hash_off; lld has nspecial=0
    ident_end = hash_off - nspecial * hash_size
    ident_bytes = old_cd[ident_off:ident_end]
    if not ident_bytes.endswith(b'\0'):
        raise SystemExit('identifier not NUL-terminated')
    ent_xml = open(entitlements_path, 'rb').read()
    ent_blob = struct.pack('>II', CSMAGIC_EMBEDDED_ENTITLEMENTS, 8 + len(ent_xml)) + ent_xml
    ent_hash = hashlib.sha256(ent_blob).digest()
    # Build new CodeDirectory: 88-byte header, ident, 5 special slots, code hashes.
    nspecial = 5
    pre_special = align8(88 + len(ident_bytes))
    new_hash_off = pre_special + nspecial * hash_size
    cd = bytearray(header)
    struct.pack_into('>III', cd, 16, new_hash_off, 88, nspecial)
    cd += ident_bytes
    cd += b'\0' * (pre_special - len(cd))
    # special slots slot5 first (at hash_off - 5*size)
    cd += ent_hash + b'\0' * ((nspecial - 1) * hash_size)
    # code page hashes
    page = 1 << page_size
    for i in range(ncode):
        chunk = bytes(data[i*page:min((i+1)*page, codelimit)])
        cd += hashlib.sha256(chunk).digest()
    struct.pack_into('>I', cd, 4, len(cd))
    # Build SuperBlob
    idx_size = 12 + 2 * 8
    cd_start = (idx_size + 7) & ~7
    ent_start = cd_start + len(cd)
    sb = bytearray()
    sb += struct.pack('>III', CSMAGIC_EMBEDDED_SIGNATURE, 0, 2)
    sb += struct.pack('>II', CSSLOT_CODEDIRECTORY, cd_start)
    sb += struct.pack('>II', CSSLOT_ENTITLEMENTS, ent_start)
    sb += b'\0' * (cd_start - len(sb))
    sb += cd
    sb += ent_blob
    struct.pack_into('>I', sb, 4, len(sb))
    # LC_CODE_SIGNATURE lives in the first page, so its final datasize must be
    # written before computing page hashes (changing it after signing breaks page 0).
    struct.pack_into('<II', data, sig_lc + 8, dataoff, len(sb))
    hash_pos = new_hash_off
    for i in range(ncode):
        chunk = bytes(data[i*page:min((i+1)*page, codelimit)])
        off = cd_start + hash_pos
        sb[off:off + hash_size] = hashlib.sha256(chunk).digest()
        hash_pos += hash_size
    out = bytearray(bytes(data[:dataoff]) + bytes(sb))
    open(out_path, 'wb').write(out)
    print(f'signed {out_path}: sig {dataoff}+{len(sb)} cd {len(cd)} ent {len(ent_blob)}')

if __name__ == '__main__':
    sign(sys.argv[1], sys.argv[2], sys.argv[3])
