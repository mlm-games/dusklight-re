//! Rust implementations of the host-facing game API.
//!
//! Everything here calls into the game library through its existing
//! C++ entry points (mangled names resolved at link time from
//! `libdusklight_game.so`) using the layout mirrors in `ffi_mirror`.
//! No C++ glue code of ours remains in the game sources: these panels
//! read config registries, the prelaunch state, mod loader, queue,
//! catalog tasks, achievements, binds and toasts directly.

use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde_json::{Value, json};

use crate::config_calls;
use crate::ffi_mirror::*;
use crate::settings_table::{SETTINGS_VARS, VarType};

#[cfg(not(feature = "real-core"))]
mod stub {
    pub fn unreachable_stub() {}
}

#[cfg(feature = "real-core")]
mod imp {
    use super::*;
    use crate::settings_table::VarType as VT;

    // ------------------------------------------------------------------
    // Small direct FFI entries (audio / presentation / misc subsystems)
    // ------------------------------------------------------------------
    unsafe extern "C" {
        #[link_name = "_ZN4dusk5audio13FillHostBlockEPfii"]
        fn audio_fill_host(out: *mut f32, channels: i32, frames: i32) -> bool;
        #[link_name = "_ZN4dusk5audio16HostChannelCountEv"]
        fn audio_host_channels() -> i32;
        #[link_name = "_ZN4dusk5audio12SetHostAudioEb"]
        fn audio_set_host(enabled: bool);
        #[link_name = "_ZN4dusk12presentation20preferred_frame_rateEv"]
        fn presentation_preferred_fps() -> f32;
        #[link_name = "_ZN4dusk12presentation28update_frame_rate_preferenceEv"]
        fn presentation_update_preference();
        #[link_name = "_ZN4dusk4data14open_data_pathEv"]
        fn data_open_path() -> bool;
        #[link_name = "_ZN4dusk28applyInternalResolutionScaleEi"]
        fn apply_internal_resolution(scale: i32);
        #[link_name = "_ZN4dusk14applyResamplerENS_9ResamplerE"]
        fn apply_resampler(mode: i32);
        #[link_name = "_ZN4dusk5audio15SetMasterVolumeEf"]
        fn audio_set_master_volume(volume: f32);
        #[link_name = "_ZN4dusk5audio15SetEnableReverbEb"]
        fn audio_set_reverb(enabled: bool);
        #[link_name = "_ZN4dusk5audio12ReinitializeEv"]
        fn audio_reinitialize();
        #[link_name = "_ZN4dusk8speedrun24registerSpeedrunGameModeEv"]
        fn speedrun_register();
        #[link_name = "_ZN4dusk8speedrun26unregisterSpeedrunGameModeEv"]
        fn speedrun_unregister();
        #[link_name = "_ZN4dusk8speedrun16connectLiveSplitEPKci"]
        fn livesplit_connect(path: *const c_char, port: i32);
        #[link_name = "_ZN4dusk8speedrun19disconnectLiveSplitEv"]
        fn livesplit_disconnect();
        #[link_name = "_ZN4dusk8speedrun20resetForSpeedrunModeEv"]
        fn speedrun_reset_for_mode();
        #[link_name = "_Z20dMeter2Info_setClothhb"]
        fn meter_set_cloth(value: u8, flag: bool);
        #[link_name = "_Z18dComIfGp_getPlayeri"]
        fn game_get_player(index: i32) -> *mut u8;
        #[link_name = "_ZN9daPy_py_c16setClothesChangeEi"]
        fn player_set_clothes_change(this: *mut u8, value: i32);
        #[link_name = "VISetWindowFullscreen"]
        fn vi_set_fullscreen(fullscreen: bool);
        #[link_name = "VISetWindowSize"]
        fn vi_set_window_size(width: u32, height: u32);
        #[link_name = "VICenterWindow"]
        fn vi_center_window();
        #[link_name = "aurora_set_background_input"]
        fn aurora_set_background_input(enabled: bool);

        #[link_name = "AuroraGetRenderSize"]
        fn aurora_render_size(width: *mut u32, height: *mut u32);
        #[link_name = "_ZN4dusk9IsRunningE"]
        static mut is_running: bool;
        #[link_name = "_ZN4dusk8speedrun14g_speedrunInfoE"]
        static mut speedrun_info: u8;
        #[link_name = "_ZN10JUTGamePad13C3ButtonReset19sResetSwitchPushingE"]
        static mut reset_switch_pushing: bool;
        #[link_name = "g_mDoMemCd_control"]
        static memcard_control: u8;
    }

    pub fn audio_fill(out: *mut f32, frames: u32, channels: u32) {
        unsafe {
            audio_fill_host(out, channels as i32, frames as i32);
        }
    }

    pub fn audio_channels() -> i32 {
        unsafe { audio_host_channels() }
    }

    pub fn audio_set_host_audio(enabled: bool) {
        unsafe { audio_set_host(enabled) }
    }

    pub fn preferred_frame_rate() -> f32 {
        unsafe { presentation_preferred_fps() }
    }

    pub fn render_size() -> (u32, u32) {
        let (mut w, mut h) = (0u32, 0u32);
        unsafe { aurora_render_size(&mut w, &mut h) };
        (w, h)
    }

    pub fn open_data_path() -> bool {
        unsafe { data_open_path() }
    }

    pub fn restore_window_size() {
        unsafe {
            vi_set_fullscreen(false);
            vi_set_window_size(640 * 2, 456 * 2);
            vi_center_window();
        }
    }

    pub fn quit_game() {
        unsafe { is_running = false };
    }

    pub fn request_stop() {
        quit_game();
    }

