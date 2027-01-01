// Names the functions of マジカル★ユニティー's game module (module\M-UNITY.sdll)
// that engines/overflow-mainsystem/FORMATS.md refers to. The game has no
// scripts: its flow, the quiz and the stage tables all live in this module.
// The table is picked by the SHA-256 of the open program, so another build
// (D16) is refused instead of named at the wrong addresses.
//
// Functions that do not exist yet are created: the game's state machine is
// only reached through the game object's vtable (0x100168dc, slot 1), so
// Ghidra's analysis misses it. A function that already has a non-default name keeps it, unless
// "overwrite" is answered yes (headless runs never overwrite).
//
// Run from Ghidra's Script Manager (add this folder with "Manage Script
// Directories"), with M-UNITY.sdll open.
// @category VNTools.OverflowMainSystem

import java.util.Map;

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.SourceType;

public class MagicalUnityNameFunctions extends GhidraScript {

    // module\M-UNITY.sdll: title, stages, quiz, staff roll.
    private static final Object[][] M_UNITY_SDLL = {
        {0x10001180L, "Screen_WaitClick"},
        {0x10001510L, "StaffRoll_ShowPicture"},
        {0x100016a0L, "Screen_Open"},
        {0x10001bd0L, "Screen_RunMenu"},
        {0x10003020L, "Scene_ShowLine"},
        {0x10003130L, "Scene_LipSync"},
        {0x100032c0L, "Stage_Begin"},
        {0x10003330L, "Stage_End"},
        {0x10003510L, "Stage_FadeMovieLayer"},
        {0x100035f0L, "Stage_Construct"},
        {0x10003830L, "Stage_DrawHud"},
        {0x10003c80L, "Quiz_Ask"},
        {0x10003f80L, "Stage_TickTimers"},
        {0x100040a0L, "Quiz_Run"},
        {0x10004420L, "Stage_PlayScene"},
        {0x100047d0L, "Stage_NewGame"},
        {0x10004800L, "Stage_TimeOver"},
        {0x10004930L, "Stage_Run"},
        {0x100062b0L, "Game_WindowMessage"},
        {0x10006530L, "Game_SetClearFlag"},
        {0x10006560L, "Game_Logo"},
        {0x100065f0L, "Game_StaffRoll"},
        {0x10006850L, "Game_Run"},
        {0x10006ae0L, "Game_Construct"},
        {0x10007580L, "Sound_PlayVoice"},
        {0x100076f0L, "Sound_PlayBgm"},
        {0x10007880L, "Sound_PlaySe"},
        {0x10009670L, "Screen_IsFullScreen"},
        {0x100096b0L, "Screen_ToggleFullScreen"},
        {0x100097c0L, "Profile_Open"},
        {0x10009800L, "Profile_Close"},
        {0x10009840L, "Profile_GetInt"},
        {0x100098a0L, "Profile_SetInt"},
    };

    private static final Map<String, Object[][]> MODULES = Map.ofEntries(
        Map.entry("f894d69df941ed71f70f81b48337abac751d66d05f5447f083ee0b09b42f7a23", M_UNITY_SDLL));

    private int created, renamed, kept, missing;
    private boolean overwrite;

    @Override
    protected void run() throws Exception {
        String sha = currentProgram.getExecutableSHA256();
        Object[][] functions = sha == null ? null : MODULES.get(sha.toLowerCase());
        if (functions == null) {
            printerr(currentProgram.getName() + " (SHA-256 " + sha
                + ") is not a module this script knows");
            return;
        }
        overwrite = !isRunningHeadless() && askYesNo("MagicalUnityNameFunctions",
            "Overwrite names that are not FUN_ defaults?");
        for (Object[] f : functions) {
            name(toAddr((Long) f[0]), (String) f[1]);
        }
        println(currentProgram.getName() + ": created " + created + ", renamed " + renamed
            + ", kept " + kept + ", failed " + missing);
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
