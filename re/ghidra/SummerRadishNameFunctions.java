// Names the functions of サマー・ラディッシュ・バケーション！！ Ver1.1's modules
// (and of Summer Radish 2's where they differ) that
// engines/overflow-mainsystem/FORMATS.md refers to. The game
// splits its engine into many modules; this script holds one table per
// module and picks it by the SHA-256 of the open program, so a module of
// another build (D16) is refused instead of named at the wrong addresses.
// Keeping the names here means a lost Ghidra project can be named again in
// one run per module.
//
// Functions that do not exist yet are created: several node methods are only
// reached through vtables, and the script functions only through the
// registration call, so Ghidra's analysis misses them. A function that
// already has a non-default name keeps it, unless "overwrite" is answered yes
// (headless runs never overwrite).
//
// Run from Ghidra's Script Manager (add this folder with "Manage Script
// Directories"), with one of the modules below open.
// @category VNTools.OverflowMainSystem

import java.util.Map;

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.SourceType;

public class SummerRadishNameFunctions extends GhidraScript {

    // module\SCRIPT.mod: the XML script parser and interpreter.
    private static final Object[][] SCRIPT_MOD = {
        {0x10001050L, "History_StepReplay"},
        {0x100010e0L, "GetFunctionMode"},
        {0x10001140L, "History_ReadPlace"},
        {0x10001200L, "History_StepCount"},
        {0x10001b70L, "History_StepValue"},
        {0x10001cd0L, "History_WritePlace"},
        {0x10001e20L, "History_Save"},
        {0x10003c40L, "History_RecordRestart"},
        {0x10003e10L, "History_RecordCheckpoint"},
        {0x100040b0L, "History_RecordCall"},
        {0x10004340L, "History_RecordReturn"},
        {0x100045c0L, "History_RecordChoice"},
        {0x100047f0L, "RecordResourcePosition"},
        {0x10004930L, "History_ReplayTo"},
        {0x10004e70L, "History_Load"},
        {0x10005e90L, "Value_Write"},
        {0x100060e0L, "Value_Read"},
        {0x10006510L, "FlagTable_Write"},
        {0x10006770L, "VarTable_Write"},
        {0x10006d10L, "VarTable_Get"},
        {0x10006fe0L, "FlagTable_Read"},
        {0x10007780L, "VarTable_Read"},
        {0x100074f0L, "Vars_TakeChanged"},
        {0x10007fa0L, "FindScriptFunction"},
        {0x10008a50L, "HostMsg01_CreateValue"},
        {0x10008ac0L, "HostMsg02_SetGlobal"},
        {0x10008ae0L, "HostMsg03_GetGlobal"},
        {0x10008b00L, "HostMsg04_SetLocal"},
        {0x10008b20L, "HostMsg05_GetLocal"},
        {0x10008a20L, "HostMsg00_StartScript"},
        {0x10008bf0L, "HostMsg0D_RecordChoice"},
        {0x10008c50L, "HostMsg10_StepValue"},
        {0x10008c70L, "HostMsg11_StepCount"},
        {0x10008c90L, "HostMsg13_SaveGlobal"},
        {0x10008cb0L, "HostMsg14_SaveHistory"},
        {0x10008cd0L, "HostMsg15_LoadGlobal"},
        {0x10008cf0L, "HostMsg16_LoadHistory"},
        {0x10008d30L, "HostMsg18_ReplayHistory"},
        {0x10008df0L, "HostMsg1B_SetByPrefix"},
        {0x10008e10L, "HostMsg1C_GetByPrefix"},
        {0x10008e30L, "HostMsg1D_RunScript"},
        {0x1000a550L, "Value_GetInt"},
        {0x1000d3b0L, "Sax_EndElement"},
        {0x1000d690L, "Sax_StartElement"},
        {0x1000de40L, "Vars_Init"},
        {0x1000df10L, "Var_GetGlobal"},
        {0x1000df30L, "Var_SetGlobal"},
        {0x1000df50L, "Var_GetLocal"},
        {0x1000df70L, "Var_SetLocal"},
        {0x1000e050L, "Var_GetByPrefix"},
        {0x1000e0a0L, "Var_SetByPrefix"},
        {0x1000e220L, "Global_Save"},
        {0x1000f260L, "Global_Load"},
        {0x1000f9a0L, "Vars_ResetLocals"},
        {0x1000fe80L, "LoadScriptFile"},
        {0x10010000L, "Script_RunLoop"},
        {0x100103c0L, "ParseScriptFile"},
        {0x10011190L, "Call_Execute"},
        {0x10011740L, "Create_SetType"},
        {0x10011790L, "Create_Evaluate"},
        {0x10011ba0L, "Function_Execute"},
        {0x10011f20L, "GameEnd_Execute"},
        {0x10011f90L, "GameStart_Execute"},
        {0x10011fd0L, "IfBlock_Execute"},
        {0x10012130L, "If_Execute"},
        {0x100122f0L, "Jump_Execute"},
        {0x10012580L, "Operator_SetType"},
        {0x10012b50L, "Resource_SetNo"},
        {0x10012b80L, "Resource_Execute"},
        {0x10012e60L, "Return_Execute"},
        {0x10013070L, "ScriptFile_FindLabel"},
        {0x100130c0L, "ScriptFile_Execute"},
        {0x100139e0L, "ScriptFile_SetName"},
        {0x10013c90L, "ScriptFile_AddResource"},
        {0x10013eb0L, "Node_AddChild"},
        {0x10013f00L, "ScriptFile_Construct"},
        {0x100142a0L, "ThrowJump"},
    };

