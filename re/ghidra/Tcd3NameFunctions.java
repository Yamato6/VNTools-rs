// Names the functions of 果てしなく青い、この空の下で… [完全版] AO_VO.exe
// (fix 1.00 of 2009-11-02, SHA-256 464d456b…f3e64837) that
// engines/topcat-tcd3/FORMATS.md refers to: the TCD3 packs, SPD and script
// loaders, the script interpreter (Vm_*) and its command handlers (Cmd_*),
// the message window (Msg_*) and sound. Keeping the names here means a
// lost Ghidra project can be named again in one run.
//
// Functions that do not exist yet are created. A function that already has
// a non-default name keeps it, unless "overwrite" is answered yes.
//
// Run from Ghidra's Script Manager (add this folder with "Manage Script
// Directories"), with AO_VO.exe open.
// @category VNTools.TOPCAT

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.SourceType;

public class Tcd3NameFunctions extends GhidraScript {

    private static final Object[][] FUNCTIONS = {
        {0x403730L, "Var_Access"},
        {0x403810L, "Flag_Access"},
        {0x403900L, "Fatal_ScriptError"},
        {0x4039a0L, "Compile_ExprToRpn"},
        {0x403fd0L, "Var_FindByName"},
        {0x404160L, "Compile_Args"},
        {0x404c90L, "Compile_TextLine"},
        {0x405270L, "Compile_Statement"},
        {0x405540L, "Script_Compile"},
        {0x4058c0L, "Gallery_ShowPage"},
        {0x407870L, "Ending_Record"},
        {0x408690L, "State_Snapshot"},
        {0x408ac0L, "State_Restore"},
        {0x40a5e0L, "SaveLoad_Screen"},
        {0x40b360L, "Vm_ReadHeaderAt"},
        {0x40b3c0L, "Vm_EvalExpr"},
        {0x40b720L, "Vm_Jump"},
        {0x40bbc0L, "ReadFlag_MarkLine"},
        {0x40bd10L, "Vm_ReadRecordHeader"},
        {0x40bd70L, "History_AddMessage"},
        {0x40c120L, "Snd_SetVolume"},
        {0x40c220L, "Vm_ReadArgs"},
        {0x40c330L, "Game_Start"},
        {0x40c760L, "Game_End"},
        {0x40ca50L, "Vm_NextRecord"},
        {0x40dae0L, "Cmd_SEL"},
        {0x40dca0L, "Cmd_BREAK"},
        {0x40df20L, "Cmd_FL"},
        {0x40df50L, "Cmd_FW"},
        {0x40df70L, "Cmd_GO"},
        {0x40e0b0L, "Cmd_WAIT"},
        {0x40e0f0L, "Cmd_IF"},
        {0x40e670L, "Cmd_KEY"},
        {0x40e850L, "Cmd_CALL"},
        {0x40eb10L, "Cmd_TRND"},
        {0x40eb50L, "Cmd_AUTOSAVE"},
        {0x40eb70L, "Cmd_MOVIE"},
        {0x40ebb0L, "Cmd_TITLE"},
        {0x40ebd0L, "Cmd_LJUMP"},
        {0x40ec20L, "Cmd_Op101"},
        {0x40ef10L, "Cmd_SET_NAME"},
        {0x40f180L, "Cmd_FwInit_DefineVar"},
        {0x40f3d0L, "Cmd_SET_GM"},
        {0x40f740L, "Cmd_SET_ANIT"},
        {0x40f850L, "Cmd_SET_ANIM"},
        {0x40f9d0L, "Cmd_SET_PIC"},
        {0x40fc20L, "Cmd_SET_TXT"},
        {0x40fee0L, "Cmd_SET_STR"},
        {0x410050L, "Cmd_SET_LINE"},
        {0x4100d0L, "Cmd_SET_FONT"},
        {0x410220L, "Cmd_SET_FRAME"},
        {0x4103f0L, "Msg_Show"},
        {0x410420L, "Arg_LookupCode"},
        {0x4105b0L, "CgSeen_Mark"},
        {0x4107a0L, "SysButtons_Update"},
        {0x411130L, "Load_ResumeScript"},
        {0x4115f0L, "Gfx_ShowLayer"},
        {0x412550L, "Cmd_CL"},
        {0x412750L, "Cmd_CF"},
        {0x412d80L, "Cmd_GRA"},
        {0x412e20L, "Cmd_END"},
        {0x412f80L, "Cmd_Sound"},
        {0x413220L, "Cmd_SoundStop"},
        {0x413300L, "Cmd_SoundVol"},
        {0x413380L, "Cmd_SC"},
        {0x413520L, "Cmd_EFFECT"},
        {0x413d80L, "Cmd_ROLL"},
        {0x414020L, "Cmd_MODE"},
        {0x414100L, "Cmd_TKCNR"},
        {0x414120L, "Cmd_GT"},
        {0x414340L, "Cmd_TM"},
        {0x4143b0L, "Cmd_SELTXT"},
        {0x4143e0L, "Cmd_DEF_GL"},
        {0x4144e0L, "State_Apply"},
        {0x4155a0L, "Cmd_GL"},
        {0x415830L, "Cmd_REQ"},
        {0x416090L, "Vm_Run"},
        {0x4164e0L, "Input_GameKeys"},
        {0x416b50L, "Vm_Frame"},
        {0x417ca0L, "Config_Defaults"},
        {0x41a6f0L, "Msg_Build"},
        {0x41bf70L, "Msg_DrawStep"},
        {0x41d090L, "SystemData_Transfer"},
        {0x41d4c0L, "SaveSlot_StampTime"},
        {0x41d5d0L, "SystemData_CreateDefault"},
        {0x41d7a0L, "Thumb_Pack"},
        {0x41dbb0L, "Thumb_Unpack"},
        {0x41dcf0L, "SaveSlot_Transfer"},
        {0x41dfb0L, "SaveSlot_LoadThumbnail"},
        {0x41e100L, "SystemData_Open"},
        {0x424160L, "Gfx_DrawImage"},
        {0x425620L, "Msg_SetupLayout"},
        {0x425990L, "Msg_SetupLayout2"},
        {0x426df0L, "Anim_Create"},
        {0x428350L, "Msg_CreateWindow"},
        {0x42ac90L, "Movie_Release"},
        {0x42b3c0L, "Movie_Play"},
        {0x42bdb0L, "Snd_Stop"},
        {0x42bef0L, "Snd_Init"},
        {0x42c970L, "Snd_Play"},
        {0x431150L, "Spd_BlitSetup"},
        {0x431880L, "Spd_Blit"},
        {0x431910L, "Tsd_LoadStartup"},
        {0x431ae0L, "File_Open"},
        {0x431c80L, "File_Transfer"},
        {0x431f40L, "Spdc_Unpack"},
        {0x432080L, "Spdc_Unpack2_Unused"},
        {0x4321c0L, "Script_Decrypt"},
        {0x432210L, "Lz_Unpack"},
        {0x432340L, "Tcd_OpenPacks"},
        {0x432a40L, "Tcd_FindInDir"},
        {0x432b60L, "Tcd_FindEntry"},
        {0x432cf0L, "Spd_Load"},
        {0x433150L, "Script_Load"},
        {0x433a00L, "Spd_Decode"},
        {0x433b60L, "Title_LogoAndMovie"},
        {0x433d30L, "Dlg_ConfirmExit"},
        {0x435bb0L, "Path_WithFolder"},
    };

    @Override
    protected void run() throws Exception {
        boolean overwrite = askYesNo("Tcd3NameFunctions",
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
