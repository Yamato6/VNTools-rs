// Names the functions of Pleasure Box's pleasure.exe (OverflowADV2 build
// 201, 2001) that engines/overflow-adv2/FORMATS.md refers to in "Build 201 packs",
// the graphics section "Build 201 (Pleasure Box)" and the script section
// "Engine functions of build 201" (with the minigame screens), and the save
// state section "Build 201 save state".
// Keeping the names here means a lost Ghidra project can be named again in
// one run.
//
// Functions that do not exist yet are created. A function that already has
// a non-default name keeps it, unless "overwrite" is answered yes. Library
// symbols (imports and the C runtime) are left out on purpose.
//
// The script engine function handlers are only stored as pointers
// (RegisterSysFunctions: PUSH handler; PUSH n; CALL RegisterSysFunction), so
// Ghidra does not find most of them. Every handler not in the list below is
// created as SysXX, XX being its number in hex.
//
// Run from Ghidra's Script Manager (add this folder with "Manage Script
// Directories"), with pleasure.exe open.
// @category VNTools.OverflowADV2

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.listing.Instruction;
import ghidra.program.model.scalar.Scalar;
import ghidra.program.model.symbol.SourceType;

public class Adv201NameFunctions extends GhidraScript {

    private static final long REGISTER_ALL = 0x430260L;
    private static final long REGISTER_ALL_END = 0x430a16L;
    private static final long REGISTER_ONE = 0x403bf0L;

    private static final Object[][] FUNCTIONS = {
        {0x401110L, "ToggleMenu"},
        {0x401850L, "SanmSceneCommand"},
        {0x401950L, "LoadSanmScene"},
        {0x402240L, "UpdateSanmScene"},
        {0x4037f0L, "SetFlagReader"},
        {0x403800L, "SetFlagWriter"},
        {0x403bf0L, "RegisterSysFunction"},
        {0x4044b0L, "GetVariable"},
        {0x404500L, "SetVariable"},
        {0x404d90L, "SaveReadRecords"},
        {0x404db0L, "SaveSwitchRecords"},
        {0x404e10L, "LoadReadRecords"},
        {0x404eb0L, "LoadSwitchRecords"},
        {0x404ff0L, "AddSwitchRecord"},
        {0x405140L, "HasSwitchRecord"},
        {0x4051a0L, "PushTraceRecord"},
        {0x4061d0L, "AddReadRecord"},
        {0x406250L, "HasReadRecord"},
        {0x4067e0L, "PlayBgm"},
        {0x40aa90L, "SetAutoAdvance"},
        {0x40aaa0L, "MapSquare"},
        {0x40aad0L, "DrawMapSquare"},
        {0x40af10L, "AddTypingWord"},
        {0x40b060L, "ClearTypingWords"},
        {0x40b070L, "ResetTypingWords"},
        {0x40b0a0L, "TypingRound"},
        {0x40b450L, "TypingVersus"},
        {0x40b820L, "DrawTypingGauge"},
        {0x40ce80L, "ClearTypingResults"},
        {0x40ce90L, "ClearTypingScores"},
        {0x40cea0L, "TypingTotalScore"},
        {0x40cfa0L, "TypingRoundScore"},
        {0x40fb30L, "TypingContinue"},
        {0x4139d0L, "BlitBgr800"},
        {0x417080L, "LoadFlags"},
        {0x4170e0L, "SaveFlags"},
        {0x417180L, "SetFlag"},
        {0x4171a0L, "GetFlag"},
        {0x419780L, "ReadLponSave"},
        {0x419be0L, "ReadPmailSave"},
        {0x419d20L, "ReadPmailSlotNames"},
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
        {0x4243d0L, "SetMessageWindowStyle"},
        {0x424d80L, "CheckReadMessage"},
        {0x4281a0L, "PlayMidiBgm"},
        {0x42a730L, "StartMenu"},
        {0x42b640L, "PlayWaveBgm"},
        {0x42e400L, "TypingOptions"},
        {0x42ece0L, "LoadTypingOptionImages"},
        {0x42f0b0L, "PcMenu"},
        {0x42f740L, "LoadPcMenuImages"},
        {0x42fe40L, "PcSubmenu"},
        {0x430260L, "RegisterSysFunctions"},
        {0x430ae0L, "SysQuitGame"},
        {0x430af0L, "SysInstallWallpaper"},
        {0x430bd0L, "SysStopSkip"},
        {0x430c30L, "SysCategoryMenu"},
        {0x430c80L, "SysToggleMenu"},
        {0x430cd0L, "SysStartMenu"},
        {0x430d70L, "SysTypingRound"},
        {0x430e20L, "SysTypingRoundScore"},
        {0x430e80L, "SysTypingTotalScore"},
        {0x430ee0L, "SysSanmScene"},
        {0x430f30L, "SysClearTypingResults"},
        {0x430f40L, "SysClearTypingScores"},
        {0x430f50L, "SysTypingOptions"},
        {0x430fa0L, "SysQuizOptions"},
        {0x430ff0L, "SysQuizRound"},
        {0x431070L, "SysResetQuiz"},
        {0x431080L, "SysClearQuiz"},
        {0x431090L, "SysResetQuizCount"},
        {0x4310a0L, "SysQuizQuestion"},
        {0x431160L, "SysQuizTitleMenu"},
        {0x4311d0L, "SysQuizOpponentMenu"},
        {0x431240L, "SysQuizContinue"},
        {0x4312a0L, "SysTypingContinue"},
        {0x431300L, "SysDisplaySettings"},
        {0x431350L, "SysTypingGauge"},
        {0x4313a0L, "SysTypingVersus"},
        {0x4313f0L, "SysTypingVersusStill"},
        {0x431440L, "SysMapSquare"},
        {0x4314e0L, "SysAutoAdvance"},
        {0x431530L, "SysPcMenu"},
        {0x4315c0L, "SysPcSubmenu"},
        {0x431640L, "SysResetTyping"},
        {0x431650L, "SysClearTyping"},
        {0x431660L, "SysTypingWord"},
        {0x431d40L, "SysMessage"},
        {0x431d50L, "SysMessage1"},
        {0x431d60L, "SysMessage2"},
        {0x431d70L, "SysMessage3"},
        {0x431d80L, "SysMessage4"},
        {0x431d90L, "SysMessage5"},
        {0x431da0L, "SysMessage6"},
        {0x431db0L, "SysMessage7"},
        {0x431dc0L, "SysMessage8"},
        {0x431dd0L, "SysMessage9"},
        {0x431de0L, "SysDiscardMessage"},
        {0x431e00L, "ShowMessage"},
        {0x432430L, "SysChoice1"},
        {0x432560L, "RunChoiceMenu"},
        {0x433100L, "SysLabel"},
        {0x433900L, "SysClearScene"},
        {0x434200L, "SysWaitMusic"},
        {0x434390L, "QuizOptions"},
        {0x434c20L, "LoadQuizOptionImages"},
        {0x434e50L, "QuizOpponentMenu"},
        {0x435210L, "LoadQuizOpponentImages"},
        {0x435360L, "QuizTitleMenu"},
        {0x435670L, "LoadQuizTitleImages"},
        {0x435730L, "LoadQuizImages"},
        {0x435c80L, "AddQuizQuestion"},
        {0x435e00L, "ClearQuizQuestions"},
        {0x435e10L, "ResetQuizQuestions"},
        {0x435e40L, "QuizContinue"},
        {0x436300L, "ResetQuizCount"},
        {0x436310L, "QuizRound"},
        {0x438050L, "DataSaveDialog"},
        {0x43db10L, "CategoryMenu"},
    };

