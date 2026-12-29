"""Run OF_ADV3.EXE's expression evaluator (FUN_004051e3) under Unicorn.

Usage: python adv3_expr_oracle.py <OF_ADV3.EXE>  < cases  > results

Each input line is a case:  <expression hex> <variant> <seed>
Each output line is:        <return> <value> <error> <seed after>

* <return>: what FUN_004051e3 returns (0, 1 after a division/modulo by zero
  or a parenthesis, -1 when the string is malformed). The VM ignores it.
* <value>: the result it stores for the VM (`*param_2`), signed.
* <error>: DAT_0047b7b0 after the call (0 when nothing was reported).
* <seed after>: the random generator's state (DAT_004546d0), unsigned.

The engine's own code runs for the evaluator, the tokenizer (FUN_00412d5e),
the value reader (FUN_004058f4), atoi, abs, the random generator
(FUN_00412284) and the stack reader (FUN_00404fee). Only these are replaced:

* the KERNEL32/USER32 string functions it imports (lstrcpyA, lstrcatA,
  lstrlenA, lstrcmpA, wsprintfA with "%d ");
* the debug log FUN_0044016a (it only writes to a log file);
* vm_operand_get (0x405095): it masks the operand to 16 bits, as the engine
  does, and returns `variable(operand, variant)` below.

`variable` and `stack_entry` must match the machine in
engines/overflow-adv3/tests/expressions_engine.rs.
"""

import struct
import sys

import pefile
from unicorn import UC_ARCH_X86, UC_MODE_32, Uc, UcError, UC_HOOK_CODE
from unicorn.x86_const import (
    UC_X86_REG_EAX,
    UC_X86_REG_EIP,
    UC_X86_REG_ESP,
)

EVALUATE = 0x4051E3
VM_OPERAND_GET = 0x405095
DEBUG_LOG = 0x44016A
ERROR_CODE = 0x47B7B0
SEED = 0x4546D0
STACK_BASE_PTR = 0x47899C
STACK_DEPTH = 0x4789A0

IAT = {
    0x44A140: ("lstrcpyA", 2),
    0x44A204: ("lstrcatA", 2),
    0x44A138: ("lstrlenA", 1),
    0x44A134: ("lstrcmpA", 2),
    0x44A330: ("wsprintfA", 0),  # cdecl
}

STUBS = 0x70000000
CPU_STACK = 0x00100000
CPU_STACK_SIZE = 0x00100000
VM_STACK = 0x00300000
VM_DEPTH = 16
INPUT = 0x00400000 - 0x10000  # expression text, below the image
RESULT = INPUT + 0x8000
END = 0x6FFFFFF0  # return address that stops the run


def variable(operand, variant):
    """The value of a variable, as both sides model it. Variants 5 and up
    give every variable the value `variant - 5`."""
    if variant >= 5:
        return variant - 5
    if variant == 0:
        return 0
    if variant == 1:
        return 1
    if variant == 2:
        return (operand * 7 + 3) % 5
    if variant == 3:
        return (operand * 40503 + 12345) & 0xFFFF
    return ((operand * 40503 + 12345) & 0xFFFF) - 32768


def stack_entry(from_top, variant):
    """The first word of stack entry `from_top` (1 is the top)."""
    if variant >= 5:
        return (0xABCD0000 | ((variant - 5) & 0xFFFF)) & 0xFFFFFFFF
    return (0xABCD0000 | ((from_top * 5 + variant) % 7)) & 0xFFFFFFFF


def to_signed(v):
    return v - (1 << 32) if v & 0x80000000 else v