    // module\Message.sdll: message window, MESSAGE, SELECT, MESSWINDOW.
    private static final Object[][] MESSAGE_SDLL = {
        {0x10001050L, "Message_ButtonCode"},
        {0x10001480L, "Message_RegisterServices"},
        {0x10001700L, "Message_DrawNamePlate"},
        {0x10001b20L, "Message_BackToChoice"},
        {0x10003080L, "Message_ReplayVoice"},
        {0x10003e20L, "ExpandPlayerNames"},
        {0x10004030L, "Message_Show"},
        {0x10007450L, "MessageWindow_AddVoiceAnimeChar"},
        {0x100074b0L, "MessageWindow_ClearVoiceAnimeChars"},
        {0x100087e0L, "Message_OnInput"},
        {0x10008bd0L, "Select_Run"},
        {0x10009690L, "MessageWindow_Construct"},
        {0x10009ab0L, "MessageWindow_Instance"},
        {0x10009b10L, "MessageWindow_ReadIni"},
        {0x1000ab10L, "MessageWindow_Init"},
        {0x1000ac50L, "Fn_MESSAGE"},
        {0x1000ac70L, "Fn_MESSWINDOW"},
        {0x1000ad20L, "Fn_ADDVOICEANIMECHAR"},
        {0x1000ada0L, "Fn_SELECT"},
        {0x1000afa0L, "RegisterMessageFunctions"},
        {0x1000cbd0L, "GetNamedVariable"},
        {0x1000cc10L, "RegisterScriptFunction"},
        {0x1000cc60L, "Resource_GetCount"},
        {0x1000cca0L, "Resource_GetValue"},
        {0x1000cdf0L, "Host_HistoryStepValue"},
        {0x1000ce40L, "Host_HistoryStepCount"},
    };