    private boolean overwrite;
    private int created, renamed, kept, missing;

    @Override
    protected void run() throws Exception {
        overwrite = askYesNo("Adv201NameFunctions",
            "Overwrite names that are not FUN_ defaults?");
        for (Object[] entry : FUNCTIONS) {
            name(toAddr((Long) entry[0]), (String) entry[1], overwrite);
        }
        nameSysHandlers();
        println("created " + created + ", renamed " + renamed + ", kept " + kept
            + ", failed " + missing);
    }

    // Creates SysXX at every registered handler that has no name of its own.
    private void nameSysHandlers() throws Exception {
        Address register = toAddr(REGISTER_ONE);
        Address end = toAddr(REGISTER_ALL_END);
        long handler = -1, number = -1;
        for (Instruction ins = getInstructionAt(toAddr(REGISTER_ALL));
                ins != null && ins.getAddress().compareTo(end) <= 0;
                ins = ins.getNext()) {
            String mnemonic = ins.getMnemonicString();
            if (mnemonic.equals("PUSH")) {
                Scalar s = ins.getScalar(0);
                handler = number;
                number = s == null ? -1 : s.getUnsignedValue();
                continue;
            }
            if (mnemonic.equals("CALL") && ins.getFlows().length == 1
                    && ins.getFlows()[0].equals(register) && handler > 0 && number >= 0) {
                name(toAddr(handler), String.format("Sys%02X", number), false);
            }
            handler = -1;
            number = -1;
        }
    }

    private void name(Address addr, String name, boolean replace) throws Exception {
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
        } else if (replace || f.getName().startsWith("FUN_")
                || f.getName().startsWith("thunk_FUN_")) {
            f.setName(name, SourceType.USER_DEFINED);
            renamed++;
        } else {
            kept++;
        }
    }
}
