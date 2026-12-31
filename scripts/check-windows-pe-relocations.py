#!/usr/bin/env python3
"""Reject 32-bit absolute relocations in x86-64 executable sections.

Rust 1.101 enables native TLS for x86_64-pc-windows-gnu.  Old GNU linkers can
incorrectly emit IMAGE_REL_BASED_HIGHLOW entries for the displacement in a TLS
instruction.  Windows applies those entries as image-base relocations and changes
the instruction, causing an access violation during startup.  LLD does not have
this problem; this check keeps a bad GNU-linked executable out of the release.

This intentionally uses only the Python standard library so the CI check does
not need another package or a Windows installation.
"""

from __future__ import annotations

import struct
import sys
from pathlib import Path


PE32_PLUS = 0x20B
AMD64 = 0x8664
IMAGE_SCN_MEM_EXECUTE = 0x20000000
IMAGE_REL_BASED_HIGHLOW = 3
BASE_RELOCATION_DIRECTORY = 5


class PEError(ValueError):
    pass


def u16(data: bytes, offset: int) -> int:
    if offset + 2 > len(data):
        raise PEError("truncated 16-bit PE field")
    return struct.unpack_from("<H", data, offset)[0]


def u32(data: bytes, offset: int) -> int:
    if offset + 4 > len(data):
        raise PEError("truncated 32-bit PE field")
    return struct.unpack_from("<I", data, offset)[0]


class Section:
    def __init__(self, data: bytes, offset: int) -> None:
        if offset + 40 > len(data):
            raise PEError("truncated PE section table")
        self.name = data[offset : offset + 8].rstrip(b"\0").decode(
            "ascii", errors="replace"
        )
        self.virtual_size = u32(data, offset + 8)
        self.virtual_address = u32(data, offset + 12)
        self.raw_size = u32(data, offset + 16)
        self.raw_offset = u32(data, offset + 20)
        self.characteristics = u32(data, offset + 36)
        self.end = self.virtual_address + max(self.virtual_size, self.raw_size)

    @property
    def executable(self) -> bool:
        return bool(self.characteristics & IMAGE_SCN_MEM_EXECUTE)


class PEImage:
    def __init__(self, data: bytes) -> None:
        self.data = data
        if len(data) < 64 or data[:2] != b"MZ":
            raise PEError("not a DOS/PE executable")
        pe = u32(data, 0x3C)
        if pe + 24 > len(data) or data[pe : pe + 4] != b"PE\0\0":
            raise PEError("missing PE signature")
        coff = pe + 4
        if u16(data, coff) != AMD64:
            raise PEError("expected an AMD64 executable")
        section_count = u16(data, coff + 2)
        optional_size = u16(data, coff + 16)
        optional = coff + 20
        if optional + optional_size > len(data) or optional_size < 112:
            raise PEError("truncated optional header")
        if u16(data, optional) != PE32_PLUS:
            raise PEError("expected a PE32+ executable")
        directory_count = u32(data, optional + 108)
        if directory_count <= BASE_RELOCATION_DIRECTORY:
            self.relocation_rva = 0
            self.relocation_size = 0
        else:
            directory = optional + 112 + BASE_RELOCATION_DIRECTORY * 8
            self.relocation_rva = u32(data, directory)
            self.relocation_size = u32(data, directory + 4)
        self.sections = [
            Section(data, optional + optional_size + i * 40)
            for i in range(section_count)
        ]

    def section_for(self, rva: int) -> Section | None:
        for section in self.sections:
            if section.virtual_address <= rva < section.end:
                return section
        return None

    def read_rva(self, rva: int, size: int) -> bytes:
        result = bytearray()
        while size:
            section = self.section_for(rva)
            if section is None:
                raise PEError(f"RVA 0x{rva:x} is outside all sections")
            delta = rva - section.virtual_address
            if delta >= section.raw_size:
                raise PEError(f"RVA 0x{rva:x} has no file-backed data")
            count = min(size, section.raw_size - delta)
            start = section.raw_offset + delta
            if start + count > len(self.data):
                raise PEError("section data extends beyond the file")
            result.extend(self.data[start : start + count])
            rva += count
            size -= count
        return bytes(result)

    def executable_highlow_relocations(self) -> tuple[int, list[tuple[int, str]]]:
        if not self.relocation_rva or not self.relocation_size:
            return 0, []
        if self.relocation_size > len(self.data) * 4:
            raise PEError("unreasonable base-relocation directory size")
        directory = self.read_rva(self.relocation_rva, self.relocation_size)
        position = 0
        total = 0
        bad: list[tuple[int, str]] = []
        while position < len(directory):
            if len(directory) - position < 8:
                if any(directory[position:]):
                    raise PEError("truncated base-relocation block header")
                break
            page_rva, block_size = struct.unpack_from("<II", directory, position)
            if block_size < 8 or block_size % 2 or position + block_size > len(directory):
                raise PEError(f"invalid base-relocation block at 0x{position:x}")
            for entry_at in range(position + 8, position + block_size, 2):
                entry = u16(directory, entry_at)
                relocation_type = entry >> 12
                if relocation_type == 0:
                    continue
                total += 1
                if relocation_type != IMAGE_REL_BASED_HIGHLOW:
                    continue
                target = page_rva + (entry & 0xFFF)
                section = self.section_for(target)
                if section is not None and section.executable:
                    bad.append((target, section.name))
            position += block_size
        return total, bad


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(f"usage: {argv[0]} WINDOWS_EXE", file=sys.stderr)
        return 2
    try:
        image = PEImage(Path(argv[1]).read_bytes())
        total, bad = image.executable_highlow_relocations()
    except (OSError, PEError, struct.error) as error:
        print(f"ERROR: cannot inspect {argv[1]}: {error}", file=sys.stderr)
        return 2
    if bad:
        print(
            f"ERROR: {len(bad)} HIGHLOW relocation(s) target executable code; "
            "Windows can corrupt TLS instructions during ASLR.",
            file=sys.stderr,
        )
        for rva, section in bad[:40]:
            print(f"  {section}!0x{rva:x}", file=sys.stderr)
        return 1
    print(
        f"OK: no HIGHLOW relocations in executable sections "
        f"({total} base relocations checked)."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