    // module\Graphic.sdll: background, event picture, characters, wipes.
    private static final Object[][] GRAPHIC_SDLL = {
        {0x10001280L, "Graphic_Redraw"},
        {0x100012c0L, "Graphic_EventPosition"},
        {0x100012e0L, "Graphic_MoveEvent"},
        {0x10001290L, "Graphic_SetScreenOffset"},
        {0x100013a0L, "Graphic_PollInput"},
        {0x10001420L, "Graphic_PictureSuffix"},
        {0x10001cc0L, "Graphic_LayoutChars"},
        {0x10002f00L, "Picture_Set"},
        {0x100035f0L, "Graphic_StartWipe"},
        {0x10003fd0L, "Graphic_EraseChar"},
        {0x10004aa0L, "GetGraphic"},
        {0x10004b00L, "Graphic_LoadChar"},
        {0x10004c40L, "Graphic_LoadAddChar"},
        {0x10004f40L, "Graphic_LoadEvent"},
        {0x10004f70L, "Graphic_LoadBack"},
        {0x10005110L, "Fn_WIPE"},
        {0x10005250L, "Fn_LOADEVENT"},
        {0x10005400L, "Fn_LOADBACK"},
        {0x100055b0L, "Fn_LOADCHAR"},
        {0x100057e0L, "Fn_LOADADDCHAR"},
        {0x10005950L, "Fn_ERASECHAR"},
        {0x100059d0L, "Fn_QUAKEX"},
        {0x10005cd0L, "Fn_QUAKEY"},
        {0x10005fd0L, "Fn_SCROLLCG"},
        {0x10006260L, "Fn_PLAYMOVIE"},
        {0x10006840L, "Fn_SCROLLBG"},
        {0x10006d00L, "RegisterGraphicFunctions"},
        {0x100097b0L, "RegisterScriptFunction"},
        {0x10009800L, "Host_IsQuitting"},
    };

    // module\Sound.sdll: music with intros, sound effects, voices.
    private static final Object[][] SOUND_SDLL = {
        {0x10001000L, "Sound_Construct"},
        {0x100011c0L, "Sound_Instance"},
        {0x10001f50L, "Bgm_Prepare"},
        {0x10002120L, "Bgm_Start"},
        {0x10002580L, "Bgm_Stop"},
        {0x100025e0L, "Bgm_FadeOutUnless"},
        {0x10002880L, "Voice_SetName"},
        {0x10002960L, "Voice_Start"},
        {0x10002c10L, "Voice_Reset"},
        {0x10002cc0L, "Voice_IsPlaying"},
        {0x10002e10L, "Se_SetName"},
        {0x10002ed0L, "Se_Start"},
        {0x100031d0L, "Se_Stop"},
        {0x10003230L, "Se_IsPlaying"},
        {0x10003570L, "Sound_RegisterServices"},
        {0x100041f0L, "Fn_PLAYBGM"},
        {0x10004360L, "Fn_FADEOUTBGM"},
        {0x100044e0L, "Fn_STOPBGM"},
        {0x100044f0L, "Fn_PLAYSE"},
        {0x10004680L, "Fn_STOPSE"},
        {0x10004690L, "Fn_WAITSE"},
        {0x10004810L, "Fn_PLAYVOICE"},
        {0x10004930L, "Fn_STOPVOICE"},
        {0x10004950L, "Fn_WAITVOICE"},
        {0x10004ac0L, "RegisterSoundFunctions"},
        {0x100059b0L, "RegisterScriptFunction"},
    };

    // InitSystem (0x10004820), the export that registers the functions,
    // keeps its name.
    private static final Object[][] SUMMERRADISH_SDLL = {
        {0x10001080L, "ByteView_Show"},
        {0x10001510L, "Map_Run"},
        {0x10001f30L, "Map_Open"},
        {0x10002420L, "SaveMenu_WriteTitle"},
        {0x10002600L, "SaveMenu_SlotExists"},
        {0x10002680L, "SaveMenu_AutoSave"},
        {0x100026c0L, "SaveMenu_HasSaves"},
        {0x100027c0L, "SaveMenu_CanSave"},
        {0x100027d0L, "SaveMenu_QuickSave"},
        {0x100027f0L, "SaveMenu_HasQuickLoad"},
        {0x10002800L, "SaveMenu_QuickSlot"},
        {0x10002810L, "SaveMenu_Save"},
        {0x10002950L, "SaveMenu_Instance"},
        {0x100029a0L, "SaveMenu_DialogProc"},
        {0x10003530L, "SaveMenu_ListSlots"},
        {0x10003c70L, "SaveMenu_Open"},
        {0x10003cd0L, "Fn_TITLE"},
        {0x10003ce0L, "Fn_BYTEVIEW"},
        {0x10003d00L, "Fn_UNISELECT"},
        {0x10004350L, "Fn_TOPLADY"},
        {0x100044d0L, "Fn_MAPSELECT"},
        {0x10004600L, "Fn_AUTOSAVE"},
        {0x100052c0L, "Uniform_Run"},
        {0x100068f0L, "RegisterScriptFunction"},
        {0x10006940L, "Host_IsQuitting"},
        {0x100069c0L, "Host_RecordResult"},
        {0x10006a10L, "Host_RestoreResult"},
    };

