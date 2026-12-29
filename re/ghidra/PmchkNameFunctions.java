// Names the functions of the Pure Mail Checker (OMAKE\pmc\pmchk.exe, in the
// extras folder of Pleasure Box, 2001) that engines/overflow-adv2/FORMATS.md refers
// to in "Pure Mail Checker characters (.pmc)".
// Keeping the names here means a lost Ghidra project can be named again in
// one run.
//
// Functions that do not exist yet are created. A function that already has
// a non-default name keeps it, unless "overwrite" is answered yes (headless
// runs never overwrite).
//
// Run from Ghidra's Script Manager (add this folder with "Manage Script
// Directories"), with pmchk.exe open.
// @category VNTools.OverflowADV2

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.SourceType;

public class PmchkNameFunctions extends GhidraScript {

    private static final Object[][] FUNCTIONS = {
        {0x401420L, "ReadWholeFile"},
        {0x401a80L, "InitChecker"},
        {0x401f70L, "LoadCharacter"},
        {0x402170L, "BuildMaskRegion"},
        {0x4023b0L, "GetLine"},
        {0x402400L, "AskQuit"},
        {0x402460L, "ShowBalloon"},
        {0x402610L, "ShowMailResult"},
        {0x403620L, "PaintCharacter"},
        {0x403920L, "ShowErrorLine"},
        {0x4052c0L, "DecodeLz"},
        {0x4053f0L, "PlayLineVoice"},
    };

    private int created, renamed, kept, missing;
    private boolean overwrite;

    @Override
    protected void run() throws Exception {
        overwrite = !isRunningHeadless() && askYesNo("PmchkNameFunctions",
            "Overwrite names that are not FUN_ defaults?");
        for (Object[] f : FUNCTIONS) {
            name(toAddr((Long) f[0]), (String) f[1]);
        }
        println("created " + created + ", renamed " + renamed + ", kept " + kept
            + ", failed " + missing);
    }

    private void name(Address addr, String name) throws Exception {
        Function f = getFunctionAt(addr);
        if (f == null) {
            if (getInstructionAt(addr) == null) {
                clearListing(addr);
                new DisassembleCommand(new AddressSet(addr), null, true)
                    .applyTo(currentProgram, monitor);
            }
            f = createFunction(addr, name);
            if (f == null) {
                printerr("could not create a function at " + addr);
                missing++;
                return;
            }
            created++;
        } else if (f.getName().equals(name)) {
            return;
        } else if (overwrite || f.getName().startsWith("FUN_")) {
            f.setName(name, SourceType.USER_DEFINED);
            renamed++;
        } else {
            kept++;
        }
    }
}
