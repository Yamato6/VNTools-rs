// Names the functions of Pleasure Box's pleasure.exe (OverflowADV2 build
// 201, 2001) that overflow-adv2/FORMATS.md refers to in "Build 201 packs"
// and the graphics section "Build 201 (Pleasure Box)".
// Keeping the names here means a lost Ghidra project can be named again in
// one run.
//
// Functions that do not exist yet are created. A function that already has
// a non-default name keeps it, unless "overwrite" is answered yes. Library
// symbols (imports and the C runtime) are left out on purpose.
//
// Run from Ghidra's Script Manager (add this folder with "Manage Script
// Directories"), with pleasure.exe open.
// @category VNTools.OverflowADV2

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.SourceType;

public class Adv201NameFunctions extends GhidraScript {

    private static final Object[][] FUNCTIONS = {
        {0x401850L, "SanmSceneCommand"},
        {0x401950L, "LoadSanmScene"},
        {0x402240L, "UpdateSanmScene"},
        {0x4067e0L, "PlayBgm"},
        {0x4139d0L, "BlitBgr800"},
        {0x41a590L, "LoadPackIndex"},
        {0x41a730L, "LoadGameFile"},
        {0x41a910L, "GameFileExists"},
        {0x41aba0L, "ReadPackMember"},
        {0x41aef0L, "DecodeLz"},
        {0x41b3c0L, "InitGamePaths"},
        {0x4203a0L, "InitGraphicTables"},
        {0x4204e0L, "LoadRgb"},
        {0x420560L, "SkipLineChr"},
        {0x420590L, "DrawChr800"},
        {0x4205c0L, "LoadChr"},
        {0x420680L, "DecodeChrThreshold"},
        {0x4207c0L, "DecodeChrLevels"},
        {0x420990L, "DecodeChrMmx"},
        {0x4281a0L, "PlayMidiBgm"},
        {0x42b640L, "PlayWaveBgm"},
    };

    @Override
    protected void run() throws Exception {
        boolean overwrite = askYesNo("Adv201NameFunctions",
            "Overwrite names that are not FUN_ defaults?");
        int created = 0, renamed = 0, kept = 0, missing = 0;
        for (Object[] entry : FUNCTIONS) {
            Address addr = toAddr((Long) entry[0]);
            String name = (String) entry[1];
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
                    continue;
                }
                created++;
            } else if (f.getName().equals(name)) {
                continue;
            } else if (overwrite || f.getName().startsWith("FUN_")) {
                f.setName(name, SourceType.USER_DEFINED);
                renamed++;
            } else {
                kept++;
            }
        }
        println("created " + created + ", renamed " + renamed + ", kept " + kept
            + ", failed " + missing);
    }
}