    pub fn set_clothes(value: u8) {
        unsafe {
            meter_set_cloth(value, false);
            let player = game_get_player(0);
            if !player.is_null() {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    player_set_clothes_change(player, 0);
                }));
            }
        }
    }

    pub fn save_card_idle() -> bool {
        // mCardCommand == COMM_NONE_e (0) at control + 0x1FC0
        let command = unsafe {
            *(std::ptr::addr_of!(memcard_control).add(0x1FC0) as *const i32)
        };
        command == 0
    }

    pub fn invalidate_save(name: &str) {
        unsafe extern "C" {
            #[link_name = "_ZN4dusk4mods3svc15invalidate_saveENSt6__ndk117basic_string_viewIcNS2_11char_traitsIcEEEE"]
            fn invalidate_save(name: LibcppStringView);
        }
        unsafe { invalidate_save(LibcppStringView::new(name)) };
    }

    // ------------------------------------------------------------------
    // Config vars: dump/load through the per-type template entry points
    // ------------------------------------------------------------------

    const VAR_BASE_SIZE: usize = 48;

    fn var_impl(var: *const u8) -> *const u8 {
        unsafe { *(var.add(40) as *const *const u8) }
    }

    fn get_var(name: &str) -> *mut u8 {
        unsafe { config_calls::config_get_var(LibcppStringView::new(name)) }
    }

    /// Reads the effective value (respecting the active layer) as raw
    /// T bytes converted to JSON. Mirrors ConfigVar<T> storage:
    /// base(48) then default, value, override fields.
    fn tag_size_align(tag: VarType) -> (usize, usize) {
        match tag {
            VT::Bool | VT::I8 | VT::U8 | VT::EnumGameLanguage | VT::EnumDiscVerificationState
            | VT::EnumFrameInterpMode | VT::EnumLetterboxMode | VT::EnumTouchTargeting
            | VT::EnumMenuScaling | VT::EnumAlwaysGreatspinMode | VT::EnumMagicArmorMode
            | VT::EnumAudioOutputMode => (1, 1),
            VT::I16 | VT::U16 => (2, 2),
            VT::I32 | VT::U32 | VT::F32 | VT::EnumBloomMode | VT::EnumDepthOfFieldMode
            | VT::EnumResampler => (4, 4),
            VT::I64 | VT::U64 | VT::F64 => (8, 8),
            VT::Str => (24, 8),
            VT::Layout => (48, 8),
        }
    }

    fn effective_offset(var: *const u8, tag: VarType) -> usize {
        let (size, align) = tag_size_align(tag);
        let stride = size; // fields are back-to-back after the 48-byte base (all sizes are align-multiples except 1/2-byte types)
        let layer = unsafe { *var.add(33) };
        let field = match layer {
            0 => 0,                // Default -> defaultValue
            1 => 1,                // Value
            _ => 2,                // Override / Speedrun -> overrideValue
        };
        let _ = align;
        VAR_BASE_SIZE + field * stride
    }

    pub fn config_effective_value(name: &str, tag: VarType) -> Option<Value> {
        let var = get_var(name);
        if var.is_null() {
            return None;
        }
        let off = effective_offset(var as *const u8, tag);
        let ptr = unsafe { (var as *const u8).add(off) };
        Some(match tag {
            VT::Bool => json!(unsafe { *ptr } != 0),
            VT::I8 => json!(unsafe { *(ptr as *const i8) } as i64),
            VT::U8 => json!(unsafe { *ptr }),
            VT::I16 => json!(unsafe { *(ptr as *const i16) } as i64),
            VT::U16 => json!(unsafe { *(ptr as *const u16) }),
            VT::I32 => json!(unsafe { *(ptr as *const i32) } as i64),
            VT::U32 => json!(unsafe { *(ptr as *const u32) }),
            VT::I64 => json!(unsafe { *(ptr as *const i64) }),
            VT::U64 => json!(unsafe { *(ptr as *const u64) }),
            VT::F32 => json!(unsafe { *(ptr as *const f32) } as f64),
            VT::F64 => json!(unsafe { *(ptr as *const f64) }),
            VT::Str => json!(unsafe { LibcppString::read_at(ptr) }),
            VT::Layout => return dump_var(name, tag),
            _ => json!(unsafe { *(ptr as *const i32) } as i64),
        })
    }

    pub fn dump_var(name: &str, tag: VarType) -> Option<Value> {
        let var = get_var(name);
        if var.is_null() {
            return None;
        }
        let imp = var_impl(var as *const u8);
        let mut buf = JsonBuf::boxed_zeroed();
        config_calls::dump_for_type(tag, imp, var as *const u8, buf.as_mut_ptr());
        let value = read_json(buf.as_mut_ptr());
        unsafe { destroy_json(buf.as_mut_ptr()) };
        Some(value)
    }

    fn value_fits(tag: VarType, value: &Value) -> bool {
        match tag {
            VT::Bool => value.is_boolean(),
            VT::I8 => value.as_i64().is_some_and(|v| v >= i8::MIN as i64 && v <= i8::MAX as i64) || value.as_f64().is_some_and(f64::is_finite),
            VT::U8 => value.as_u64().is_some_and(|v| v <= u8::MAX as u64) || value.as_i64().is_some_and(|v| (0..=255).contains(&v)),
            VT::I16 => value.as_i64().is_some_and(|v| v >= i16::MIN as i64 && v <= i16::MAX as i64),
            VT::U16 => value.as_u64().is_some_and(|v| v <= u16::MAX as u64) || value.as_i64().is_some_and(|v| (0..=65535).contains(&v)),
            VT::I32 | VT::EnumBloomMode | VT::EnumDepthOfFieldMode | VT::EnumResampler => {
                value.as_i64().is_some_and(|v| v >= i32::MIN as i64 && v <= i32::MAX as i64)
                    || value.is_boolean()
            }
            VT::U32 => value.as_u64().is_some_and(|v| v <= u32::MAX as u64) || value.as_i64().is_some_and(|v| (0..=(u32::MAX as i64)).contains(&v)),
            VT::I64 => value.is_number(),
            VT::U64 => value.is_number(),
            VT::F32 | VT::F64 => value.is_number(),
            VT::Str => value.is_string(),
            VT::Layout => value.is_object(),
            _ => value.is_number() || value.is_boolean(),
        }
    }

    pub fn settings_snapshot() -> Option<Value> {
        let mut out = serde_json::Map::new();
        for (name, tag) in SETTINGS_VARS {
            if *name == "game.touchControlsLayout" {
                continue;
            }
            if let Some(value) = dump_var(name, *tag) {
                out.insert(name.to_string(), value);
            }
        }
        Some(Value::Object(out))
    }

    fn effective_i64(name: &str, tag: VarType) -> i64 {
        config_effective_value(name, tag)
            .and_then(|v| v.as_i64().or_else(|| v.as_u64().map(|u| u as i64)))
            .unwrap_or(0)
    }

    fn effective_bool(name: &str, tag: VarType) -> bool {
        config_effective_value(name, tag)
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    }

    fn master_volume_to_linear(v: f32) -> f32 {
        if v <= 0.0 {
            0.0
        } else {
            (10.0f32).powf((v - 1.0) * 2.0)
        }
    }


    pub fn settings_set(name: &str, value: &Value) -> bool {
        let Some((_, tag)) = SETTINGS_VARS.iter().find(|(n, _)| *n == name) else {
            return false;
        };
        let tag = *tag;
        let var = get_var(name);
        if var.is_null() {
            return false;
        }
        if !value_fits(tag, value) {
            return false;
        }
        let imp = var_impl(var as *const u8);
        let mut fabricated = fabricate_json(value);
        config_calls::load_for_type(tag, imp, var, fabricated.as_mut_ptr());
        unsafe { destroy_fabricated(fabricated) };

        // Side effects (mirrors the old bridge switch).
        match name {
            "video.enableFullscreen" => unsafe {
                vi_set_fullscreen(effective_bool(name, tag));
            },
            "video.lockAspectRatio" => {
                let policy = if effective_bool(name, tag) { 0 } else { 1 };
                aurora_set_viewport_policy_optional(policy);
            }
            "game.internalResolutionScale" => unsafe {
                apply_internal_resolution(effective_i64(name, tag) as i32);
            },
            "game.resampler" => unsafe {
                apply_resampler(effective_i64(name, tag) as i32);
            },
            "audio.masterVolume" => unsafe {
                let volume = effective_i64(name, tag) as f32 / 100.0;
                audio_set_master_volume(master_volume_to_linear(volume));
            },
            "audio.enableReverb" => unsafe {
                audio_set_reverb(effective_bool(name, tag));
            },
            "audio.outputMode" => unsafe {
                audio_reinitialize();
            },
            "game.allowBackgroundInput" => unsafe {
                aurora_set_background_input(effective_bool(name, tag));
            },
            "game.enableFrameInterpolation" | "video.maxFrameRate" => unsafe {
                presentation_update_preference();
            },
            "game.speedrunMode" => unsafe {
                if effective_bool(name, tag) {
                    speedrun_register();
                } else {
                    speedrun_unregister();
                }
            },
            "game.liveSplitEnabled" => unsafe {
                if effective_bool(name, tag) {
                    livesplit_connect(std::ptr::null(), 0);
                } else {
                    livesplit_disconnect();
                }
            },
            "game.enableDiscordPresence" => {
                discord_set_presence(effective_bool(name, tag));
            }
            _ => {}
        }
        unsafe { config_calls::config_save() };
        true
    }

    fn aurora_set_viewport_policy_optional(policy: i32) {
        let sym = std::ffi::CString::new("AuroraSetViewportPolicy").unwrap_or_default();
        let addr = unsafe { crate::bridge::ffi::dlsym(std::ptr::null_mut(), sym.as_ptr()) };
        if addr.is_null() {
            return;
        }
        let call: unsafe extern "C" fn(i32) = unsafe { std::mem::transmute(addr) };
        unsafe { call(policy) };
    }

    fn discord_set_presence(enabled: bool) {
        // dusk::discord::{initialize,shutdown} may not be linked in this
        // build; resolve at runtime and skip when absent.
        let symbol = if enabled {
            "_ZN4dusk7discord10initializeEv"
        } else {
            "_ZN4dusk7discord8shutdownEv"
        };
        let sym = std::ffi::CString::new(symbol).unwrap_or_default();
        let addr = unsafe { crate::bridge::ffi::dlsym(std::ptr::null_mut(), sym.as_ptr()) };
        if !addr.is_null() {
            let call: unsafe extern "C" fn() = unsafe { std::mem::transmute(addr) };
            unsafe { call() };
        }
    }

    pub fn settings_save() {
        unsafe { config_calls::config_save() };
    }

    pub fn reset_switch_push() {
        unsafe { reset_switch_pushing = true };
    }

    pub fn speedrun_zero_info() {
        unsafe {
            let ptr = std::ptr::addr_of_mut!(speedrun_info);
            std::ptr::write_bytes(ptr, 0, 64);
        }
    }

    pub fn speedrun_reset_run() -> bool {
        speedrun_zero_info();
        unsafe { speedrun_reset_for_mode() };
        reset_switch_push();
        true
    }

    // ------------------------------------------------------------------
    // Prelaunch state + disc verification + game modes
    // ------------------------------------------------------------------

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct DiscInfoMirror {
        platform: i32,
        region: u8,
        revision: u8,
        _pad: [u8; 2],
        game_id: LibcppString,
    }
    const _: () = assert!(std::mem::size_of::<DiscInfoMirror>() == 32);

    #[repr(C)]
    struct PrelaunchStateMirror {
        initialized: bool,
        first_launch: bool,
        _pad0: [u8; 6],
        configured_disc_path: LibcppString,
        configured_disc_can_launch: bool,
        _pad1: [u8; 7],
        configured_disc_info: DiscInfoMirror,
        configured_disc_validation: i32,
        _pad2: [u8; 4],
        active_disc_path: LibcppString,
        active_disc_info: DiscInfoMirror,
        initial_language: u8,
        unavailable_language: u8,
        _pad3: [u8; 6],
        pending_language_notice: bool,
        _pad4: [u8; 7],
        initial_graphics_backend: LibcppString,
        initial_card_file_type: i32,
        _pad5: [u8; 4],
        error_string: LibcppString,
        pending_disc_path: LibcppString,
        pending_disc_info: DiscInfoMirror,
        pending_disc_validation: i32,
        _pad6: [u8; 4],
        return_to_prelaunch_on_reset: bool,
    }
    const _: () = assert!(std::mem::offset_of!(PrelaunchStateMirror, configured_disc_path) == 8);
    const _: () = assert!(std::mem::offset_of!(PrelaunchStateMirror, configured_disc_info) == 40);
    const _: () = assert!(std::mem::offset_of!(PrelaunchStateMirror, active_disc_path) == 80);
    const _: () = assert!(std::mem::offset_of!(PrelaunchStateMirror, active_disc_info) == 104);
    const _: () = assert!(std::mem::offset_of!(PrelaunchStateMirror, unavailable_language) == 137);
    const _: () = assert!(std::mem::offset_of!(PrelaunchStateMirror, error_string) == 184);
    const _: () = assert!(std::mem::offset_of!(PrelaunchStateMirror, pending_disc_info) == 232);
    const _: () = assert!(std::mem::offset_of!(PrelaunchStateMirror, return_to_prelaunch_on_reset) == 272);

    const VAL_UNKNOWN: i32 = 0;
    const VAL_IO_ERROR: i32 = 1;
    const VAL_INVALID_IMAGE: i32 = 2;
    const VAL_WRONG_GAME: i32 = 3;
    const VAL_WRONG_VERSION: i32 = 4;
    const VAL_CANCELED: i32 = 5;
    const VAL_HASH_MISMATCH: i32 = 6;
    const VAL_SUCCESS: i32 = 7;

    unsafe extern "C" {
        #[link_name = "_ZN4dusk2ui15prelaunch_stateEv"]
        fn prelaunch_state() -> *mut PrelaunchStateMirror;
        #[link_name = "_ZN4dusk2ui18is_restart_pendingEv"]
        fn ui_is_restart_pending() -> bool;
        #[link_name = "_ZN4dusk2ui29refresh_configured_disc_stateEv"]
        fn ui_refresh_disc_state();
        #[link_name = "_ZN4dusk8language13language_nameENS_12GameLanguageE"]
        fn language_name(language: u8) -> *const c_char;
        #[link_name = "_ZN4dusk3iso8validateEPKcRN8borealis4disc8ProgressERNS0_8DiscInfoE"]
        fn iso_validate(path: *const c_char, progress: *mut u8, info: *mut u8) -> u8;
        #[link_name = "_ZN4dusk3iso22log_verification_stateENSt6__ndk117basic_string_viewIcNS1_11char_traitsIcEEEENS_21DiscVerificationStateE"]
        fn iso_log_verification(path: LibcppStringView, state: u8);
        #[link_name = "_ZN4dusk8gamemode15GameModeManager18setCurrentGameModeERKNSt6__ndk112basic_stringIcNS2_11char_traitsIcEENS2_9allocatorIcEEEE"]
        fn gamemode_set_current(manager: *mut u8, id: *const u8) -> bool;
        #[link_name = "_ZN4dusk8gamemode17g_GameModeManagerE"]
        static mut game_mode_manager: u8;
        #[link_name = "_ZN4dusk6config9ConfigVarINSt6__ndk112basic_stringIcNS2_11char_traitsIcEENS2_9allocatorIcEEEEE8setValueES8_b"]
        fn config_string_set_value(this: *mut u8, value: *const u8, replace_override: bool);
        #[link_name = "_ZN4dusk6config9ConfigVarINS_21DiscVerificationStateEE8setValueES2_b"]
        fn config_disc_verification_set_value(this: *mut u8, value: u8, replace_override: bool);
    }

    fn state_str(field: *const LibcppString) -> String {
        unsafe { LibcppString::read_at(field as *const u8) }
    }

    unsafe fn assign_string(field: *mut LibcppString, value: &str) {
        unsafe {
            LibcppString::destroy_at(field as *mut u8);
            LibcppString::write_into(field as *mut u8, value);
        }
    }

    unsafe fn assign_disc_info(field: *mut DiscInfoMirror, bytes: &[u8; 32]) {
        unsafe {
            LibcppString::destroy_at(field.cast::<u8>().add(8));
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), field.cast::<u8>(), 32);
        }
    }

    fn disc_error_message(validation: i32) -> &'static str {
        match validation {
            VAL_IO_ERROR => "Unable to read the selected file.",
            VAL_INVALID_IMAGE => "The selected file is not a valid disc image.",
            VAL_WRONG_GAME => "The selected game is not supported by Dusklight.",
            VAL_WRONG_VERSION => "Dusklight does not currently support the Wii's Korean version.",
            VAL_CANCELED => {
                "Disc verification was canceled. Dusklight cannot guarantee the selected disc \
                 image is compatible."
            }
            VAL_HASH_MISMATCH => {
                "The selected disc image did not pass hash verification. It may be corrupt or \
                 modified."
            }
            VAL_SUCCESS => "The selected disc image is valid.",
            _ => "The selected disc image could not be validated.",
        }
    }

    fn verification_to_config(validation: i32) -> u8 {
        match validation {
            VAL_SUCCESS => 1,
            VAL_HASH_MISMATCH => 2,
            _ => 0,
        }
    }

    struct ModeEntry {
        id: String,
        full_name: String,
        save_name: String,
        on_play_fn: *const u8,
    }

    fn manager_ptr() -> *mut u8 {
        unsafe { std::ptr::addr_of_mut!(game_mode_manager) }
    }

    fn registered_modes() -> Vec<ModeEntry> {
        let manager = manager_ptr();
        let tree = unsafe { manager.add(24) };
        let mut modes = Vec::new();
        let mut iter = unsafe { TreeIter::new(tree) };
        while let Some(node) = iter.next() {
            let base = node + TREE_VALUE_OFF;
            modes.push(ModeEntry {
                id: unsafe { LibcppString::read_at((base) as *const u8) },
                full_name: unsafe { LibcppString::read_at((base + 24) as *const u8) },
                save_name: unsafe { LibcppString::read_at((base + 48) as *const u8) },
                on_play_fn: unsafe { *((base + 128 + 24) as *const *const u8) },
            });
        }
        modes
    }

    fn ordered_modes() -> Vec<ModeEntry> {
        let mut modes = registered_modes();
        if let Some(pos) = modes.iter().position(|m| m.id == "vanilla") {
            let vanilla = modes.remove(pos);
            modes.insert(0, vanilla);
        }
        modes
    }

    fn current_mode_id() -> String {
        let manager = manager_ptr();
        let current = unsafe { LibcppString::read_at(manager) };
        let modes = registered_modes();
        if modes.iter().any(|m| m.id == current) {
            current
        } else {
            "vanilla".to_string()
        }
    }

    fn invoke_on_play(mode: &ModeEntry) -> bool {
        if mode.on_play_fn.is_null() {
            return true;
        }
        let vtable = unsafe { *(mode.on_play_fn as *const *const usize) };
        if vtable.is_null() {
            return true;
        }
        let slot = unsafe { *vtable.add(6) };
        if slot == 0 {
            return true;
        }
        let call: unsafe extern "C" fn(*const u8) -> bool =
            unsafe { std::mem::transmute(slot) };
        unsafe { call(mode.on_play_fn) }
    }

    fn region_name(region: u8) -> &'static str {
        match region {
            0 => "USA",
            1 => "EUR",
            2 => "JPN",
            3 => "KOR",
            _ => "Unknown",
        }
    }

    fn cstr_to_string(ptr: *const c_char) -> String {
        if ptr.is_null() {
            return String::new();
        }
        unsafe { std::ffi::CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }

    pub fn prelaunch_info() -> Option<Value> {
        let state = unsafe { prelaunch_state() };
        if state.is_null() {
            return None;
        }
        let modes = ordered_modes();
        let current_mode = current_mode_id();
        let modes_json: Vec<Value> = modes
            .iter()
            .map(|m| json!({"id": m.id, "name": m.full_name, "saveName": m.save_name}))
            .collect();
        let info = unsafe { (state as *const u8).add(40) as *const DiscInfoMirror };
        let game_id = unsafe { LibcppString::read_at(info.cast::<u8>().add(8)) };
        let region = unsafe { (*info).region };
        let revision = unsafe { (*info).revision };
        let configured_path = state_str(unsafe { &(*state).configured_disc_path });
        let active_path = state_str(unsafe { &(*state).active_disc_path });
        Some(json!({
            "configuredDiscPath": configured_path,
            "configuredDiscCanLaunch": unsafe { (*state).configured_disc_can_launch },
            "validation": unsafe { (*state).configured_disc_validation },
            "activeDiscPath": active_path,
            "discChanged": !active_path.is_empty() && configured_path != active_path,
            "restartPending": unsafe { ui_is_restart_pending() },
            "errorString": state_str(unsafe { &(*state).error_string }),
            "pendingDiscPath": state_str(unsafe { &(*state).pending_disc_path }),
            "pendingValidation": unsafe { (*state).pending_disc_validation },
            "languageNotice": unsafe { (*state).pending_language_notice },
            "currentMode": current_mode,
            "modes": modes_json,
            "canCycleModes": !active_path.is_empty() && modes.len() > 1,
            "modsInitialized": mods_initialized(),
            "discDetail": format!("{} • {} Rev. {}", game_id, region_name(region), revision),
            "langUnavailable": cstr_to_string(unsafe { language_name((*state).unavailable_language) }),
            "langCurrent": cstr_to_string(unsafe {
                language_name(
                    config_effective_value("game.language", VT::EnumGameLanguage)
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as u8,
                )
            }),
            "discGameId": game_id,
        }))
    }

    static DISC_VERIFY_RESULT: Mutex<Option<(String, [u8; 32], i32)>> = Mutex::new(None);
    static DISC_VERIFY_THREAD: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

    pub fn prelaunch_set_disc(path: &str) -> bool {
        if let Some(handle) = DISC_VERIFY_THREAD.lock().unwrap().take() {
            let _ = handle.join();
        }
        let path_owned = path.to_string();
        let handle = std::thread::spawn(move || {
            let c_path = std::ffi::CString::new(path_owned.clone()).unwrap_or_default();
            let progress = alloc_bytes(24);
            unsafe { std::ptr::write_bytes(progress, 0, 24) };
            let info = alloc_bytes(32);
            unsafe { std::ptr::write_bytes(info, 0, 32) };
            let validation = unsafe {
                iso_validate(c_path.as_ptr(), progress, info) as i32
            };
            let mut bytes = [0u8; 32];
            unsafe { std::ptr::copy_nonoverlapping(info, bytes.as_mut_ptr(), 32) };
            *DISC_VERIFY_RESULT.lock().unwrap() = Some((path_owned, bytes, validation));
        });
        *DISC_VERIFY_THREAD.lock().unwrap() = Some(handle);
        true
    }

    pub fn prelaunch_apply_disc_result() {
        let Some((path, info_bytes, validation)) =
            DISC_VERIFY_RESULT.lock().unwrap().take()
        else {
            return;
        };
        let state = unsafe { prelaunch_state() };
        if state.is_null() {
            return;
        }
        unsafe {
            if validation == VAL_HASH_MISMATCH || validation == VAL_CANCELED {
                assign_string(&mut (*state).pending_disc_path, &path);
                assign_disc_info(&mut (*state).pending_disc_info, &info_bytes);
                (*state).pending_disc_validation = validation;
                assign_string(&mut (*state).error_string, disc_error_message(validation));
                return;
            }
            if validation == VAL_SUCCESS {
                assign_string(&mut (*state).configured_disc_path, &path);
                (*state).configured_disc_can_launch = true;
                assign_disc_info(&mut (*state).configured_disc_info, &info_bytes);
                (*state).configured_disc_validation = validation;
                let active = LibcppString::read_at((&(*state).active_disc_path) as *const _ as *const u8);
                if active.is_empty() || active == path {
                    assign_string(&mut (*state).active_disc_path, &path);
                    assign_disc_info(&mut (*state).active_disc_info, &info_bytes);
                }
                let previous_path = dump_var("backend.isoPath", VT::Str)
                    .and_then(|v| v.as_str().map(|s| s.to_string()))
                    .unwrap_or_default();
                let previous_verification = dump_var("backend.isoVerification", VT::EnumDiscVerificationState)
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as u8;
                let verification = verification_to_config(validation);
                let iso_var = get_var("backend.isoPath");
                if !iso_var.is_null() {
                    let fabricated = LibcppString::fabricate(&path);
                    config_string_set_value(
                        iso_var,
                        fabricated,
                        true,
                    );
                }
                let ver_var = get_var("backend.isoVerification");
                if !ver_var.is_null() {
                    config_disc_verification_set_value(ver_var, verification, true);
                }
                config_calls::config_save();
                if previous_path != path || previous_verification != verification {
                    iso_log_verification(LibcppStringView::new(&path), verification);
                }
                assign_string(&mut (*state).error_string, "");
                assign_string(&mut (*state).pending_disc_path, "");
                LibcppString::destroy_at((&mut (*state).pending_disc_info as *mut DiscInfoMirror).cast::<u8>().add(8));
                std::ptr::write_bytes((&mut (*state).pending_disc_info as *mut DiscInfoMirror).cast::<u8>(), 0, 32);
                (*state).pending_disc_validation = VAL_UNKNOWN;
                ui_refresh_disc_state();
                return;
            }
            assign_string(&mut (*state).pending_disc_path, "");
            LibcppString::destroy_at((&mut (*state).pending_disc_info as *mut DiscInfoMirror).cast::<u8>().add(8));
            std::ptr::write_bytes((&mut (*state).pending_disc_info as *mut DiscInfoMirror).cast::<u8>(), 0, 32);
            (*state).pending_disc_validation = VAL_UNKNOWN;
            assign_string(&mut (*state).error_string, disc_error_message(validation));
        }
    }

    pub fn prelaunch_cycle_mode(delta: i32) -> bool {
        let modes = ordered_modes();
        if modes.len() <= 1 {
            return false;
        }
        let current = current_mode_id();
        let index = modes.iter().position(|m| m.id == current).unwrap_or(0) as i32;
        let wrapped = (index + delta).rem_euclid(modes.len() as i32) as usize;
        let id = LibcppString::fabricate(&modes[wrapped].id);
        unsafe { gamemode_set_current(manager_ptr(), id) }
    }

    pub fn prelaunch_try_play() -> i32 {
        let state = unsafe { prelaunch_state() };
        if state.is_null() {
            return 0;
        }
        let active = state_str(unsafe { &(*state).active_disc_path });
        if active.is_empty() {
            return 0;
        }
        let current_id = current_mode_id();
        let modes = registered_modes();
        if let Some(mode) = modes.iter().find(|m| m.id == current_id) {
            if !invoke_on_play(mode) {
                let vanilla = LibcppString::fabricate("vanilla");
                unsafe {
                    gamemode_set_current(manager_ptr(), vanilla);
                }
                return 2;
            }
        }
        1
    }

    pub fn prelaunch_confirm_mismatch() -> bool {
        let state = unsafe { prelaunch_state() };
        if state.is_null() {
            return false;
        }
        unsafe {
            let path = state_str(&(*state).pending_disc_path);
            if path.is_empty() {
                return false;
            }
            let info_bytes: [u8; 32] = std::ptr::read(
                (&(*state).pending_disc_info) as *const DiscInfoMirror as *const [u8; 32],
            );
            let validation = (*state).pending_disc_validation;
            assign_string(&mut (*state).pending_disc_path, "");
            LibcppString::destroy_at((&mut (*state).pending_disc_info as *mut DiscInfoMirror).cast::<u8>().add(8));
            std::ptr::write_bytes((&mut (*state).pending_disc_info as *mut DiscInfoMirror).cast::<u8>(), 0, 32);
            (*state).pending_disc_validation = VAL_UNKNOWN;
            assign_string(&mut (*state).error_string, "");
            assign_string(&mut (*state).configured_disc_path, &path);
            (*state).configured_disc_can_launch = true;
            assign_disc_info(&mut (*state).configured_disc_info, &info_bytes);
            (*state).configured_disc_validation = validation;
            let active = state_str(&(*state).active_disc_path);
            if active.is_empty() || active == path {
                assign_string(&mut (*state).active_disc_path, &path);
                assign_disc_info(&mut (*state).active_disc_info, &info_bytes);
            }
            let iso_var = get_var("backend.isoPath");
            if !iso_var.is_null() {
                let fabricated = LibcppString::fabricate(&path);
                config_string_set_value(iso_var, fabricated, true);
            }
            let ver_var = get_var("backend.isoVerification");
            if !ver_var.is_null() {
                let value = if validation == VAL_SUCCESS { 1 } else { 2 };
                config_disc_verification_set_value(ver_var, value, true);
            }
            config_calls::config_save();
            ui_refresh_disc_state();
        }
        true
    }

    pub fn is_restart_pending() -> bool {
        unsafe { ui_is_restart_pending() }
    }

    pub fn reset_to_prelaunch_flag() {
        let state = unsafe { prelaunch_state() };
        if !state.is_null() {
            unsafe { (*state).return_to_prelaunch_on_reset = true };
        }
    }

    // ------------------------------------------------------------------
    // Mods loader / queue / catalog / console / logs
    // ------------------------------------------------------------------

    unsafe extern "C" {
        #[link_name = "_ZN4dusk4mods9ModLoader8instanceEv"]
        fn modloader_instance() -> *mut u8;
        #[link_name = "_ZN4dusk4mods9ModLoader14request_enableENSt6__ndk117basic_string_viewIcNS2_11char_traitsIcEEEE"]
        fn modloader_request_enable(this: *mut u8, id: LibcppStringView);
        #[link_name = "_ZN4dusk4mods9ModLoader15request_disableENSt6__ndk117basic_string_viewIcNS2_11char_traitsIcEEEE"]
        fn modloader_request_disable(this: *mut u8, id: LibcppStringView);
        #[link_name = "_ZN4dusk4mods9ModLoader17request_uninstallENSt6__ndk117basic_string_viewIcNS2_11char_traitsIcEEEE"]
        fn modloader_request_uninstall(this: *mut u8, id: LibcppStringView) -> SharedPtrRet;
        #[link_name = "_ZN4dusk4mods9ModLoader14request_reloadENSt6__ndk117basic_string_viewIcNS2_11char_traitsIcEEEE"]
        fn modloader_request_reload(this: *mut u8, id: LibcppStringView) -> SharedPtrRet;
        #[link_name = "_ZN4dusk4mods9ModLoader15request_installENSt6__ndk14__fs10filesystem4pathENS2_8optionalINS0_18UpdatePreconditionEEE"]
        fn modloader_request_install(this: *mut u8, path: *const u8, update: *const u8) -> SharedPtrRet;
        #[link_name = "_ZNK4dusk4mods9ModLoader13can_uninstallERKNS0_9LoadedModE"]
        fn modloader_can_uninstall(this: *const u8, loaded: *const u8) -> bool;
        #[link_name = "_ZN4dusk4mods5queue5itemsEv"]
        fn queue_items() -> VecMirror;
        #[link_name = "_ZN4dusk4mods5queue7enqueueENS1_7RequestEPNSt6__ndk112basic_stringIcNS3_11char_traitsIcEENS3_9allocatorIcEEEE"]
        fn queue_enqueue(request: *const u8, key: *mut u8) -> bool;
        #[link_name = "_ZN4dusk4mods5queue5pauseENSt6__ndk117basic_string_viewIcNS2_11char_traitsIcEEEE"]
        fn queue_pause(id: LibcppStringView);
        #[link_name = "_ZN4dusk4mods5queue6resumeENSt6__ndk117basic_string_viewIcNS2_11char_traitsIcEEEE"]
        fn queue_resume(id: LibcppStringView);
        #[link_name = "_ZN4dusk4mods5queue5retryENSt6__ndk117basic_string_viewIcNS2_11char_traitsIcEEEE"]
        fn queue_retry(id: LibcppStringView);
        #[link_name = "_ZN4dusk4mods5queue6cancelENSt6__ndk117basic_string_viewIcNS2_11char_traitsIcEEEE"]
        fn queue_cancel(id: LibcppStringView);
        #[link_name = "_ZN4dusk4mods5queue5clearENSt6__ndk117basic_string_viewIcNS2_11char_traitsIcEEEE"]
        fn queue_clear(id: LibcppStringView);
        #[link_name = "_ZN4dusk4mods7catalog10fetch_pageENS1_5QueryE"]
        fn catalog_fetch_page(query: *const u8) -> TaskMirror;
        #[link_name = "_ZN4dusk4mods7catalog12fetch_detailENSt6__ndk112basic_stringIcNS2_11char_traitsIcEENS2_9allocatorIcEEEE"]
        fn catalog_fetch_detail(id: *const u8) -> TaskMirror;
        #[link_name = "_ZN4dusk4mods7catalog24supports_native_installsEv"]
        fn catalog_supports_native() -> bool;
        #[link_name = "_ZN4dusk10runCommandENSt6__ndk117basic_string_viewIcNS0_11char_traitsIcEEEERNS_12CommandStateERKNS0_8functionIFvNS0_12basic_stringIcS3_NS0_9allocatorIcEEEEEEE"]
        fn run_command(cmd: LibcppStringView, state: *mut u8, output: *const u8);
        #[link_name = "_ZN4dusk4mods3log10copy_sinceEmRNSt6__ndk16vectorINS1_4LineENS2_9allocatorIS4_EEEE"]
        fn log_copy_since(since: u64, out: *mut u8) -> [u64; 2];
        #[link_name = "_ZN4dusk4mods3log3idsEv"]
        fn log_ids() -> VecMirror;
        #[link_name = "_ZN4dusk4mods3log5clearEv"]
        fn log_clear();
        #[link_name = "_ZdlPv"]
        fn operator_delete_raw(ptr: *mut c_void);
    }

    fn loader_ptr() -> *mut u8 {
        unsafe { modloader_instance() }
    }

    pub fn mods_initialized() -> bool {
        let loader = loader_ptr();
        if loader.is_null() {
            return false;
        }
        unsafe { *loader.add(153) != 0 }
    }

    fn mods_generation() -> u64 {
        let loader = loader_ptr();
        if loader.is_null() {
            return 0;
        }
        unsafe { *(loader.add(144) as *const u64) }
    }

    // LoadedMod offsets (see mod_loader.hpp).
    const LM_CVAR_ENABLED: usize = 296;
    const LM_ACTIVE: usize = 312;
    const LM_LOAD_FAILED: usize = 313;
    const LM_FAILURE_REASON: usize = 320;
    const LM_SUSPENDED: usize = 347;

    fn loaded_mod_is_enabled(loaded: *const u8) -> bool {
        let cvar = unsafe { *(loaded.add(LM_CVAR_ENABLED) as *const *const u8) };
        if cvar.is_null() {
            return false;
        }
        let layer = unsafe { *cvar.add(33) };
        let off = match layer {
            0 => 48,
            1 => 49,
            _ => 50,
        };
        unsafe { *cvar.add(off) != 0 }
    }

    struct LoadedModInfo {
        id: String,
        name: String,
        version: String,
        author: String,
        description: String,
        active: bool,
        load_failed: bool,
        failure_reason: String,
        enabled: bool,
        suspended: bool,
        ptr: *const u8,
    }

    fn loaded_mods() -> Vec<LoadedModInfo> {
        let loader = loader_ptr();
        let mut out = Vec::new();
        if loader.is_null() {
            return out;
        }
        let vec_ptr = loader;
        let begin = unsafe { vec_begin(vec_ptr) };
        let count = unsafe { vec_len(vec_ptr, 8) };
        for i in 0..count {
            let slot = unsafe { begin.add(i * 8) as *const *const u8 };
            let loaded = unsafe { *slot };
            if loaded.is_null() {
                continue;
            }
            let meta = loaded;
            out.push(LoadedModInfo {
                id: unsafe { LibcppString::read_at(meta) },
                name: unsafe { LibcppString::read_at(meta.add(24)) },
                version: unsafe { LibcppString::read_at(meta.add(48)) },
                author: unsafe { LibcppString::read_at(meta.add(72)) },
                description: unsafe { LibcppString::read_at(meta.add(96)) },
                active: unsafe { *loaded.add(LM_ACTIVE) != 0 },
                load_failed: unsafe { *loaded.add(LM_LOAD_FAILED) != 0 },
                failure_reason: unsafe { LibcppString::read_at(loaded.add(LM_FAILURE_REASON)) },
                enabled: loaded_mod_is_enabled(loaded),
                suspended: unsafe { *loaded.add(LM_SUSPENDED) != 0 },
                ptr: loaded,
            });
        }
        out
    }

    pub fn mod_version(id: &str) -> String {
        loaded_mods()
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.version.clone())
            .unwrap_or_default()
    }

    // Queue Item layout (queue.hpp): 5 strings, state i32, pad, u64 x2,
    // message string, retry i32, local bool, pad, optional<Icon>.
    const ITEM_SIZE: usize = 216;
    const ITEM_ICON_OFF: usize = 176;

    fn queue_items_snapshot() -> Vec<Value> {
        let vec_buf = unsafe { queue_items() };
        let len = unsafe { vec_len(&vec_buf as *const VecMirror as *const u8, ITEM_SIZE) };
        let begin = unsafe { vec_begin(&vec_buf as *const VecMirror as *const u8) };
        let mut out = Vec::new();
        if !begin.is_null() {
            for i in 0..len {
                let item = unsafe { begin.add(i * ITEM_SIZE) };
                let text = |off: usize| unsafe { LibcppString::read_at(item.add(off)) };
                out.push(json!({
                    "key": text(0),
                    "modId": text(24),
                    "name": text(48),
                    "version": text(72),
                    "state": unsafe { *(item.add(120) as *const i32) },
                    "completed": unsafe { *(item.add(128) as *const u64) },
                    "total": unsafe { *(item.add(136) as *const u64) },
                    "message": text(144),
                }));
                // Icon string cleanup is covered by destroy below.
            }
            // Destroy the returned vector contents (strings/optionals)
            // and the buffer itself.
            for i in 0..len {
                let item = unsafe { begin.add(i * ITEM_SIZE) as *mut u8 };
                unsafe {
                    for off in [0usize, 24, 48, 72, 96, 144] {
                        LibcppString::destroy_at(item.add(off));
                    }
                    if *item.add(ITEM_ICON_OFF + 32) != 0 {
                        LibcppString::destroy_at(item.add(ITEM_ICON_OFF));
                    }
                }
            }
            unsafe { operator_delete_raw(begin as *mut c_void) };
        }
        out
    }

    pub fn mods_snapshot() -> Option<Value> {
        let loader = loader_ptr();
        if loader.is_null() {
            return None;
        }
        let mods: Vec<Value> = loaded_mods()
            .iter()
            .map(|m| {
                json!({
                    "id": m.id,
                    "name": m.name,
                    "version": m.version,
                    "author": m.author,
                    "description": m.description,
                    "active": m.active,
                    "loadFailed": m.load_failed,
                    "failureReason": m.failure_reason,
                    "enabled": m.enabled,
                    "suspended": m.suspended,
                    "canUninstall": unsafe { modloader_can_uninstall(loader, m.ptr) },
                })
            })
            .collect();
        Some(json!({
            "generation": mods_generation(),
            "initialized": mods_initialized(),
            "mods": mods,
            "queue": queue_items_snapshot(),
        }))
    }

    pub fn mod_set_enabled(id: &str, enabled: bool) {
        let loader = loader_ptr();
        if loader.is_null() {
            return;
        }
        unsafe {
            if enabled {
                modloader_request_enable(loader, LibcppStringView::new(id));
            } else {
                modloader_request_disable(loader, LibcppStringView::new(id));
            }
        }
    }

    pub fn mod_uninstall(id: &str) {
        let loader = loader_ptr();
        if !loader.is_null() {
            unsafe {
                let _ = modloader_request_uninstall(loader, LibcppStringView::new(id));
            }
        }
    }

    pub fn mod_reload(id: &str) {
        let loader = loader_ptr();
        if !loader.is_null() {
            unsafe {
                let _ = modloader_request_reload(loader, LibcppStringView::new(id));
            }
        }
    }

    pub fn mod_install(path: &str) {
        let loader = loader_ptr();
        if loader.is_null() {
            return;
        }
        // std::filesystem::path is a string wrapper: fabricate its
        // string member (first member at offset 0) and pass empty
        // optional<UpdatePrecondition> (engaged byte 0 after a
        // zeroed payload area).
        let path_string = LibcppString::fabricate(path);
        let mut update_optional = [0u8; 96];
        unsafe {
            let _ = modloader_request_install(loader, path_string, update_optional.as_mut_ptr());
        }
    }

    pub fn queue_action(key: &str, action: i32) {
        unsafe {
            match action {
                0 => queue_pause(LibcppStringView::new(key)),
                1 => queue_resume(LibcppStringView::new(key)),
                2 => queue_retry(LibcppStringView::new(key)),
                3 => queue_cancel(LibcppStringView::new(key)),
                4 => queue_clear(LibcppStringView::new(key)),
                _ => {}
            }
        }
    }

    // -- Catalog tasks -------------------------------------------------
    // borealis::Task<T> { shared_ptr<TaskState> @0, shared_ptr<TaskSignals> @16 }
    // TaskState { atomic<status> @0 (i32), mutex @8 (40B), optional<T> @48,
    //             exception_ptr @48+sizeof(optional<T>) }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct TaskMirror {
        words: [u8; 32],
    }
    static CATALOG_TASK: Mutex<Option<TaskMirror>> = Mutex::new(None);
    static CATALOG_STARTED: AtomicBool = AtomicBool::new(false);
    static CATALOG_DETAIL: Mutex<Option<TaskMirror>> = Mutex::new(None);
    static CATALOG_DETAIL_STARTED: AtomicBool = AtomicBool::new(false);
    static CATALOG_DETAIL_JSON: Mutex<Option<Value>> = Mutex::new(None);

    fn task_status(task: &TaskMirror) -> i32 {
        let state = usize::from_le_bytes(task.words[0..8].try_into().unwrap());
        if state == 0 {
            return -1;
        }
        unsafe {
            std::sync::atomic::AtomicI32::from_ptr(state as *mut i32)
                .load(std::sync::atomic::Ordering::Acquire)
        }
    }

    fn task_result_ptr(task: &TaskMirror) -> usize {
        usize::from_le_bytes(task.words[0..8].try_into().unwrap())
    }

    fn store_task(slot: &Mutex<Option<TaskMirror>>, task: TaskMirror) {
        *slot.lock().unwrap() = Some(task);
    }

    pub fn catalog_fetch(search: &str, category: &str, sort: i32, page: i32) {
        // Query { string search; string category; Sort sort; int page;
        //         bool thisDevice; bool includeNatives; } = 64 bytes.
        let mut query = [0u8; 64];
        unsafe {
            LibcppString::write_into(query.as_mut_ptr(), search);
            LibcppString::write_into(query.as_mut_ptr().add(24), category);
            *(query.as_mut_ptr().add(48) as *mut i32) = sort;
            *(query.as_mut_ptr().add(52) as *mut i32) = if page > 0 { page } else { 1 };
            *query.as_mut_ptr().add(56) = 1;
            *query.as_mut_ptr().add(57) = 1;
            let task = catalog_fetch_page(query.as_ptr());
            store_task(&CATALOG_TASK, task);
        }
        CATALOG_STARTED.store(true, Ordering::Release);
    }

    pub fn catalog_detail_start(id: &str) {
        let fabricated = LibcppString::fabricate(id);
        let task = unsafe { catalog_fetch_detail(fabricated) };
        store_task(&CATALOG_DETAIL, task);
        CATALOG_DETAIL_STARTED.store(true, Ordering::Release);
        *CATALOG_DETAIL_JSON.lock().unwrap() = None;
    }

    // Catalog struct mirrors (sizes asserted at compile time).
    #[repr(C)]
    struct CatCategory {
        slug: LibcppString,
        name: LibcppString,
        mod_count: u64,
    }
    #[repr(C)]
    struct CatAuthor {
        name: LibcppString,
        handle: LibcppString,
        official: bool,
    }
    #[repr(C)]
    struct CatImageSource {
        width: u32,
        _pad: u32,
        png_url: LibcppString,
    }
    #[repr(C)]
    struct CatImage {
        width: i32,
        height: i32,
        sources: [u8; 24],
    }
    #[repr(C)]
    struct CatOptionalImage {
        image: CatImage,
        engaged: bool,
    }
    #[repr(C)]
    struct CatTag {
        slug: LibcppString,
        name: LibcppString,
    }
    #[repr(C)]
    struct CatMod {
        id: LibcppString,
        name: LibcppString,
        version: LibcppString,
        author: CatAuthor,
        summary: LibcppString,
        category: CatOptionalCategory,
        tags: [u8; 24],
        downloads: u64,
        endorsements: u64,
        published_at: LibcppString,
        updated_at: LibcppString,
        package_size: u64,
        contains_native: bool,
        _pad: [u8; 7],
        supported_platforms: [u8; 24],
        icon: [u8; 40],
        banner: [u8; 40],
    }
    #[repr(C)]
    struct CatOptionalCategory {
        category: CatCategory,
        engaged: bool,
    }
    const _: () = assert!(std::mem::size_of::<CatMod>() == 424);
    const _: () = assert!(std::mem::size_of::<CatOptionalCategory>() == 64);
    const _: () = assert!(std::mem::size_of::<CatAuthor>() == 56);

    fn cat_mod_json(m: *const u8) -> Value {
        let read = |off: usize| unsafe { LibcppString::read_at(m.add(off)) };
        json!({
            "id": read(0),
            "name": read(24),
            "version": read(48),
            "author": {"name": read(72)},
            "summary": read(128),
            "downloads": unsafe { *(m.add(240) as *const u64) },
            "endorsements": unsafe { *(m.add(248) as *const u64) },
            "packageSize": unsafe { *(m.add(304) as *const u64) },
            "nativeCode": unsafe { *m.add(312) != 0 },
        })
    }

    fn poll_task(
        slot: &Mutex<Option<TaskMirror>>,
        started: &AtomicBool,
        optional_size: usize,
        read_result: impl FnOnce(*const u8) -> Value,
        error_text: &str,
    ) -> Value {
        if !started.load(Ordering::Acquire) {
            return json!({"state": "idle"});
        }
        let guard = slot.lock().unwrap();
        let Some(task) = guard.as_ref() else {
            return json!({"state": "idle"});
        };
        let status = task_status(task);
        if status != 1 {
            if status < 0 {
                return json!({"state": "idle"});
            }
            return json!({"state": "loading"});
        }
        let state_ptr = task_result_ptr(task);
        // optional_size is sizeof(T) of the wrapped result type; the
        // optional<T> wrapper is align_up(optional_size + 1, 8) bytes.
        let exception_off = 48 + ((optional_size + 1 + 7) & !7usize);
        let exception_ptr = unsafe { *((state_ptr + exception_off) as *const usize) };
        started.store(false, Ordering::Release);
        if exception_ptr != 0 {
            return json!({"state": "error", "error": error_text});
        }
        let result = read_result((state_ptr + 48) as *const u8);
        // Mark consumed (leaking the fairly-held result storage by
        // design; see module notes) so the producer side is complete.
        unsafe {
            std::sync::atomic::AtomicI32::from_ptr(state_ptr as *mut i32)
                .store(2, std::sync::atomic::Ordering::Release);
        }
        result
    }

    pub fn catalog_poll() -> Value {
        poll_task(
            &CATALOG_TASK,
            &CATALOG_STARTED,
            104,
            |result_ptr| {
                // FetchResult { optional<Page> page; string error; }
                let engaged = unsafe { *result_ptr.add(72) };
                if engaged == 0 {
                    let error = unsafe { LibcppString::read_at(result_ptr.add(80)) };
                    return json!({"state": "error", "error": error});
                }
                let categories_ptr = result_ptr;
                let mods_ptr = unsafe { result_ptr.add(24) };
                let pagination = unsafe { result_ptr.add(48) };
                let read_str = |base: *const u8, off: usize| unsafe {
                    LibcppString::read_at(base.add(off))
                };
                let categories: Vec<Value> = {
                    let count = unsafe { vec_len(categories_ptr, 56) };
                    let begin = unsafe { vec_begin(categories_ptr) };
                    (0..count)
                        .map(|i| {
                            let c = unsafe { begin.add(i * 56) };
                            json!({
                                "slug": read_str(c, 0),
                                "name": read_str(c, 24),
                                "count": unsafe { *(c.add(48) as *const u64) },
                            })
                        })
                        .collect()
                };
                let mods: Vec<Value> = {
                    let count = unsafe { vec_len(mods_ptr, 424) };
                    let begin = unsafe { vec_begin(mods_ptr) };
                    (0..count)
                        .map(|i| cat_mod_json(unsafe { begin.add(i * 424) }))
                        .collect()
                };
                json!({
                    "state": "ready",
                    "mods": mods,
                    "categories": categories,
                    "page": unsafe { *(pagination as *const i32) },
                    "pageCount": unsafe { *(pagination.add(8) as *const i32) },
                    "total": unsafe { *(pagination.add(16) as *const u64) },
                })
            },
            "fetch failed",
        )
    }

    pub fn catalog_detail_poll() -> Value {
        let value = poll_task(
            &CATALOG_DETAIL,
            &CATALOG_DETAIL_STARTED,
            704,
            |result_ptr| {
                let engaged = unsafe { *result_ptr.add(672) };
                if engaged == 0 {
                    let error = unsafe { LibcppString::read_at(result_ptr.add(680)) };
                    return json!({"state": "error", "error": error});
                }
                let detail = result_ptr;
                let read = |off: usize| unsafe { LibcppString::read_at(detail.add(off)) };
                let result = json!({
                    "state": "ready",
                    "id": read(0),
                    "name": read(24),
                    "version": read(48),
                    "author": {"name": read(72)},
                    "official": unsafe { *detail.add(72 + 48) != 0 },
                    "summary": read(128),
                    "description": strip_html(&read(512)),
                    "downloads": unsafe { *(detail.add(240) as *const u64) },
                    "endorsements": unsafe { *(detail.add(248) as *const u64) },
                    "packageSize": unsafe { *(detail.add(304) as *const u64) },
                    "nativeCode": unsafe { *detail.add(312) != 0 },
                    "siteUrl": read(424),
                    "license": optional_string(detail, 480),
                    "_download": {
                        "url": read(560),
                        "sha256": read(584),
                    },
                    "_icon": icon_choice(detail),
                });
                *CATALOG_DETAIL_JSON.lock().unwrap() = Some(result.clone());
                result
            },
            "fetch failed",
        );
        // Strip the install-only helper fields before handing to the UI.
        match value {
            Value::Object(mut map) => {
                map.remove("_download");
                map.remove("_icon");
                Value::Object(map)
            }
            other => other,
        }
    }

    fn optional_string(base: *const u8, off: usize) -> String {
        unsafe {
            if *base.add(off + 24) == 0 {
                String::new()
            } else {
                LibcppString::read_at(base.add(off))
            }
        }
    }

    fn icon_choice(detail: *const u8) -> Value {
        // optional<Image> icon at Mod offset 344 within Detail::mod.
        // Image { i32 width; i32 height; vector<ImageSource> sources }
        // ImageSource { u32 width; pad; string pngUrl } (32 bytes)
        unsafe {
            let icon_off = 344;
            if *detail.add(icon_off + 32) == 0 {
                return Value::Null;
            }
            let sources = detail.add(icon_off + 8);
            let count = vec_len(sources, 32);
            let begin = vec_begin(sources);
            if count == 0 || begin.is_null() {
                return Value::Null;
            }
            let mut chosen = begin.add((count - 1) * 32);
            for i in 0..count {
                let src = begin.add(i * 32);
                if *(src as *const u32) >= 128 {
                    chosen = src;
                    break;
                }
            }
            let url = LibcppString::read_at(chosen.add(8));
            if url.is_empty() {
                Value::Null
            } else {
                json!({"url": url, "width": *(chosen as *const u32), "height": 0})
            }
        }
    }

    fn strip_html(html: &str) -> String {
        let mut out = String::new();
        let mut in_tag = false;
        for ch in html.chars() {
            if ch == '<' {
                in_tag = true;
            } else if ch == '>' {
                in_tag = false;
            } else if !in_tag {
                out.push(ch);
            }
        }
        out
    }

    pub fn catalog_install() -> bool {
        let Some(detail) = CATALOG_DETAIL_JSON.lock().unwrap().clone() else {
            return false;
        };
        let Some(download) = detail.get("_download") else {
            return false;
        };
        let text = |key: &str| {
            detail
                .get(key)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let native_code = detail
            .get("nativeCode")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if native_code && !unsafe { catalog_supports_native() } {
            return false;
        }
        // Request { id, name, version, Source variant, optional<Icon>,
        //           optional<UpdatePrecondition> }
        // Source = variant<Download{url,sha256,size}, LocalFile{path}>:
        // storage 56 bytes at +72, index (u8) at +128.
        let mut request = [0u8; 272];
        unsafe {
            LibcppString::write_into(request.as_mut_ptr(), &text("id"));
            LibcppString::write_into(request.as_mut_ptr().add(24), &text("name"));
            LibcppString::write_into(request.as_mut_ptr().add(48), &text("version"));
            LibcppString::write_into(
                request.as_mut_ptr().add(72),
                download.get("url").and_then(|v| v.as_str()).unwrap_or(""),
            );
            LibcppString::write_into(
                request.as_mut_ptr().add(96),
                download.get("sha256").and_then(|v| v.as_str()).unwrap_or(""),
            );
            *(request.as_mut_ptr().add(128) as *mut u8) = 0; // Download index
            if let Some(icon) = detail.get("_icon") {
                if !icon.is_null() {
                    LibcppString::write_into(
                        request.as_mut_ptr().add(136),
                        icon.get("url").and_then(|v| v.as_str()).unwrap_or(""),
                    );
                    *(request.as_mut_ptr().add(160) as *mut u32) =
                        icon.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                    *request.as_mut_ptr().add(136 + 32) = 1;
                }
            }
            queue_enqueue(request.as_ptr(), std::ptr::null_mut())
        }
    }

    // -- Console (std::function trampoline) -----------------------------
    // libc++ std::function<void(std::string)>: __value_func
    // { __buf_[24], __f_ } where __f_ points at a __func object whose
    // first word is its vtable. We fabricate a minimal __func with a
    // hand-built vtable (slots: D1, D0, clone, clone_into, destroy,
    // destroy_deallocate, invoke, target, target_type).

    #[repr(C)]
    struct ConsoleStateMirror {
        history: [u64; 3],
        found_proc_id: u32,
        _pad0: u32,
        last_warp_stage: LibcppString,
        echo_enabled: bool,
    }
    static CONSOLE_STATE: Mutex<Option<Box<ConsoleStateMirror>>> = Mutex::new(None);

    extern "C" fn console_trampoline_invoke(func: *const u8, arg: *const u8) {
        let lines_ptr: *mut Vec<String> =
            unsafe { *(func.add(8) as *const *const Vec<String>) as *mut Vec<String> };
        if lines_ptr.is_null() {
            return;
        }
        let line = unsafe { LibcppString::read_at(arg) };
        unsafe { (*lines_ptr).push(line) };
    }

    extern "C" fn console_trampoline_clone(func: *const u8) -> *mut u8 {
        let copy = alloc_bytes(24);
        unsafe { std::ptr::copy_nonoverlapping(func, copy, 24) };
        copy
    }

    extern "C" fn console_trampoline_clone_into(func: *const u8, dest: *mut u8) {
        unsafe { std::ptr::copy_nonoverlapping(func, dest, 24) };
    }

    extern "C" fn console_trampoline_destroy(_func: *mut u8) {}

    extern "C" fn console_trampoline_destroy_dealloc(func: *mut u8) {
        unsafe { operator_delete_raw(func as *mut c_void) };
    }

    extern "C" fn console_trampoline_target(_func: *const u8, _ti: *const u8) -> *const u8 {
        std::ptr::null()
    }

    static FAKE_TYPE_INFO: [u64; 4] = [0, 0, 0, 0];
    extern "C" fn console_trampoline_target_type(_func: *const u8) -> *const u8 {
        FAKE_TYPE_INFO.as_ptr() as *const u8
    }



    fn console_state() -> *mut u8 {
        let mut slot = CONSOLE_STATE.lock().unwrap();
        if slot.is_none() {
            *slot = Some(Box::new(ConsoleStateMirror {
                history: [0; 3],
                found_proc_id: 0,
                _pad0: 0,
                last_warp_stage: LibcppString::ZERO,
                echo_enabled: true,
            }));
        }
        slot.as_mut().unwrap().as_mut() as *mut ConsoleStateMirror as *mut u8
    }

    pub fn console_exec(cmd: &str) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let lines_ptr = &mut lines as *mut Vec<String>;
        // __func image: [vtable][functor=*mutVec][pad]
        let mut func_image = [0u8; 24];
        let vtable: [usize; 11] = [
            0,
            0,
            console_trampoline_destroy as usize,
            console_trampoline_destroy_dealloc as usize,
            console_trampoline_clone as usize,
            console_trampoline_clone_into as usize,
            console_trampoline_destroy as usize,
            console_trampoline_destroy_dealloc as usize,
            console_trampoline_invoke as usize,
            console_trampoline_target as usize,
            console_trampoline_target_type as usize,
        ];
        let vtable_ptr = vtable.as_ptr() as usize + 16;
        func_image[0..8].copy_from_slice(&(vtable_ptr as u64).to_le_bytes());
        func_image[8..16].copy_from_slice(&(lines_ptr as u64).to_le_bytes());
        // std::function object: [__buf_ (24)][__f_]
        let mut function_obj = [0u8; 32];
        function_obj[0..24].copy_from_slice(&func_image);
        let func_ptr = function_obj.as_ptr();
        function_obj[24..32].copy_from_slice(&(func_ptr as u64).to_le_bytes());
        unsafe {
            run_command(
                LibcppStringView::new(cmd),
                console_state(),
                function_obj.as_ptr(),
            );
        }
        lines
    }

    pub fn console_history() -> Vec<String> {
        let state = console_state();
        let count = unsafe { vec_len(state, 24) };
        let begin = unsafe { vec_begin(state) };
        if begin.is_null() {
            return Vec::new();
        }
        (0..count)
            .map(|i| unsafe { LibcppString::read_at(begin.add(i * 24)) })
            .collect()
    }

    pub fn logs_tail(count: i32) -> Option<Value> {
        let mut out_vec = [0u8; 24];
        unsafe {
            log_copy_since(0, out_vec.as_mut_ptr());
        }
        let ids_vec = unsafe { log_ids() };
        let id_count = unsafe { vec_len(&ids_vec as *const VecMirror as *const u8, 24) };
        let id_begin = unsafe { vec_begin(&ids_vec as *const VecMirror as *const u8) };
        let id_at = |index: usize| -> String {
            if index >= id_count || id_begin.is_null() {
                return String::new();
            }
            unsafe { LibcppString::read_at(id_begin.add(index * 24)) }
        };
        // Line { u64 seq; i64 timeMs; i32 level(enum); u16 modIndex;
        //        u8 source; pad; string message } size 40.
        let mut lines: Vec<Value> = Vec::new();
        let total = unsafe { vec_len(out_vec.as_ptr(), 40) };
        let begin = unsafe { vec_begin(out_vec.as_ptr()) };
        if !begin.is_null() {
            for i in 0..total {
                let line = unsafe { begin.add(i * 40) };
                let seq = unsafe { *(line as *const u64) };
                let time_ms = unsafe { *(line.add(8) as *const i64) };
                let level = unsafe { *(line.add(16) as *const i32) };
                let mod_index = unsafe { *(line.add(20) as *const u16) } as usize;
                lines.push(json!({
                    "seq": seq,
                    "timeMs": time_ms,
                    "level": level,
                    "mod": id_at(mod_index),
                    "message": unsafe { LibcppString::read_at(line.add(24)) },
                }));
            }
            for i in 0..total {
                let line = unsafe { begin.add(i * 40) as *mut u8 };
                unsafe { LibcppString::destroy_at(line.add(24)) };
            }
            unsafe { operator_delete_raw(begin as *mut c_void) };
        }
        if count > 0 && lines.len() > count as usize {
            lines.drain(..lines.len() - count as usize);
        }
        if !id_begin.is_null() {
            for i in 0..id_count {
                unsafe { LibcppString::destroy_at(id_begin.add(i * 24) as *mut u8) };
            }
            unsafe { operator_delete_raw(id_begin as *mut c_void) };
        }
        Some(Value::Array(lines))
    }

    pub fn logs_clear() {
        unsafe { log_clear() };
    }

    // ------------------------------------------------------------------
    // Warp / binds / toasts / achievements / sentry / reset
    // ------------------------------------------------------------------

    unsafe extern "C" {
        #[link_name = "_Z21dComIfGp_setNextStagePKcsaa"]
        fn set_next_stage(file: *const c_char, point: i16, room: u8, layer: i8);
        #[link_name = "_ZN4dusk19getActionBindButtonENS_11ActionBindsEj"]
        fn get_action_bind_button(action: i32, port: u32) -> i32;
        #[link_name = "_ZN4dusk6config9ConfigVarIiE8setValueEib"]
        fn config_int_set_value(this: *mut u8, value: i32, replace_override: bool);
        #[link_name = "_ZN4dusk6config22ClearAllActionBindingsEi"]
        fn config_clear_bindings(port: i32);
        #[link_name = "_ZN4dusk2ui10get_toastsEv"]
        fn ui_get_toasts() -> *mut u8;
        #[link_name = "_ZN4dusk17AchievementSystem3getEv"]
        fn achievements_get() -> *mut u8;
        #[link_name = "_ZNK4dusk17AchievementSystem15getAchievementsEv"]
        fn achievements_list(this: *const u8) -> VecMirror;
        #[link_name = "_ZN4dusk17AchievementSystem8clearOneEPKc"]
        fn achievements_clear_one(this: *mut u8, key: *const c_char);
        #[link_name = "_ZN4dusk17AchievementSystem8clearAllEv"]
        fn achievements_clear_all(this: *mut u8);
        #[link_name = "_Z16fpcLyIt_AllJudgePFPvS_S_ES_"]
        fn all_judge(judge: usize, data: *mut c_void) -> *mut u8;
        #[link_name = "_Z20fpcSch_JudgeForPNamePvS_"]
        fn judge_for_pname(node: *mut c_void, name: *mut c_void) -> *mut u8;
        #[link_name = "dlsym"]
        fn dlsym_any(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }

    pub fn warp_stages() -> Option<Value> {
        let regions: Vec<Value> = crate::warp_table::REGIONS
            .iter()
            .map(|(region_name, maps)| {
                let maps_json: Vec<Value> = maps
                    .iter()
                    .map(|(map_name, map_file, rooms)| {
                        let rooms_json: Vec<Value> = rooms
                            .iter()
                            .map(|(room_no, points)| {
                                json!({"roomNo": room_no, "points": points})
                            })
                            .collect();
                        json!({
                            "label": map_name,
                            "labelInternal": format!("{map_name} ({map_file})"),
                            "file": map_file,
                            "rooms": rooms_json,
                        })
                    })
                    .collect();
                json!({"name": region_name, "maps": maps_json})
            })
            .collect();
        Some(Value::Array(regions))
    }

    pub fn warp_go(file: &str, point: i32, room: i32, layer: i32) -> bool {
        let c_file = std::ffi::CString::new(file).unwrap_or_default();
        unsafe {
            set_next_stage(
                c_file.as_ptr(),
                point as i16,
                room as u8,
                layer as i8,
            );
        }
        true
    }

    pub fn stage_label(file: &str, internal: bool) -> String {
        for (_, maps) in crate::warp_table::REGIONS {
            for (map_name, map_file, _) in *maps {
                if *map_file == file {
                    return if internal {
                        format!("{map_name} ({map_file})")
                    } else {
                        (*map_name).to_string()
                    };
                }
            }
        }
        file.to_string()
    }

    const ACTION_NAMES: [&str; 6] = [
        "First Person Camera",
        "Call Midna",
        "Open Map Screen",
        "Toggle Minimap",
        "Open Dusklight Menu",
        "Turbo Speed Button",
    ];
    const ACTION_VAR_PREFIXES: [&str; 6] = [
        "firstPersonCamera",
        "callMidna",
        "openMapScreen",
        "toggleMinimap",
        "openDusklightMenu",
        "turboSpeedButton",
    ];

    pub fn binds_snapshot() -> Option<Value> {
        let actions: Vec<Value> = (0..6)
            .map(|action| {
                let ports: Vec<Value> = (0..4)
                    .map(|port| json!(unsafe { get_action_bind_button(action, port) }))
                    .collect();
                json!({"name": ACTION_NAMES[action as usize], "ports": ports})
            })
            .collect();
        Some(Value::Array(actions))
    }

    pub fn bind_set(port: i32, action: i32, value: i32) -> bool {
        if !(0..6).contains(&action) || !(0..4).contains(&port) {
            return false;
        }
        let name = format!(
            "actionBindings.{}_port{}",
            ACTION_VAR_PREFIXES[action as usize], port
        );
        let var = get_var(&name);
        if var.is_null() {
            return false;
        }
        unsafe { config_int_set_value(var, value, true) };
        unsafe { config_calls::config_save() };
        true
    }

    pub fn bind_clear_port(port: i32) -> bool {
        if !(0..4).contains(&port) {
            return false;
        }
        unsafe { config_clear_bindings(port) };
        unsafe { config_calls::config_save() };
        true
    }

    // Toast { string type; string title; string content;
    //         steady_clock::duration (i64 ns); string modId } = 104B.
    // libc++ deque block size for T<256B elements: 4096/sizeof(T) = 39.
    const TOAST_SIZE: usize = 104;
    const TOAST_BLOCK: usize = 39;
    const _: () = assert!(4096 / TOAST_SIZE == TOAST_BLOCK);

    pub fn toasts_snapshot() -> Option<Value> {
        let deque = unsafe { ui_get_toasts() };
        if deque.is_null() {
            return None;
        }
        let map_begin = unsafe { *(deque.add(8) as *const *const u8) };
        let start = unsafe { *(deque.add(32) as *const usize) };
        let count = unsafe { *(deque.add(40) as *const usize) };
        let mut toasts = Vec::new();
        if !map_begin.is_null() {
            for i in 0..count {
                let index = start + i;
                let chunk = unsafe { *map_begin.add(index / TOAST_BLOCK * 8) as *const u8 };
                if chunk.is_null() {
                    continue;
                }
                let toast = unsafe { chunk.add((index % TOAST_BLOCK) * TOAST_SIZE) };
                let read = |off: usize| unsafe { LibcppString::read_at(toast.add(off)) };
                let duration_ns = unsafe { *(toast.add(72) as *const i64) };
                toasts.push(json!({
                    "type": read(0),
                    "title": read(24),
                    "content": read(48),
                    "durationMs": duration_ns / 1_000_000,
                }));
            }
        }
        Some(Value::Array(toasts))
    }

    #[repr(C)]
    struct AchievementMirror {
        key: *const c_char,
        name: *const c_char,
        description: *const c_char,
        category: i32,
        is_counter: bool,
        _pad: [u8; 3],
        goal: i32,
        progress: i32,
        unlocked: bool,
    }
    const _: () = assert!(std::mem::size_of::<AchievementMirror>() == 48);

    pub fn achievements_snapshot() -> Option<Value> {
        let system = unsafe { achievements_get() };
        if system.is_null() {
            return None;
        }
        let vec_buf = unsafe { achievements_list(system) };
        let count = unsafe { vec_len(&vec_buf as *const VecMirror as *const u8, 48) };
        let begin = unsafe { vec_begin(&vec_buf as *const VecMirror as *const u8) };
        let mut items = Vec::new();
        if !begin.is_null() {
            for i in 0..count {
                let a = unsafe { &*(begin.add(i * 48) as *const AchievementMirror) };
                items.push(json!({
                    "key": cstr_to_string(a.key),
                    "name": cstr_to_string(a.name),
                    "description": cstr_to_string(a.description),
                    "category": a.category,
                    "goal": a.goal,
                    "progress": a.progress,
                    "unlocked": a.unlocked,
                    "isCounter": a.is_counter,
                }));
            }
            unsafe { operator_delete_raw(begin as *mut c_void) };
        }
        Some(Value::Array(items))
    }

    pub fn achievement_clear(key: &str) {
        let system = unsafe { achievements_get() };
        if system.is_null() {
            return;
        }
        let c_key = std::ffi::CString::new(key).unwrap_or_default();
        unsafe { achievements_clear_one(system, c_key.as_ptr()) };
    }

    pub fn achievements_clear() {
        let system = unsafe { achievements_get() };
        if !system.is_null() {
            unsafe { achievements_clear_all(system) };
        }
    }

    fn resolve_optional(symbol: &str) -> usize {
        let sym = std::ffi::CString::new(symbol).unwrap_or_default();
        unsafe { dlsym_any(std::ptr::null_mut(), sym.as_ptr()) as usize }
    }

    pub fn sentry_available() -> bool {
        resolve_optional("_ZN8borealis6sentry11get_consentEv") != 0
    }

    pub fn sentry_get() -> i32 {
        let addr = resolve_optional("_ZN8borealis6sentry11get_consentEv");
        if addr == 0 {
            return -1;
        }
        let call: unsafe extern "C" fn() -> i32 = unsafe { std::mem::transmute(addr) };
        if unsafe { call() } == 2 {
            1
        } else {
            0
        }
    }

    pub fn sentry_set(enabled: bool) {
        let addr = resolve_optional("_ZN8borealis6sentry11set_consentEb");
        if addr == 0 {
            return;
        }
        let call: unsafe extern "C" fn(bool) = unsafe { std::mem::transmute(addr) };
        unsafe { call(enabled) };
    }

    pub fn speedrun_active() -> bool {
        current_mode_id() == "vanilla_speedrun"
    }

    pub fn reset_game() -> bool {
        // fpcM_SearchByName(fpcNm_LOGO_SCENE_e): the name-index enum
        // maps to the scene name table in the game; the first logged
        // scene entry is the logo scene. The C++ bridge passed the
        // enum's table string; replicate by name lookup on the known
        // scene-name constant used by the game (see f_op_overlap_mng.h).
        let mut logo_name: i16 = 9;
        let logo = unsafe {
            all_judge(
                judge_for_pname as usize,
                &mut logo_name as *mut i16 as *mut c_void,
            )
        };
        if !logo.is_null() {
            return false;
        }
        if registered_modes().len() > 1 {
            reset_to_prelaunch_flag();
        }
        reset_switch_push();
        true
    }

    // ------------------------------------------------------------------
    // Touch icons + layout editor
    // ------------------------------------------------------------------

    unsafe extern "C" {
        #[link_name = "_ZN4dusk2ui27item_icon_source_for_buttonENS0_7ControlE"]
        fn icon_source_for_button(control: i32) -> LibcppString;
        #[link_name = "_ZN4dusk2ui17midna_icon_sourceEv"]
        fn midna_icon_source() -> LibcppString;
        #[link_name = "_ZN4dusk2ui19midna_icon_revisionEv"]
        fn midna_icon_revision() -> u64;
        #[link_name = "_ZN4dusk2ui20icon_rgba_for_sourceERKNSt6__ndk112basic_stringIcNS1_11char_traitsIcEENS1_9allocatorIcEEEE"]
        fn icon_rgba_for_source(source: *const u8) -> IconPixelsOptional;
        #[link_name = "_ZN4dusk2ui21touch_layout_controlsEv"]
        fn touch_layout_controls_span() -> SpanPair;
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct SpanPair {
        ptr: *const u8,
        len: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct IconPixelsOptional {
        width: i32,
        height: i32,
        rgba_begin: usize,
        rgba_end: usize,
        rgba_cap: usize,
        engaged: bool,
    }
    const _: () = assert!(std::mem::size_of::<IconPixelsOptional>() == 40);

    fn call_string_fn(f: unsafe extern "C" fn() -> LibcppString) -> String {
        let mut value = unsafe { f() };
        let text = unsafe { LibcppString::read_at(&value as *const LibcppString as *const u8) };
        unsafe { LibcppString::destroy_at(&mut value as *mut LibcppString as *mut u8) };
        text
    }

    fn fnv_hash_source(source: &str) -> u64 {
        let mut hash = 1469598103934665603u64;
        for byte in source.bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(1099511628211);
        }
        hash
    }

    pub fn touch_icon(which: u32) -> Option<(u64, u32, u32, Vec<u8>)> {
        fn button_source(control: i32) -> String {
            let mut value = unsafe { icon_source_for_button(control) };
            let text =
                unsafe { LibcppString::read_at(&value as *const LibcppString as *const u8) };
            unsafe { LibcppString::destroy_at(&mut value as *mut LibcppString as *mut u8) };
            text
        }
        let (source, revision) = match which {
            0 => {
                let s = button_source(1);
                let rev = fnv_hash_source(&s);
                (s, rev)
            }
            1 => {
                let s = button_source(2);
                let rev = fnv_hash_source(&s);
                (s, rev)
            }
            2 => {
                let s = button_source(3);
                let rev = fnv_hash_source(&s);
                (s, rev)
            }
            3 => {
                let s = call_string_fn(midna_icon_source);
                let rev = unsafe { midna_icon_revision() };
                (s, rev)
            }
            _ => return None,
        };
        if source.is_empty() {
            return None;
        }
        let fabricated = LibcppString::fabricate(&source);
        let result = unsafe { icon_rgba_for_source(fabricated) };
        if !result.engaged {
            return None;
        }
        let width = result.width;
        let height = result.height;
        if width <= 0 || height <= 0 {
            return None;
        }
        let count = result
            .rgba_end
            .saturating_sub(result.rgba_begin);
        let pixels = if result.rgba_begin == 0 || count == 0 {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(result.rgba_begin as *const u8, count) }.to_vec()
        };
        if result.rgba_begin != 0 {
            unsafe { operator_delete_raw(result.rgba_begin as *mut c_void) };
        }
        Some((revision, width as u32, height as u32, pixels))
    }

    #[derive(Clone, Copy)]
    struct LayoutProps {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        scale: f32,
        anchor: u8,
    }

    static LAYOUT_WORKING: Mutex<Option<std::collections::HashMap<String, LayoutProps>>> =
        Mutex::new(None);

    fn anchor_name(anchor: u8) -> &'static str {
        match anchor {
            1 => "top",
            2 => "left",
            3 => "bottom",
            4 => "right",
            5 => "topLeft",
            6 => "topRight",
            7 => "bottomLeft",
            8 => "bottomRight",
            _ => "none",
        }
    }

    fn anchor_from_name(name: &str) -> u8 {
        match name {
            "top" => 1,
            "left" => 2,
            "bottom" => 3,
            "right" => 4,
            "topLeft" => 5,
            "topRight" => 6,
            "bottomLeft" => 7,
            "bottomRight" => 8,
            _ => 0,
        }
    }

    fn layout_overrides_from_dump() -> std::collections::HashMap<String, LayoutProps> {
        let mut map = std::collections::HashMap::new();
        let Some(dump) = dump_var("game.touchControlsLayout", VT::Layout) else {
            return map;
        };
        let Some(controls) = dump.get("controls").and_then(|v| v.as_object()) else {
            return map;
        };
        for (id, props) in controls {
            let get_f = |key: &str| props.get(key).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
            map.insert(
                id.clone(),
                LayoutProps {
                    x: get_f("x"),
                    y: get_f("y"),
                    w: get_f("w"),
                    h: get_f("h"),
                    scale: get_f("scale"),
                    anchor: anchor_from_name(
                        props.get("anchor").and_then(|v| v.as_str()).unwrap_or("none"),
                    ),
                },
            );
        }
        map
    }

    // TouchLayoutControlInfo { string_view layoutId; const char* elementId;
    //   ControlProps props; Control control; bool hasControl; } = 56B
    const LAYOUT_CONTROL_SIZE: usize = 56;

    struct LayoutControl {
        layout_id: String,
        props: LayoutProps,
        control: i32,
        has_control: bool,
    }

    fn layout_controls() -> Vec<LayoutControl> {
        let span = unsafe { touch_layout_controls_span() };
        let mut out = Vec::new();
        if span.ptr.is_null() {
            return out;
        }
        for i in 0..span.len {
            let entry = unsafe { span.ptr.add(i * LAYOUT_CONTROL_SIZE) };
            let view = unsafe { *(entry as *const LibcppStringView) };
            let layout_id = if view.data.is_null() || view.len == 0 {
                String::new()
            } else {
                let bytes = unsafe { std::slice::from_raw_parts(view.data as *const u8, view.len) };
                String::from_utf8_lossy(bytes).into_owned()
            };
            let f = |off: usize| unsafe { *(entry.add(off) as *const f32) };
            out.push(LayoutControl {
                layout_id,
                props: LayoutProps {
                    x: f(24),
                    y: f(28),
                    w: f(32),
                    h: f(36),
                    scale: f(40),
                    anchor: unsafe { *entry.add(44) },
                },
                control: unsafe { *(entry.add(48) as *const i32) },
                has_control: unsafe { *entry.add(52) != 0 },
            });
        }
        out
    }

    pub fn touch_layout_begin() {
        *LAYOUT_WORKING.lock().unwrap() = Some(layout_overrides_from_dump());
    }

    pub fn touch_layout_all() -> Vec<crate::touch::TouchLayoutEntry> {
        let working = LAYOUT_WORKING.lock().unwrap();
        let overrides = match working.as_ref() {
            Some(map) => map.clone(),
            None => layout_overrides_from_dump(),
        };
        layout_controls()
            .iter()
            .map(|control| {
                let props = overrides.get(&control.layout_id).copied().unwrap_or(control.props);
                let mut entry = crate::touch::TouchLayoutEntry::default();
                let id_bytes = control.layout_id.as_bytes();
                let count = id_bytes.len().min(23);
                entry.id[..count].copy_from_slice(&id_bytes[..count]);
                entry.x = props.x;
                entry.y = props.y;
                entry.w = props.w;
                entry.h = props.h;
                entry.scale = props.scale;
                entry.anchor = props.anchor as i32;
                entry.control = if control.has_control { control.control } else { -1 };
                entry.has_control = if control.has_control { 1 } else { 0 };
                entry
            })
            .collect()
    }

    pub fn touch_layout_set(index: u32, entry: &crate::touch::TouchLayoutEntry) -> bool {
        let controls = layout_controls();
        let Some(control) = controls.get(index as usize) else {
            return false;
        };
        let mut working = LAYOUT_WORKING.lock().unwrap();
        let Some(map) = working.as_mut() else {
            return false;
        };
        map.insert(
            control.layout_id.clone(),
            LayoutProps {
                x: entry.x,
                y: entry.y,
                w: entry.w.max(1.0),
                h: entry.h.max(1.0),
                scale: entry.scale.max(0.25),
                anchor: entry.anchor as u8,
            },
        );
        true
    }

    pub fn touch_layout_commit() {
        let working = LAYOUT_WORKING.lock().unwrap().take();
        let Some(map) = working else {
            return;
        };
        let mut controls = serde_json::Map::new();
        for (id, props) in &map {
            controls.insert(
                id.clone(),
                json!({
                    "x": props.x,
                    "y": props.y,
                    "w": props.w,
                    "h": props.h,
                    "scale": props.scale,
                    "anchor": anchor_name(props.anchor),
                }),
            );
        }
        let value = json!({"version": 1, "controls": controls});
        let var = get_var("game.touchControlsLayout");
        if var.is_null() {
            return;
        }
        let imp = var_impl(var as *const u8);
        let mut fabricated = fabricate_json(&value);
        config_calls::load_for_type(VT::Layout, imp, var, fabricated.as_mut_ptr());
        unsafe { destroy_fabricated(fabricated) };
        unsafe { config_calls::config_save() };
    }

    pub fn touch_layout_cancel() {
        *LAYOUT_WORKING.lock().unwrap() = None;
    }

    pub fn touch_layout_reset_working() -> bool {
        let mut working = LAYOUT_WORKING.lock().unwrap();
        if working.is_none() {
            return false;
        }
        *working = Some(std::collections::HashMap::new());
        true
    }
}

#[cfg(feature = "real-core")]
pub use imp::*;