    private static final Object[][] ENGINE_SDLL = {
        {0x100019e0L, "Fn_WAITTIME"},
        {0x10001ad0L, "Fn_SETQUITCODE"},
        {0x10001b50L, "RegisterEngineFunctions"},
        {0x10002be0L, "Host_Confirm"},
        {0x10002c40L, "Host_RequestReplay"},
        {0x10003320L, "Engine_ReadSaveFileKeys"},
        {0x100036a0L, "Engine_RequestLoad"},
        {0x100036d0L, "Engine_Run"},
        {0x100038e0L, "WaitTime"},
        {0x10003a60L, "SaveService_LocalReadable"},
        {0x10003b20L, "SaveService_DoQuickSave"},
        {0x10003b30L, "SaveService_SetMenu"},
        {0x10003b40L, "SaveService_Save"},
        {0x10003c00L, "SaveService_Load"},
        {0x10003c30L, "SaveService_CanSave"},
        {0x10003c60L, "SaveService_CanLoad"},
        {0x10003c90L, "SaveService_OpenSave"},
        {0x10003cc0L, "SaveService_OpenLoad"},
        {0x10003cf0L, "SaveService_QuickSave"},
        {0x10003d10L, "SaveService_HasSaves"},
        {0x10003d40L, "SaveService_SetEnabled"},
        {0x10003d60L, "SaveService_HasQuickLoad"},
        {0x10003d90L, "SaveService_QuickLoad"},
        {0x10003dc0L, "SaveService_Instance"},
        {0x10004fe0L, "Engine_SendServiceMsg"},
        {0x10005c80L, "Engine_ServiceMsgProc"},
        {0x10006b70L, "RegisterScriptFunction"},
        {0x10006c10L, "Host_IsQuitting"},
        {0x10006c50L, "Host_SetQuitCode"},
        {0x10006c90L, "Host_HistoryStepCount"},
        {0x10006d90L, "Host_LoadHistory"},
        {0x10006e10L, "Host_ReplayTo"},
        {0x10006e90L, "Host_RunScript"},
    };

    private static final Object[][] NAMEENTRY_SDLL = {
        {0x10001080L, "NameEntry_MaskPrivateUse"},
        {0x10001110L, "NameEntry_DialogProc"},
        {0x100019b0L, "Fn_NAMEENTRY"},
        {0x10001ca0L, "Fn_SETDEFAULTNAME"},
        {0x100020f0L, "NameEntry_SetGlobalString"},
        {0x10002180L, "NameEntry_GetVariable"},
        {0x100021c0L, "NameEntry_SetInt"},
        {0x10002250L, "NameEntry_SetString"},
        {0x100022e0L, "NameEntry_GetSavedVariable"},
    };

    private static final Object[][] EASYTITLE_SDLL = {
        {0x100010a0L, "Fn_EASYTITLE"},
        {0x100013a0L, "EasyTitle_Instance"},
        {0x100013d0L, "EasyTitle_ChipEnabled"},
        {0x10002120L, "EasyTitle_ShowPage"},
        {0x100023d0L, "EasyTitle_OpenLoad"},
        {0x10002420L, "EasyTitle_Choose"},
        {0x100024b0L, "EasyTitle_Run"},
        {0x10002ec0L, "EasyTitle_Load"},
        {0x10003700L, "EasyTitle_Unload"},
        {0x10004450L, "EasyTitle_SetString"},
        {0x100044e0L, "RegisterScriptFunction"},
        {0x10004530L, "Host_IsQuitting"},
        {0x10004570L, "Host_SetQuitCode"},
        {0x100045b0L, "EasyTitle_FindVariable"},
    };