class Oracle:
    def __init__(self, exe):
        pe = pefile.PE(exe)
        base = pe.OPTIONAL_HEADER.ImageBase
        size = (pe.OPTIONAL_HEADER.SizeOfImage + 0xFFF) & ~0xFFF
        self.uc = uc = Uc(UC_ARCH_X86, UC_MODE_32)
        uc.mem_map(base, size)
        uc.mem_write(base, pe.header[: pe.OPTIONAL_HEADER.SizeOfHeaders])
        for s in pe.sections:
            data = s.get_data()
            uc.mem_write(base + s.VirtualAddress, data[: max(s.Misc_VirtualSize, 0) or len(data)])
        uc.mem_map(STUBS, 0x1000)
        uc.mem_write(STUBS, b"\xc3" * 0x1000)
        uc.mem_map(CPU_STACK, CPU_STACK_SIZE)
        uc.mem_map(VM_STACK, 0x1000)
        uc.mem_map(INPUT, 0x10000)
        uc.mem_map(END & ~0xFFF, 0x1000)
        self.stubs = {}
        for i, (slot, (name, argc)) in enumerate(IAT.items()):
            addr = STUBS + i * 16
            uc.mem_write(slot, struct.pack("<I", addr))
            self.stubs[addr] = (name, argc)
        self.variant = 0
        for addr in [END, VM_OPERAND_GET, DEBUG_LOG, *self.stubs]:
            uc.hook_add(UC_HOOK_CODE, self.on_code, begin=addr, end=addr)

    # memory helpers
    def u32(self, addr):
        return struct.unpack("<I", self.uc.mem_read(addr, 4))[0]

    def cstr(self, addr):
        out = bytearray()
        while True:
            chunk = self.uc.mem_read(addr + len(out), 64)
            nul = chunk.find(b"\0")
            if nul >= 0:
                return bytes(out + chunk[:nul])
            out += chunk

    def ret(self, value, pop):
        uc = self.uc
        esp = uc.reg_read(UC_X86_REG_ESP)
        back = self.u32(esp)
        uc.reg_write(UC_X86_REG_EAX, value & 0xFFFFFFFF)
        uc.reg_write(UC_X86_REG_ESP, esp + 4 + 4 * pop)
        uc.reg_write(UC_X86_REG_EIP, back)

    def arg(self, n):
        return self.u32(self.uc.reg_read(UC_X86_REG_ESP) + 4 + 4 * n)

    def on_code(self, uc, address, size, _):
        if address == END:
            uc.emu_stop()
            return
        if address == VM_OPERAND_GET:
            self.ret(variable(self.arg(0) & 0xFFFF, self.variant), 0)
        elif address == DEBUG_LOG:
            self.ret(0, 0)
        elif address in self.stubs:
            name, argc = self.stubs[address]
            a = [self.arg(i) for i in range(max(argc, 3))]
            if name == "lstrcpyA":
                uc.mem_write(a[0], self.cstr(a[1]) + b"\0")
                self.ret(a[0], 2)
            elif name == "lstrcatA":
                uc.mem_write(a[0], self.cstr(a[0]) + self.cstr(a[1]) + b"\0")
                self.ret(a[0], 2)
            elif name == "lstrlenA":
                self.ret(len(self.cstr(a[0])) if a[0] else 0, 1)
            elif name == "lstrcmpA":
                x, y = self.cstr(a[0]), self.cstr(a[1])
                self.ret(0 if x == y else (-1 if x < y else 1), 2)
            elif name == "wsprintfA":
                fmt = self.cstr(a[1])
                if fmt != b"%d ":
                    raise RuntimeError(f"unexpected format {fmt!r}")
                text = b"%d " % to_signed(a[2])
                uc.mem_write(a[0], text + b"\0")
                self.ret(len(text), 0)

    def run(self, text, variant, seed):
        uc = self.uc
        self.variant = variant
        uc.mem_write(SEED, struct.pack("<I", seed))
        uc.mem_write(ERROR_CODE, b"\0\0\0\0")
        entries = b"".join(
            struct.pack("<II", stack_entry(VM_DEPTH - i, variant), 0)
            for i in range(VM_DEPTH + 1)
        )
        uc.mem_write(VM_STACK, entries)
        uc.mem_write(STACK_BASE_PTR, struct.pack("<I", VM_STACK))
        uc.mem_write(STACK_DEPTH, struct.pack("<I", VM_DEPTH))
        uc.mem_write(INPUT, text + b"\0")
        uc.mem_write(RESULT, b"\x55\x55\x55\x55")
        esp = CPU_STACK + CPU_STACK_SIZE - 0x100
        esp -= 12
        uc.mem_write(esp, struct.pack("<III", END, INPUT, RESULT))
        uc.reg_write(UC_X86_REG_ESP, esp)
        uc.reg_write(UC_X86_REG_EIP, 0)
        uc.emu_start(EVALUATE, END, count=5_000_000)
        if uc.reg_read(UC_X86_REG_EIP) != END:
            raise RuntimeError("step limit")
        ret = to_signed(uc.reg_read(UC_X86_REG_EAX))
        value = to_signed(self.u32(RESULT))
        return ret, value, self.u32(ERROR_CODE), self.u32(SEED)


def main():
    oracle = Oracle(sys.argv[1])
    out = sys.stdout
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        hex_text, variant, seed = line.split()
        text = bytes.fromhex(hex_text) if hex_text != "-" else b""
        try:
            r = oracle.run(text, int(variant), int(seed))
            out.write("%d %d %d %d\n" % r)
        except (UcError, RuntimeError) as e:
            out.write("crash 0 0 0 %s\n" % str(e).replace(" ", "_"))
        out.flush()


if __name__ == "__main__":
    main()
