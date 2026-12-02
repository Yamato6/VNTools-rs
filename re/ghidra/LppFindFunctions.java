// Finds code that auto-analysis left undefined in MAIN.EXE and makes
// functions of it.
//
// MAIN.EXE registers many handlers and callbacks only as pointers (script
// commands, window procedures, multimedia callbacks), so Ghidra never sees
// a call to them. MSVC pads functions to 16 bytes with NOP (90) or INT3
// (CC), so an undefined, 16-byte aligned address right after padding or a
// RET is very likely a function start. This script tries each such address
// in executable blocks, disassembles it and creates a function when the
// flow decodes cleanly. Run it again until it reports 0.
//
// Run from Ghidra's Script Manager with MAIN.EXE open (see
// LppDefineCommands.java for adding this folder).
// @category VNTools.LargePonPon

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Listing;
import ghidra.program.model.mem.MemoryBlock;

public class LppFindFunctions extends GhidraScript {

    @Override
    protected void run() throws Exception {
        Listing listing = currentProgram.getListing();
        int created = 0, failed = 0;
        for (MemoryBlock block : currentProgram.getMemory().getBlocks()) {
            if (!block.isExecute() || !block.isInitialized()) {
                continue;
            }
            Address start = block.getStart();
            Address end = block.getEnd();
            long first = (start.getOffset() + 15) & ~15L;
            for (long off = first; off <= end.getOffset(); off += 16) {
                monitor.checkCancelled();
                Address addr = toAddr(off);
                if (getFunctionContaining(addr) != null
                        || listing.getDefinedDataContaining(addr) != null) {
                    continue;
                }
                // Code that was disassembled (reached by a jump or an
                // earlier pass) but belongs to no function counts too, if
                // an instruction starts exactly here.
                boolean decoded = listing.getInstructionAt(addr) != null;
                if (!decoded && listing.getInstructionContaining(addr) != null) {
                    continue;
                }
                if (!followsPaddingOrReturn(addr, start)) {
                    continue;
                }
                int b = getByte(addr) & 0xFF;
                if (b == 0x90 || b == 0xCC || b == 0x00) {
                    continue;
                }
                if (!decoded) {
                    AddressSet set = new AddressSet(addr);
                    DisassembleCommand cmd = new DisassembleCommand(set, null, true);
                    if (!cmd.applyTo(currentProgram, monitor)
                            || listing.getInstructionAt(addr) == null) {
                        failed++;
                        continue;
                    }
                }
                Function f = createFunction(addr, null);
                if (f == null) {
                    failed++;
                } else {
                    created++;
                    println("function at " + addr);
                }
            }
        }
        println("created " + created + " functions (" + failed + " candidates failed)");
    }

    /** True when the byte before `addr` is padding, or ends a RET. */
    private boolean followsPaddingOrReturn(Address addr, Address blockStart)
            throws Exception {
        if (addr.equals(blockStart)) {
            return true;
        }
        int prev = getByte(addr.subtract(1)) & 0xFF;
        if (prev == 0x90 || prev == 0xCC || prev == 0xC3) {
            return true;
        }
        // RET imm16: C2 xx xx.
        if (addr.subtract(blockStart) >= 3) {
            return (getByte(addr.subtract(3)) & 0xFF) == 0xC2;
        }
        return false;
    }
}