    private static final Object[][] EASYOMAKEMODE_SDLL = {
        {0x10002090L, "CGMode_View"},
        {0x100039f0L, "CGModeEntry_Load"},
        {0x10005280L, "Fn_EASYSOUNDMODE"},
        {0x10005390L, "Fn_EASYCGMODE"},
        {0x100054a0L, "Fn_EASYREPLAYMODE"},
        {0x10005dc0L, "ReplayMode_Click"},
        {0x10006270L, "ReplayEntry_Load"},
        {0x100075e0L, "SoundModeTitle_Load"},
        {0x10007760L, "SoundMode_Run"},
        {0x10007be0L, "SoundMode_Play"},
        {0x10007ec0L, "SoundMode_Animate"},
        {0x100082d0L, "SoundModeEntry_Load"},
        {0x10008ee0L, "SoundMode_Construct"},
        {0x10008fe0L, "SoundMode_Load"},
        {0x1000cdb0L, "Omake_SetString"},
        {0x1000b730L, "IntList_Parse"},
        {0x1000ced0L, "Host_EvalValue"},
        {0x1000ce00L, "RegisterScriptFunction"},
        {0x1000cf10L, "Host_RunScript"},
    };

    // module\Config.sdll: CONFIG.INI and the player's settings.
    private static final Object[][] CONFIG_SDLL = {
        {0x10003cf0L, "Config_DecodeString"},
        {0x10006900L, "Config_Load"},
        {0x10007690L, "Config_SetGlobalInt"},
        {0x10007720L, "Config_SetGlobalString"},
        {0x100077f0L, "Config_SetLocalString"},
    };

    // module\LocalProfile.mod: every UTF-16 .INI profile.
    private static final Object[][] LOCALPROFILE_MOD = {
        {0x100012d0L, "Profile_Save"},
        {0x100025e0L, "Profile_FindSection"},
        {0x10002720L, "Profile_Store"},
        {0x100027c0L, "Profile_Find"},
        {0x10002820L, "Profile_Parse"},
        {0x100029e0L, "Profile_Load"},
        {0x10002a90L, "Profile_GetString"},
        {0x10002ab0L, "Profile_GetInt"},
        {0x10002ae0L, "Profile_SetString"},
        {0x10002b10L, "Profile_SetInt"},
        {0x10002b80L, "Profile_Open"},
        {0x10002d50L, "Profile_Close"},
    };

    // module\FileSystem.mod: files, packs and the StackWorkFile1.0 wrapper.
    // Summer Radish 2 and LOST-M ship the same file.
    private static final Object[][] FILESYSTEM_MOD = {
        {0x100010b0L, "FileSystem_OpenWorkFile"},
        {0x100014d0L, "Pack_New"},
        {0x10001c90L, "PackGroup_Find"},
        {0x10001cf0L, "PackGroup_OpenMember"},
        {0x10001dd0L, "PackGroup_MemberInfo"},
        {0x10001ed0L, "FileSystem_Open"},
        {0x10001f70L, "FileSystem_OpenVersion"},
        {0x10002f20L, "PackGroup_Close"},
        {0x10003450L, "PackGroup_CloseAll"},
        {0x100035f0L, "PackGroup_Open"},
        {0x10003aa0L, "Service01_Open"},
        {0x10003b60L, "Service07_OpenVersion"},
        {0x10004160L, "Pack_Open"},
        {0x100043f0L, "Pack_OpenMember"},
        {0x100047a0L, "Pack_OpenW"},
        {0x10004520L, "Pack_MemberInfo"},
        {0x10004610L, "Pack_OpenMemberVersion"},
    };

    // SummerRadish2.exe (Summer Radish 2): the loader.
    private static final Object[][] SUMMERRADISH2_EXE = {
        {0x00401000L, "Loader_RunMainSystem"},
    };

