// Names the functions of CROSS†CHANNEL cc.exe (720 896 bytes, SHA-256
// 12cdcfc7…a05a59ba) that engines/flyingshine-fs/FORMATS.md refers to: the script
// interpreter (Script_*), its command handlers (Cmd_*) and the message
// window (Msg_*). Keeping the names here means a lost Ghidra project can be
// named again in one run.
//
// Functions that do not exist yet are created (most command handlers are
// only reached through the handler table). A function that already has a
// non-default name keeps it, unless "overwrite" is answered yes.
//
// Run from Ghidra's Script Manager (add this folder with "Manage Script
// Directories"), with cc.exe open.
// @category VNTools.FlyingShine

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.SourceType;

public class FsNameFunctions extends GhidraScript {

    private static final Object[][] FUNCTIONS = {
        {0x408b70L, "Pack_OpenMember"},
        {0x40e420L, "Msg_AddText"},
        {0x414b30L, "Script_Load"},
        {0x414cb0L, "Script_ReadDefinitions"},
        {0x414e30L, "Cmd_BC"},
        {0x414e90L, "Cmd_GL"},
        {0x414f80L, "Cmd_GI"},
        {0x414ff0L, "Cmd_GO"},
        {0x415060L, "Cmd_GS"},
        {0x4150b0L, "Cmd_GD"},
        {0x4150f0L, "Cmd_GP"},
        {0x415190L, "Cmd_GEF"},
        {0x415220L, "Cmd_AL"},
        {0x415270L, "Cmd_CR"},
        {0x4152b0L, "Cmd_CIN"},
        {0x415320L, "Cmd_CSI"},
        {0x415340L, "Cmd_CSO"},
        {0x415360L, "Cmd_CSC"},
        {0x4153d0L, "Cmd_CP"},
        {0x415420L, "Cmd_SEF"},
        {0x415490L, "Cmd_Text"},
        {0x415500L, "Cmd_TextGt"},
        {0x415530L, "Cmd_CSQ"},
        {0x4155a0L, "Cmd_TH"},
        {0x4155e0L, "Cmd_TL"},
        {0x415620L, "Cmd_TP"},
        {0x415660L, "Cmd_TC"},
        {0x415680L, "Cmd_TN"},
        {0x4156a0L, "Cmd_TWS"},
        {0x4156f0L, "Cmd_TWP"},
        {0x415730L, "Cmd_TS"},
        {0x415790L, "Cmd_FSZ"},
        {0x4157e0L, "Cmd_FCO"},
        {0x415840L, "Cmd_SCL"},
        {0x4158a0L, "Cmd_SCM"},
        {0x4158c0L, "Cmd_WVP"},
        {0x415990L, "Cmd_WVS"},
        {0x4159f0L, "Cmd_MVP"},
        {0x415ae0L, "Cmd_CALL"},
        {0x415c50L, "Cmd_RET"},
        {0x415cd0L, "Cmd_JF"},
        {0x415df0L, "Cmd_JMP"},
        {0x415f90L, "Cmd_Assign"},
        {0x4162b0L, "Cmd_IF"},
        {0x4165c0L, "Cmd_Nop"},
        {0x4165d0L, "Cmd_SWITCH"},
        {0x416840L, "Cmd_WT"},
        {0x416990L, "Cmd_WOPEN"},
        {0x416a50L, "Cmd_WCLOSE"},
        {0x416a90L, "Cmd_DST"},
        {0x416ab0L, "Script_SaveState"},
        {0x416b50L, "Script_RestoreState"},
        {0x416c20L, "Script_Start"},
        {0x416ed0L, "Cmd_MVS"},
        {0x417a60L, "Script_Dispatch"},
        {0x417b30L, "Script_Step"},
        {0x417d40L, "Script_Init"},
        {0x42cdb0L, "Msg_ShowText"},
        {0x42cde0L, "Msg_ShowTextGt"},
    };

    @Override
    protected void run() throws Exception {
        boolean overwrite = askYesNo("FsNameFunctions",
            "Overwrite names that are not FUN_ defaults?");
        int created = 0, renamed = 0, kept = 0;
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
        println("created " + created + ", renamed " + renamed + ", kept " + kept);
    }
}
