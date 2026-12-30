// Names the functions of マジこい！ まじこい.exe (1 566 208 bytes, SHA-256
// 92bb353f…5d9d7f) that engines/giga-nexas/FORMATS.md refers to: how the packs are
// opened and their members found, how messages are laid out, how event
// pictures are drawn and how masks and sprites are read. Keeping the names
// here means a lost Ghidra project can be named again in one run.
//
// A function that does not exist yet is created. One that already has a
// non-default name keeps it, unless "overwrite" is answered yes.
//
// Run from Ghidra's Script Manager (add this folder with "Manage Script
// Directories"), with まじこい.exe open.
// @category VNTools.NeXAS

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.SourceType;

public class NexasNameFunctions extends GhidraScript {

    private static final Object[][] FUNCTIONS = {
        {0x401fe0L, "Config_Load"},
        {0x40d4e0L, "Table_LoadVisual"},
        {0x40fbe0L, "Visual_ReadTable"},
        {0x411d60L, "Config_ReadSystem"},
        {0x423600L, "Visual_Construct"},
        {0x4245b0L, "Visual_DrawPicture"},
        {0x424c60L, "Voice_Construct"},
        {0x436d00L, "Pack_OpenAll"},
        {0x4388c0L, "Disc_FindByLabel"},
        {0x43a090L, "Message_Wait"},
        {0x43a500L, "Message_Show"},
        {0x43bef0L, "Voice_Position"},
        {0x43d620L, "Script_CallFunction"},
        {0x445600L, "Cmd_Message"},
        {0x445900L, "Cmd_MessageAdd"},
        {0x4671c0L, "Char_Construct"},
        {0x467380L, "Char_Update"},
        {0x467540L, "Char_DrawGlyph"},
        {0x468d30L, "Text_Construct"},
        {0x469c00L, "Text_Continue"},
        {0x469ca0L, "Text_Layout"},
        {0x46b380L, "Text_AddChar"},
        {0x46b7f0L, "Text_WrapLine"},
        {0x46b8d0L, "Text_NewLine"},
        {0x46c200L, "Text_CentreLine"},
        {0x496930L, "RuleCrossFade_Construct"},
        {0x496c10L, "RuleFade_Construct"},
        {0x4992d0L, "MemberMap_Insert"},
        {0x4997f0L, "MemberMap_NameLess"},
        {0x49aab0L, "Spm_IsMagic"},
        {0x4ff320L, "Zlib_Decode"},
        {0x4ff490L, "Huffman_ReadTree"},
        {0x4ff500L, "Huffman_Decode"},
        {0x4ff6b0L, "Lzss_Decode"},
        {0x5082c0L, "Pixels_BlendAlpha"},
        {0x512410L, "Surface_DrawBlended"},
        {0x5124d0L, "Surface_Draw"},
        {0x512530L, "Surface_FromBitmap"},
        {0x514360L, "Surface_LoadMask"},
        {0x514520L, "Surface_LoadMaskMember"},
        {0x51d990L, "MemorySurface_DrawBlended"},
        {0x521900L, "Path_Extension"},
        {0x5243a0L, "File_Read"},
        {0x5244a0L, "File_ReadText"},
        {0x524570L, "File_ReadU32"},
        {0x5246f0L, "Pack_OpenMember"},
        {0x528090L, "Pack_FindMember"},
        {0x528330L, "Pack_ReadMember"},
        {0x5287c0L, "Pack_AddLooseFile"},
        {0x528960L, "Pack_Open"},
        {0x529020L, "Pack_AddFolder"},
        {0x52a080L, "Anime_Construct"},
        {0x52a330L, "Anime_DrawPattern"},
        {0x52d850L, "Spm_Load"},
        {0x52f1a0L, "AnimeManager_Load"},
    };

    @Override
    protected void run() throws Exception {
        boolean overwrite = askYesNo("NexasNameFunctions",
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
