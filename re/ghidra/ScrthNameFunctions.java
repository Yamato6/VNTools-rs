// Names the functions of Imouto de Ikou's module\scrth.dll (Overflow
// MainSystem, 2002) that engines/overflow-mainsystem/FORMATS.md refers to. The script
// commands are read from the dll's own table at 0x10041ca0, (name pointer,
// handler pointer) pairs ended by a null name, and each handler is named
// func_<command> after the dll's error strings ("ERROR(func_Setmes)").
// Keeping the names here means a lost Ghidra project can be named again in
// one run.
//
// Functions that do not exist yet are created: Ghidra's analysis does not
// find the handlers, which are only referenced from the table. A function
// that already has a non-default name keeps it, unless "overwrite" is
// answered yes (headless runs never overwrite).
//
// Run from Ghidra's Script Manager (add this folder with "Manage Script
// Directories"), with scrth.dll open.
// @category VNTools.OverflowMainSystem

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.SourceType;

public class ScrthNameFunctions extends GhidraScript {

    private static final long COMMAND_TABLE = 0x10041ca0L;

    private static final Object[][] FUNCTIONS = {
        {0x10005f20L, "set_system_value"},
        {0x10007a80L, "flag_get"},
        {0x10007b00L, "flag_set"},
        {0x10007b80L, "choice_picked_get"},
        {0x10007bc0L, "choice_picked_set"},
        {0x10008b00L, "expand_name_placeholders"},
        {0x10009070L, "names_check_default"},
        {0x10009200L, "sprites_clear"},
        {0x1000aec0L, "save_read"},
        {0x1000bad0L, "history_screen"},
        {0x1000cd60L, "save_write"},
        {0x1000e890L, "register_commands"},
        {0x1000e960L, "call_command"},
        {0x1000ecc0L, "scrth_construct"},
        {0x1000f4d0L, "scrth_run_states"},
        {0x100188c0L, "sprite_apply_tint"},
        {0x10018ef0L, "history_voice_load"},
        {0x10019c20L, "bit_save_current"},
        {0x1001fda0L, "voice_attach_lipsync"},
    };

    private int created, renamed, kept, missing;
    private boolean overwrite;

    @Override
    protected void run() throws Exception {
        overwrite = !isRunningHeadless() && askYesNo("ScrthNameFunctions",
            "Overwrite names that are not FUN_ defaults?");
        Address entry = toAddr(COMMAND_TABLE);
        int commands = 0;
        while (true) {
            long namePtr = getInt(entry) & 0xffffffffL;
            if (namePtr == 0) {
                break;
            }
            long handler = getInt(entry.add(4)) & 0xffffffffL;
            String command = readAscii(toAddr(namePtr));
            name(toAddr(handler), "func_" + command);
            commands++;
            entry = entry.add(8);
        }
        for (Object[] f : FUNCTIONS) {
            name(toAddr((Long) f[0]), (String) f[1]);
        }
        println(commands + " commands; created " + created + ", renamed " + renamed
            + ", kept " + kept + ", failed " + missing);
    }

    private String readAscii(Address addr) throws Exception {
        StringBuilder s = new StringBuilder();
        for (int i = 0; i < 64; i++) {
            byte b = getByte(addr.add(i));
            if (b == 0) {
                break;
            }
            s.append((char) (b & 0xff));
        }
        return s.toString();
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
