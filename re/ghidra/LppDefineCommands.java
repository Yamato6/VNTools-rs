// Defines and names Large PonPon's script command handlers in MAIN.EXE 1.01I.
//
// Game_RegisterCommands (0x408850) stores the handlers only as pointers, so
// auto-analysis leaves most of them undefined. This script disassembles
// each one, creates the function and names it Cmd_<name> (names from
// engines/overflow-lpp/src/script.rs COMMANDS), plus the GCMidi music player
// (two of its functions are reached only through the midiStreamOpen
// callback), the settings dialog and the full-screen switch. Functions that
// already have a non-default name keep it.
//
// Run from Ghidra's Script Manager (add this folder with "Manage Script
// Directories"), with MAIN.EXE open.
// @category VNTools.LargePonPon

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.SourceType;

public class LppDefineCommands extends GhidraScript {

    private static final Object[][] FUNCTIONS = {
        {0x4099b0L, "Cmd_Text"},
        {0x4099e0L, "Cmd_ShowText"},
        {0x409a50L, "Cmd_WindowOn"},
        {0x409a90L, "Cmd_WindowOff"},
        {0x409aa0L, "Cmd_Speaker"},
        {0x409ad0L, "Cmd_Voice"},
        {0x409b20L, "Cmd_ChoiceClear"},
        {0x409b40L, "Cmd_ChoiceAdd"},
        {0x409b90L, "Cmd_ChoiceRun"},
        {0x409bb0L, "Cmd_ReadFlag"},
        {0x409bd0L, "Cmd_Transition"},
        {0x409fb0L, "Cmd_LoadCrgb"},
        {0x40a100L, "Cmd_LoadCrgbVariant"},
        {0x40a2c0L, "Cmd_LoadBgd"},
        {0x40a410L, "Cmd_LoadChar"},
        {0x40a590L, "Cmd_Fill"},
        {0x40a5d0L, "Cmd_PlayPchr"},
        {0x40a800L, "Cmd_Shake"},
        {0x40a840L, "Cmd_LoadCanm"},
        {0x40a9c0L, "Cmd_Redraw"},
        {0x40ab60L, "Cmd_CanmFrame"},
        {0x40abe0L, "Cmd_LayerPos"},
        {0x40ac10L, "Cmd_PlaySmfd"},
        {0x40ad70L, "Cmd_StopMusic"},
        {0x40ad90L, "Cmd_FadeMusic"},
        {0x40ae10L, "Cmd_PlayAdp4"},
        {0x40af80L, "Cmd_StopVoice"},
        {0x40afb0L, "Cmd_WaitVoice"},
        {0x40afd0L, "Cmd_VoiceChar"},
        {0x40afe0L, "Cmd_GotoScript"},
        {0x40b0e0L, "Cmd_CallScript"},
        {0x40b1f0L, "Cmd_Wait"},
        {0x40b230L, "Cmd_NameDialog"},
        {0x40b280L, "Cmd_Map"},
        {0x40b290L, "Cmd_Checkpoint"},
        {0x40b2d0L, "Cmd_AllowSave"},
        {0x40b2f0L, "Cmd_HasSaves"},
        {0x40b320L, "Cmd_LoadDialog"},
        {0x40b370L, "Cmd_ToTitle"},
        {0x40b3d0L, "Cmd_HeartMenu"},
        {0x40b3f0L, "Cmd_CgMode"},
        {0x40b410L, "Cmd_TitleMenu"},
        {0x40b430L, "Cmd_StaffRoll"},
        {0x4157d0L, "GCMidi_RequestGmReset"},
        {0x4157e0L, "GCMidi_ApplyVolume"},
        {0x415850L, "GCMidi_Open"},
        {0x415950L, "GCMidi_StopStream"},
        {0x4159f0L, "GCMidi_Play"},
        {0x415b60L, "GCMidi_Stop"},
        {0x415bf0L, "GCMidi_Pause"},
        {0x415c40L, "GCMidi_Resume"},
        {0x415c90L, "GCMidi_SetVolume"},
        {0x415cf0L, "GCMidi_StartFade"},
        {0x415da0L, "GCMidi_StepFade"},
        {0x415e50L, "GCMidi_OnBufferDone"},
        {0x415ed0L, "GCMidi_FillBuffer"},
        {0x416150L, "GCMidi_QueueBuffer"},
        {0x40c7f0L, "Game_SetFullScreen"},
        {0x40c670L, "Game_ApplyScreenMode"},
        {0x411740L, "Display_ProbeModes"},
        {0x4118f0L, "Display_EnterFullScreen"},
        {0x412930L, "Flags_Test"},
        {0x4147e0L, "Config_ClampToHardware"},
        {0x414810L, "Config_Apply"},
        {0x40f250L, "Settings_DialogProc"},
        {0x40f470L, "Settings_PageProc"},
        {0x40caf0L, "Settings_OnInit"},
        {0x40cd50L, "Settings_FillControls"},
        {0x40daf0L, "Settings_ReadControls"},
        {0x40cc40L, "Settings_Close"},
        {0x40dd60L, "Settings_OnSelChange"},
        {0x40e160L, "Settings_OnClick"},
        {0x40e290L, "Settings_OnSlider"},
        {0x40e560L, "Settings_ResetFont"},
        // Save labels and the message window's glyphs.
        {0x413a30L, "Ini_LoadMainSys"},
        {0x414a40L, "Save_CheckLabels"},
        {0x4150d0L, "Save_ReadSlot"},
        {0x4172d0L, "Text_DrawGlyph"},
    };

    @Override
    protected void run() throws Exception {
        int created = 0, renamed = 0;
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
            } else if (f.getName().startsWith("FUN_")) {
                f.setName(name, SourceType.USER_DEFINED);
                renamed++;
            }
        }
        println("created " + created + ", renamed " + renamed + " functions");
    }
}