    // MainSystem.dll of Summer Radish 2: the engine core.
    private static final Object[][] SUMMERRADISH2_MAINSYSTEM = {
        {0x100010e0L, "MainSystem_CreateWindow"},
        {0x100031d0L, "FileSystem_SetPackKey"},
        {0x10003250L, "Disc_Wait"},
        {0x100032a0L, "Disc_Check"},
    };

    // module\PopupMenu.sdll: the right-click menu.
    private static final Object[][] POPUPMENU_SDLL = {
        {0x10001370L, "Popup_UpdateBacklogMenu"},
        {0x10001640L, "Popup_ShowGameMenu"},
        {0x10001680L, "Popup_UpdateGameMenu"},
        {0x10001890L, "Popup_GameKey"},
        {0x100019a0L, "Popup_GameCommand"},
        {0x10001ba0L, "Popup_UpdateReplayMenu"},
        {0x10002120L, "Popup_Open"},
        {0x100021f0L, "Popup_Close"},
        {0x10001f70L, "Popup_EnterGame"},
        {0x10001fa0L, "Popup_LeaveGame"},
        {0x10001fc0L, "Popup_EnterMode"},
        {0x10002060L, "Popup_LeaveMode"},
        {0x100020b0L, "Popup_SetModeValue"},
        {0x100020f0L, "Popup_ModeResult"},
    };

    // module\SummerRadish2.sdll (Summer Radish 2): the game's own screens.
    private static final Object[][] SUMMERRADISH2_SDLL = {
        {0x100010b0L, "Meter_Show"},
        {0x100010c0L, "Meter_Hide"},
        {0x100010f0L, "Meter_Instance"},
        {0x10001120L, "Meter_Open"},
        {0x10001040L, "Meter_Free"},
        {0x10001720L, "Map_Hide"},
        {0x10001980L, "Map_Run"},
        {0x100024a0L, "Map_Open"},
        {0x10002440L, "Map_Instance"},
        {0x100073e0L, "ResolveInterface01"},
        {0x10005a70L, "ResolveInterface02"},
        {0x10005930L, "ResolveInterface03"},
        {0x10004d70L, "ResolveInterface04"},
        {0x100046b0L, "ResolveInterface05"},
        {0x10004990L, "ResolveInterface06"},
        {0x10005160L, "ResolveInterface07"},
        {0x10007ed0L, "ResolveInterface08"},
        {0x100083b0L, "ResolveInterface09"},
        {0x10007a50L, "ResolveInterface10"},
        {0x100041b0L, "ResolveInterface11"},
        {0x10006410L, "ResolveInterface12"},
        {0x10006870L, "ResolveInterface13"},
        {0x10006bd0L, "ResolveInterface14"},
        {0x100057f0L, "ResolveInterface15"},
        {0x10002ce0L, "Fn_UNISELECT"},
        {0x10002da0L, "Fn_KANJYOINFO"},
        {0x10002dc0L, "Fn_KANJYOINFOEND"},
        {0x10002e30L, "Screen_FadeIn"},
        {0x10002f60L, "Screen_FadeOut"},
        {0x10003330L, "Fn_TOPLADY"},
        {0x100034b0L, "Fn_MAPSELECT"},
        {0x10003720L, "Uniform_Open"},
        {0x10003b30L, "Uniform_Run"},
        {0x10007660L, "SetVariable"},
        {0x100076d0L, "GetVariable"},
        {0x10007750L, "RegisterScriptFunction"},
        {0x100077e0L, "Host_IsQuitting"},
        {0x10007860L, "Host_RecordResult"},
        {0x100078e0L, "Host_RestoreResult"},
        {0x10007970L, "Host_Log"},
    };

