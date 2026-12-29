// Names the functions of Snow Radish Vacation's OF_ADV3.EXE (OverflowADV3,
// 2001) that engines/overflow-adv3/FORMATS.md refers to: the sys handler table
// (sys_*), the script VM (vm_*), the choice, text and stage code, the
// scene snapshot, the audio channels and the window code. Keeping the names
// here means a lost Ghidra project can be named again in one run.
//
// Functions that do not exist yet are created. A function that already has
// a non-default name keeps it, unless "overwrite" is answered yes. Library
// symbols (imports and the C runtime) are left out on purpose.
//
// Run from Ghidra's Script Manager (add this folder with "Manage Script
// Directories"), with OF_ADV3.EXE open.
// @category VNTools.OverflowADV3

import ghidra.app.cmd.disassemble.DisassembleCommand;
import ghidra.app.script.GhidraScript;
import ghidra.program.model.address.Address;
import ghidra.program.model.address.AddressSet;
import ghidra.program.model.listing.Function;
import ghidra.program.model.symbol.SourceType;

public class Adv3NameFunctions extends GhidraScript {

    private static final Object[][] FUNCTIONS = {
        {0x401468L, "select_screen_with_time"},
        {0x4027ddL, "select3_screen"},
        {0x404131L, "vm_clear_operand_table"},
        {0x40429aL, "script_string_table_get"},
        {0x404576L, "sys_register_handler"},
        {0x405095L, "vm_operand_get"},
        {0x4050f5L, "vm_operand_set"},
        {0x4051e3L, "expr_evaluate"},
        {0x4058f4L, "expr_token_value"},
        {0x4061daL, "clear_flag_4cd324"},
        {0x4061ebL, "savesw_count_dec"},
        {0x4061ffL, "trace_record_push"},
        {0x40627bL, "clear_flag_4cb7c8"},
        {0x407d76L, "saverd_append"},
        {0x408533L, "audio_bgm_busy"},
        {0x4086a7L, "bgm_play_track"},
        {0x4088f5L, "bgm_stop"},
        {0x408a19L, "audio_scale_by_mode"},
        {0x408ab2L, "bgm_fade"},
        {0x40ac42L, "gallery_mark_event"},
        {0x40b16cL, "event_image_show"},
        {0x40b693L, "event_image_free_buffers"},
        {0x40b853L, "event_image_release_all"},
        {0x40b972L, "obj_anim_sprite_add"},
        {0x40e440L, "cursor_show_inc"},
        {0x40e476L, "cursor_hide_dec"},
        {0x40ece1L, "obj_queue_push"},
        {0x40f1daL, "stage_reset_objects"},
        {0x40f4adL, "stage_objects_any_active"},
        {0x4102a3L, "menu_list_select"},
        {0x41031aL, "text_input_dialog"},
        {0x4107d0L, "screen_present_mode"},
        {0x410dbbL, "window_blit_rows"},
        {0x411117L, "window_mode_apply"},
        {0x4121faL, "debug_messagebox"},
        {0x412aabL, "file_write_whole"},
        {0x412c15L, "file_exists"},
        {0x412d5eL, "token_cut"},
        {0x4139c0L, "screen_copy_rect"},
        {0x413c69L, "screen_transition_effect"},
        {0x4184c6L, "screen_fx_3param"},
        {0x4184edL, "screen_copy_frame"},
        {0x418529L, "screen_copy_frame_alt"},
        {0x4186dcL, "var_get_special_or_flag"},
        {0x418886L, "ending_roll_run"},
        {0x41b9c0L, "lponpon_save_scan"},
        {0x41c723L, "lponpon_name0_get"},
        {0x41c73cL, "lponpon_name0_get_dup"},
        {0x41c755L, "lponpon_name2_get"},
        {0x41c76eL, "lponpon_name1_get"},
        {0x41c787L, "lponpon_name3_get"},
        {0x41c7d2L, "lponpon_main_exe_path"},
        {0x41c8c0L, "sub_pack_check"},
        {0x41c9eaL, "pack_member_load"},
        {0x41cb7aL, "pack_member_load_from"},
        {0x41d4baL, "sub_member_merge"},
        {0x41dc4eL, "engine_startup_init"},
        {0x41e8b9L, "display_init"},
        {0x41fcebL, "settings_ini_io"},
        {0x422864L, "chd_rect_bytes"},
        {0x42288cL, "chd_w"},
        {0x4228aaL, "chd_h"},
        {0x4228c8L, "chd_x"},
        {0x4228f3L, "chd_y"},
        {0x422f6dL, "main_window_create"},
        {0x423907L, "main_wndproc"},
        {0x4250c6L, "popup_menu_open_main"},
        {0x4250d5L, "popup_menu_open_back"},
        {0x4250e4L, "popup_menu_track"},
        {0x4255bbL, "hitmap_add_sprite"},
        {0x425a70L, "choice_menu_run"},
        {0x426848L, "text_window_layout_set"},
        {0x427176L, "set_flag_bb5b4c"},
        {0x4272a9L, "skip_mode_set"},
        {0x4273dbL, "menu_loop_run"},
        {0x42ba6eL, "audio_stub_midi_play"},
        {0x42ba75L, "audio_stub_midi_stop"},
        {0x42ba8aL, "audio_stub_midi_fade"},
        {0x42babcL, "audio_stub_midi_busy"},
        {0x42bac3L, "audio_stub_midi_track_set"},
        {0x42bacaL, "audio_noop_stub"},
        {0x42bc93L, "music_room_screen"},
        {0x42c8b0L, "name_entry_dialog"},
        {0x42d41cL, "name_entry_check_default"},
        {0x42d566L, "menu4_select_b"},
        {0x42da90L, "audio_lock"},
        {0x42daaeL, "audio_unlock"},
        {0x42dc85L, "audio_channel_free"},
        {0x42dd64L, "audio_request_reset"},
        {0x42ddfaL, "audio_swap_flag"},
        {0x42de59L, "audio_channel_wait_free"},
        {0x42de7cL, "audio_channel_stop_now"},
        {0x42deb5L, "audio_channel_play"},
        {0x42e38bL, "audio_channel_fade"},
        {0x430a0bL, "audio_channel_release_buffer"},
        {0x430db0L, "audio_channel_init"},
        {0x430fcbL, "audio_channel_set_playing"},
        {0x430fe3L, "audio_channel_stop"},
        {0x4313caL, "audio_channel_active"},
        {0x4314eeL, "audio_heap_alloc"},
        {0x432043L, "sys_init_handlers"},
        {0x4326a0L, "sys_13_stage_init"},
        {0x4326aaL, "sys_14_stage_release"},
        {0x4326b4L, "sys_08_savesw_count_dec"},
        {0x4326beL, "sys_18_clear_flags"},
        {0x4326cdL, "sys_17_name_entry"},
        {0x432703L, "sys_11_reset_stage"},
        {0x43271cL, "sys_d0_music_room"},
        {0x432726L, "sys_dd_slideshow"},
        {0x432737L, "sys_df_cg_grid"},
        {0x432748L, "sys_d1_gallery_open"},
        {0x432752L, "sys_88_audio_request_reset"},
        {0x43275cL, "sys_1a_destroy_window"},
        {0x43276dL, "sys_1b_set_flag_bb5b4c_0"},
        {0x432786L, "sys_d4_menu4_select_b"},
        {0x432806L, "sys_d2_thumb_select"},
        {0x43289cL, "sys_f5_noop"},
        {0x4328a1L, "sys_f4_open_display_settings"},
        {0x4328ebL, "sys_d7_mark_etc_seen"},
        {0x43299bL, "sys_d6_slot_queue_push"},
        {0x432bb3L, "sys_d3_ending_roll"},
        {0x432c41L, "sys_d8_set_stage_mode"},
        {0x432cc6L, "sys_e0_open_popup_menu"},
        {0x432ce0L, "sys_e1_call_0bba"},
        {0x432cf2L, "sys_e2_call_0bbb"},
        {0x432efeL, "script_load_named"},
        {0x4330bfL, "sys_05_set_text_state_triple"},
        {0x433163L, "sys_12_title_queue_push_mode0"},
        {0x433220L, "sys_e4_stage_set_string_slot"},
        {0x433312L, "sys_e3_stage_next_slot"},
        {0x4333a7L, "sys_da_noop_loop"},
        {0x43341dL, "sys_19_title_queue_push_mode1"},
        {0x4334c6L, "sys_01_text_show"},
        {0x4334e9L, "sys_0a_text_clear_state1"},
        {0x433505L, "text_show_entries"},
        {0x433ad6L, "sys_f0_menu_list_select"},
        {0x433bdcL, "sys_f1_text_input_to_operand"},
        {0x433d2cL, "sys_d5_menu4_select"},
        {0x433e06L, "sys_d9_noop_loop"},
        {0x433e83L, "sys_dc_select3"},
        {0x433f2cL, "sys_de_random_pick_unused"},
        {0x434136L, "sys_db_select_with_time"},
        {0x434204L, "sys_09_choice_menu_store"},
        {0x434427L, "sys_07_text_layout0_then_call"},
        {0x43444aL, "choice_menu_store_index"},
        {0x4346c8L, "sys_0b_choice_menu_autosave"},
        {0x43497cL, "sys_16_debug_messagebox_var"},
        {0x434a08L, "sys_15_debug_messagebox_string"},
        {0x434a9cL, "sys_04_mark_read_record"},
        {0x434b73L, "sys_20_menu_loop_run"},
        {0x434b84L, "sys_02_transition_if_state0"},
        {0x434baaL, "sys_03_transition_if_state1"},
        {0x434bd0L, "sys_21_wait_skippable"},
        {0x434c8eL, "sys_1e_store_scene_value"},
        {0x434cf8L, "sys_23_wait_17ms_skippable"},
        {0x434dc0L, "sys_22_wait_scaled_skippable"},
        {0x434e93L, "sys_10_load_script_string"},
        {0x435020L, "sys_30_event_image_mark_seen"},
        {0x435110L, "sys_36_mark_event_seen"},
        {0x4351ecL, "sys_f2_text_input_show_event"},
        {0x435352L, "sys_34_text_layer_insert"},
        {0x43556bL, "sys_31_sprite_anim_add"},
        {0x435638L, "sys_f3_text_input_sprite_add"},
        {0x4357ccL, "sys_33_result_banner"},
        {0x4358a7L, "sys_41_copy_frame_buffer"},
        {0x4358c6L, "sys_42_copy_frame_mode4"},
        {0x4358e0L, "sys_40_screen_transition"},
        {0x4359ccL, "sys_45_event_release_screen_fx"},
        {0x435a84L, "sys_60_play_438ac6"},
        {0x435b3eL, "sys_61_audio_play_adps_vol"},
        {0x435bfaL, "sys_62_audio_play_adps_ch5_or_fade"},
        {0x435cb6L, "sys_63_audio_stop_current"},
        {0x435cc0L, "sys_65_wait_sfx2_busy_skippable"},
        {0x435d06L, "sys_66_store_sfx2_busy"},
        {0x435d80L, "sys_64_audio_fade_channel2"},
        {0x435dedL, "sys_80_message_voice_line"},
        {0x435f67L, "sys_83_wait_voice_busy"},
        {0x435f90L, "sys_85_wait_voice_busy_skippable"},
        {0x435fd6L, "sys_84_voice_fade_channel0"},
        {0x436043L, "sys_75_wait_bgm_busy_skippable"},
        {0x436075L, "sys_70_bgm_play_track"},
        {0x4360faL, "sys_73_bgm_stop"},
        {0x436104L, "sys_74_bgm_fade"},
        {0x436171L, "sys_35_mark_movie_event"},
        {0x436266L, "sys_1c_call_script"},
        {0x436425L, "sys_1d_return_script"},
        {0x436710L, "set_stage_mode"},
        {0x43677bL, "stage_active_check"},
        {0x436792L, "stage_set_string_slot"},
        {0x4367c7L, "stage_subsystems_shutdown"},
        {0x4367dfL, "stage_subsystems_release"},
        {0x436898L, "stage_subsystems_init"},
        {0x436908L, "scene_snapshot_build"},
        {0x437070L, "saveal_delete"},
        {0x4370d7L, "savealt_copy_slot"},
        {0x4377fdL, "scene_snapshot_restore"},
        {0x437be4L, "stage_set_fixed_string"},
        {0x438a70L, "sfx_channel2_busy"},
        {0x438ac6L, "audio_play_adps"},
        {0x438bd0L, "audio_stop_current"},
        {0x438bf7L, "audio_fade_channel2"},
        {0x438c4aL, "audio_play_adps_ch2_vol"},
        {0x438d88L, "audio_play_adps_ch5_or_fade"},
        {0x438f20L, "settings_dialog_run"},
        {0x43cdeeL, "about_dialog_proc"},
        {0x43d327L, "slideshow_screen"},
        {0x43daafL, "thumb_select_screen"},
        {0x43ec29L, "mark_etc_seen_by_name"},
        {0x43ec90L, "draw_text_block"},
        {0x43f51dL, "set_window_title_info"},
        {0x43f5e8L, "post_wm_command"},
        {0x4403deL, "menu4_select"},
        {0x440b60L, "voice_channel0_busy"},
        {0x440bb6L, "voice_play_adp4"},
        {0x440ccaL, "voice_stop_immediate"},
        {0x440cfbL, "voice_fade_channel0"},
        {0x440fefL, "voice_stop_wait"},
        {0x441c1aL, "reg_query_string"},
        {0x44295eL, "cg_grid_screen"},
        {0x443270L, "mem_move_overlap_safe"},
    };

    @Override
    protected void run() throws Exception {
        boolean overwrite = askYesNo("Adv3NameFunctions",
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
