// Names the functions of グリザイアの果実 Grisaia.exe (6 036 992 bytes, SHA-256
// c315f0d9…edcbd03) that engines/ares-cs2/FORMATS.md refers to: how packs
// are found, scripts read, their commands split into arguments, and the
// compiled scripts run. Keeping the names here means a lost Ghidra project can be named again in one run.
//
// A function that does not exist yet is created. One that already has a
// non-default name keeps it, unless "overwrite" is answered yes.
//
// Run from Ghidra's Script Manager (add this folder with "Manage Script
// Directories"), with Grisaia.exe open.
// @category VNTools.CatSystem2

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.SourceType;

public class Cs2NameFunctions extends GhidraScript {

    private static final Object[][] FUNCTIONS = {
        {0x43c2b0L, "App_Run"},
        {0x4db640L, "Files_OpenPack"},
        {0x4dbbc0L, "Files_OpenUpdate"},
        {0x4dc450L, "Files_Open"},
        {0x4dcd60L, "Files_FindUpdate"},
        {0x4de680L, "Int_Contains"},
        {0x4de8e0L, "Int_Open"},
        {0x544e90L, "Kcs_ReplaceAll"},
        {0x5450d0L, "Kcs_SplitArguments"},
        {0x545120L, "Kcs_SplitPlain"},
        {0x550350L, "Kcs_ExpandVariables"},
        {0x552100L, "Kcs_GetSceneText"},
        {0x556070L, "Kcs_GetArgument"},
        {0x556130L, "Kcs_FindArgument"},
        {0x5aea30L, "Text_ToUtf8"},
        {0x5aeb60L, "Text_SjisToUtf8"},
        {0x5aeff0L, "Arg_CopyQuoted"},
        {0x5af040L, "Arg_CopyGroup"},
        {0x5af1b0L, "Arg_Get"},
        {0x5af1f0L, "Str_ReplaceAll"},
        {0x5af4d0L, "Arg_Split"},
        {0x5af610L, "Arg_SplitQuoted"},
        {0x5af790L, "Arg_SplitPlain"},
        {0x6394e0L, "Scene_Load"},
        {0x639c10L, "Scene_GetText"},
        {0x639ee0L, "Scene_GetKind"},
        {0x64a020L, "Str_ExpandVariables"},
        {0x674100L, "Fes_GetExpandedArgument"},
        {0x675340L, "Fes_GetArgument"},
        {0x841e80L, "Vm_Run"},
        {0x842c50L, "Vm_Address"},
        {0x842dc0L, "Vm_SetNatives"},
        {0x845a30L, "Vm_OpCall"},
        {0x845b40L, "Vm_OpCallNative"},
    };

    @Override
    protected void run() throws Exception {
        boolean overwrite = askYesNo("Cs2NameFunctions",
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