    // module\EasySaveLoad.sdll (Summer Radish 2; unused in Ver1.1): the save and load screen.
    private static final Object[][] EASYSAVELOAD_SDLL = {
        {0x100012f0L, "SaveLoad_WriteTitle"},
        {0x100016a0L, "SaveLoad_SaveSlot"},
        {0x10001c90L, "SaveLoad_Build"},
        {0x10002470L, "SaveLoad_OpenLoad"},
        {0x10002d80L, "SaveLoad_TakeComment"},
        {0x10002f90L, "SaveLoad_OpenSave"},
        {0x100043a0L, "SaveLoad_OnClick"},
        {0x10005950L, "Profile_SetString"},
        {0x10006730L, "Engine_FindByName"},
        {0x10006770L, "Engine_ResourceValue"},
        {0x100067c0L, "Engine_ResourceCount"},
    };

    private static final Map<String, Object[][]> MODULES = Map.ofEntries(
        Map.entry("3535d4e06df119548104f101a869da4aaa0f6ce1e5b97ef6389ddded887615ee", SCRIPT_MOD),
        Map.entry("bb91bf636351f882a257024d95afe4929cd1411c9ec2a472d747130c6c7bddcc", MESSAGE_SDLL),
        Map.entry("70d8c5774b64824075973dc19789a25b76b303e48d471f7c60d27600232d2aa8", GRAPHIC_SDLL),
        Map.entry("8a4318079de272ee1e93663fec5e5d3ddf2664ecd431b58388bff04ded0692f6", SOUND_SDLL),
        Map.entry("1b921ea79fd69ef1d24839e1ad5ceb801f518539fd016bd76493ddfc59576565", SUMMERRADISH_SDLL),
        Map.entry("6f14a3cebdde637646de0cca4e8225fdc1232f25381c1dcb03214e5607f4c412", ENGINE_SDLL),
        Map.entry("0650077e49f30a58ebb4f1a48f85184c2f6d064618a21833b9aa5b92e8394037", NAMEENTRY_SDLL),
        Map.entry("62132bf23d202f8b15cd0fdbaeebce5a25296c8d89f05ea091b35e65d55c6907", EASYTITLE_SDLL),
        Map.entry("d9fe9c08c325187abe15f7d777f4f61785402344bd000069794139750c613501", EASYOMAKEMODE_SDLL),
        Map.entry("7ccd82f226e22e2a74ecf87251eeadca7ec9a5c50506b8d7a69bfd246423bb14", CONFIG_SDLL),
        Map.entry("e1dea58b10557d9e08f2460a073354e2bd9ff3db6bd202ea47e871ec2098eabb", LOCALPROFILE_MOD),
        Map.entry("edaabb1f00d0ddbc8795f201da1c938dcf605a524e4fcc3fd9fbdf59d20776a9", POPUPMENU_SDLL),
        Map.entry("975f5dfc67b2715a63d317a3fc77f149e622a78ceac0bca64398466d96c49072", FILESYSTEM_MOD),
        Map.entry("ed8c8a66ba6d6eccc02e59685954ee3b3d2518e98d842093cf481fd3b2916f04", SUMMERRADISH2_EXE),
        // LOST-M's root Lost-M.exe: the same loader at the same address.
        Map.entry("d84097e15658c24f989f121f5bb7c4f5fba64dc5e882a402736decb31f3a6565", SUMMERRADISH2_EXE),
        Map.entry("0cb05887d35ba41fbb9f4dc64dc6116f3955faaabefd2d3544a1bce9bc4f97ab", SUMMERRADISH2_MAINSYSTEM),
        // LOST-M's MainSystem.dll: only MainSystem's disc check differs, every address holds.
        Map.entry("68f0ce497f18e4ba4b54c243f3f58686f0d073e46bba60f4231a78ae1ca308ce", SUMMERRADISH2_MAINSYSTEM),
        Map.entry("d7e1322433e13cdd2d70233b84163be9d455394891703165b10ba74d8ad25cdb", SUMMERRADISH2_SDLL),
        Map.entry("c6e1ed84cf6a389a2a4d8ea80f4a843016e33c4c562cb5c6606a05c76ba66418", EASYSAVELOAD_SDLL));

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
        overwrite = !isRunningHeadless() && askYesNo("SummerRadishNameFunctions",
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
