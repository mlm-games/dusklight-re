use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde_json::{Value, json};

use crate::ffi_mirror::*;
#[cfg(feature = "real-core")]
mod imp {
    use super::*;
    use crate::preferences::Changes;
    unsafe extern "C" {
        #[link_name = "_ZN4dusk6config26load_from_user_preferencesEv"]
        fn load_preferences();
        #[link_name = "aurora_enable_vsync"]
        fn enable_vsync(enabled: bool);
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
        #[link_name = "_ZN4dusk8speedrun14g_speedrunInfoE"]
        static mut speedrun_info: SpeedrunInfo;
        fn OSGetNativeTime() -> i64;
        fn OSGetTime() -> i64;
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
            fn dusk_host_invalidate_save(name: *const c_char, len: usize);
        }
        unsafe { dusk_host_invalidate_save(name.as_ptr().cast(), name.len()) };
    }

    fn master_volume_to_linear(v: f32) -> f32 {
        if v <= 0.0 {
            0.0
        } else {
            (10.0f32).powf((v - 1.0) * 2.0)
        }
    }


    static SETTINGS: std::sync::LazyLock<Mutex<Changes>> =
        std::sync::LazyLock::new(|| Mutex::new(Changes::new()));
    static SPEEDRUN: AtomicBool = AtomicBool::new(false);

    pub fn queue_settings(changes: &Changes) {
        SETTINGS.lock().unwrap().extend(changes.clone());
    }

    pub fn sync_settings() {
        let changes = std::mem::take(&mut *SETTINGS.lock().unwrap());
        if changes.is_empty() {
            return;
        }
        unsafe { load_preferences() };
        if speedrun_active() && !changes.contains_key("game.lastSelectedGameModeId") {
            unsafe { speedrun_reset_for_mode() };
        }
        for (name, value) in changes {
            apply_setting(&name, value);
        }
    }

    fn apply_setting(name: &str, value: Value) {
        let enabled = value.as_bool().unwrap_or_default();
        let number = value.as_i64().unwrap_or_default() as i32;
        match name {
            "video.enableVsync" | "video.enableFullscreen" => {}
            "video.lockAspectRatio" => {
                let policy = if enabled { 0 } else { 1 };
                aurora_set_viewport_policy_optional(policy);
            }
            "game.internalResolutionScale" => unsafe {
                apply_internal_resolution(number);
            },
            "game.resampler" => unsafe {
                apply_resampler(number);
            },
            "audio.masterVolume" => unsafe {
                let volume = number as f32 / 100.0;
                audio_set_master_volume(master_volume_to_linear(volume));
            },
            "audio.enableReverb" => unsafe {
                audio_set_reverb(enabled);
            },
            "audio.outputMode" => unsafe {
                audio_reinitialize();
            },
            "game.allowBackgroundInput" => unsafe {
                aurora_set_background_input(enabled);
            },
            "game.enableFrameInterpolation" | "video.maxFrameRate" => unsafe {
                presentation_update_preference();
            },
            "game.lastSelectedGameModeId" => restore_mode(value == "vanilla_speedrun"),
            "game.speedrunMode" => unsafe {
                if enabled {
                    speedrun_register();
                } else {
                    speedrun_unregister();
                }
            },
            "game.liveSplitEnabled" => unsafe {
                if enabled {
                    livesplit_connect(c"127.0.0.1".as_ptr(), 16834);
                } else {
                    livesplit_disconnect();
                }
            },
            "game.enableDiscordPresence" => {
                discord_set_presence(enabled);
            }
            _ => {}
        }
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

    pub fn reset_switch_push() {
        unsafe { reset_switch_pushing = true };
    }

    #[repr(C)]
    #[derive(Default)]
    struct SpeedrunInfo {
        running: bool,
        real_start: i64,
        real: i64,
        game_start: i64,
        paused: bool,
        load_start: i64,
        loads: i64,
        game: i64,
    }

    pub fn update_timer(buttons: u16, previous: u16) {
        use console_input::{BUTTON_A, BUTTON_Y, TRIGGER_L, TRIGGER_R, TRIGGER_Z};
        if !speedrun_active() { return; }
        let info = unsafe { &mut *std::ptr::addr_of_mut!(speedrun_info) };
        let chord = TRIGGER_L | TRIGGER_R | BUTTON_A;
        let command = if buttons & chord == chord { buttons & !previous } else { 0 };
        if command & TRIGGER_Z != 0 { *info = SpeedrunInfo::default(); }
        let real = if info.running {
            if !info.paused {
                info.game = unsafe { OSGetTime() } - info.game_start - info.loads;
            }
            let elapsed = unsafe { OSGetNativeTime() } - info.real_start;
            if command & BUTTON_Y != 0 {
                info.running = false;
                info.real = elapsed;
            }
            elapsed
        } else { info.real };
        crate::overlay::update_timer(real, info.game);
    }

    pub fn speedrun_reset_run() -> bool {
        unsafe extern "C" {
            #[link_name = "_ZN4dusk8speedrun5resetEv"]
            fn livesplit_reset();
        }
        unsafe {
            speedrun_info = SpeedrunInfo::default();
            livesplit_reset();
        }
        unsafe { speedrun_reset_for_mode() };
        reset_switch_push();
        true
    }

    fn cstr_to_string(ptr: *const c_char) -> String {
        if ptr.is_null() {
            return String::new();
        }
        unsafe { std::ffi::CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }

    // ------------------------------------------------------------------
    // Mods loader / queue / catalog / console / logs
    // ------------------------------------------------------------------

    unsafe extern "C" {
        #[link_name = "_ZN4dusk4mods9ModLoader8instanceEv"]
        fn modloader_instance() -> *mut u8;
        fn dusk_host_mod_request_enable(loader: *mut u8, id: *const c_char, len: usize);
        fn dusk_host_mod_request_disable(loader: *mut u8, id: *const c_char, len: usize);
        fn dusk_host_mod_request_reactivate(loader: *mut u8, id: *const c_char, len: usize) -> *mut c_void;
        fn dusk_host_mod_request_uninstall(loader: *mut u8, id: *const c_char, len: usize) -> *mut c_void;
        fn dusk_host_mod_request_reload(loader: *mut u8, id: *const c_char, len: usize) -> *mut c_void;
        fn dusk_host_mod_request_install(loader: *mut u8, path: *const c_char, len: usize) -> *mut c_void;
        fn dusk_host_mods_initialized() -> bool;
        fn dusk_host_mods_generation() -> u64;
        fn dusk_host_shared_release(handle: *mut c_void);
        fn dusk_host_mod_operation_state(handle: *mut c_void) -> i32;
        fn dusk_host_mod_operation_message(handle: *mut c_void, len: *mut usize) -> *const c_char;
        fn dusk_host_mod_can_uninstall(loaded: *const u8) -> bool;
        fn dusk_host_mods_count() -> usize;
        fn dusk_host_mod_at(index: usize) -> *mut c_void;
        fn dusk_host_mod_info(loaded: *const c_void, info: *mut DuskHostModInfo) -> bool;
        fn dusk_host_log_copy_since(since: u64, first: *mut u64, next: *mut u64) -> usize;
        fn dusk_host_log_lines() -> *const DuskLogLine;
        fn dusk_host_log_ids() -> usize;
        fn dusk_host_log_id(index: usize, len: *mut usize) -> *const c_char;
        fn dusk_host_log_clear();
    }

    fn loader_ptr() -> *mut u8 {
        unsafe { modloader_instance() }
    }

    pub fn mods_initialized() -> bool {
        unsafe { dusk_host_mods_initialized() }
    }

    pub fn mods_generation() -> u64 {
        unsafe { dusk_host_mods_generation() }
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

    #[repr(C)]
    struct DuskHostModInfo {
        id: *const c_char,
        id_len: usize,
        name: *const c_char,
        name_len: usize,
        version: *const c_char,
        version_len: usize,
        author: *const c_char,
        author_len: usize,
        description: *const c_char,
        description_len: usize,
        failure_reason: *const c_char,
        failure_reason_len: usize,
        active: bool,
        load_failed: bool,
        suspended: bool,
        enabled: bool,
    }

    fn host_string(ptr: *const c_char, len: usize) -> String {
        if ptr.is_null() || len > 1 << 26 {
            return String::new();
        }
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) }).into_owned()
    }

    fn loaded_mods() -> Vec<LoadedModInfo> {
        let mut out = Vec::new();
        let count = unsafe { dusk_host_mods_count() };
        for i in 0..count {
            let loaded = unsafe { dusk_host_mod_at(i) } as *const u8;
            if loaded.is_null() {
                continue;
            }
            let mut info = DuskHostModInfo {
                id: std::ptr::null(),
                id_len: 0,
                name: std::ptr::null(),
                name_len: 0,
                version: std::ptr::null(),
                version_len: 0,
                author: std::ptr::null(),
                author_len: 0,
                description: std::ptr::null(),
                description_len: 0,
                failure_reason: std::ptr::null(),
                failure_reason_len: 0,
                active: false,
                load_failed: false,
                suspended: false,
                enabled: false,
            };
            if !unsafe { dusk_host_mod_info(loaded.cast(), &mut info) } {
                continue;
            }
            out.push(LoadedModInfo {
                id: host_string(info.id, info.id_len),
                name: host_string(info.name, info.name_len),
                version: host_string(info.version, info.version_len),
                author: host_string(info.author, info.author_len),
                description: host_string(info.description, info.description_len),
                active: info.active,
                load_failed: info.load_failed,
                failure_reason: host_string(info.failure_reason, info.failure_reason_len),
                enabled: info.enabled,
                suspended: info.suspended,
                ptr: loaded,
            });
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
                    "canUninstall": unsafe { dusk_host_mod_can_uninstall(m.ptr) },
                })
            })
            .collect();
        Some(json!({
            "generation": mods_generation(),
            "initialized": mods_initialized(),
            "mods": mods,
        }))
    }

    pub struct ModOperation(usize);

    impl ModOperation {
        fn new(handle: *mut c_void) -> Self {
            Self(handle as usize)
        }

        fn handle(&self) -> *mut c_void {
            self.0 as *mut c_void
        }

        pub fn result(&self) -> Option<anyhow::Result<()>> {
            match unsafe { dusk_host_mod_operation_state(self.handle()) } {
                -1 | -2 => Some(Err(anyhow::anyhow!("The mod loader rejected the request."))),
                0 => None,
                1 => Some(Ok(())),
                _ => {
                    let mut len = 0usize;
                    let message = unsafe { dusk_host_mod_operation_message(self.handle(), &mut len) };
                    let text = if message.is_null() || len > 1 << 26 {
                        String::new()
                    } else {
                        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(message.cast::<u8>(), len) })
                            .into_owned()
                    };
                    Some(Err(anyhow::Error::msg(text)))
                }
            }
        }
    }

    impl Drop for ModOperation {
        fn drop(&mut self) {
            if self.0 != 0 {
                unsafe { dusk_host_shared_release(self.handle()) };
            }
        }
    }

    pub fn request_mod(action: &crate::mods::Command) -> anyhow::Result<Option<ModOperation>> {
        use crate::mods::Command;
        let loader = loader_ptr();
        anyhow::ensure!(!loader.is_null(), "The mod loader is unavailable.");
        let id_of = |id: &str| (id.as_ptr().cast::<c_char>(), id.len());
        Ok(unsafe {
            match action {
                Command::Enable(id, enabled) => {
                    let (ptr, len) = id_of(id);
                    if *enabled && loaded_mods().iter().any(|m| &m.id == id && (m.load_failed || m.suspended)) {
                        return Ok(Some(ModOperation::new(dusk_host_mod_request_reactivate(loader, ptr, len))));
                    }
                    if *enabled {
                        dusk_host_mod_request_enable(loader, ptr, len);
                    } else {
                        dusk_host_mod_request_disable(loader, ptr, len);
                    }
                    None
                }
                Command::Reload(id) => {
                    let (ptr, len) = id_of(id);
                    Some(ModOperation::new(dusk_host_mod_request_reload(loader, ptr, len)))
                }
                Command::Remove(id) => {
                    let (ptr, len) = id_of(id);
                    Some(ModOperation::new(dusk_host_mod_request_uninstall(loader, ptr, len)))
                }
                Command::Install(_, file) => {
                    let path = file.path().to_string_lossy().into_owned();
                    Some(ModOperation::new(dusk_host_mod_request_install(
                        loader,
                        path.as_ptr().cast(),
                        path.len(),
                    )))
                }
            }
        })
    }

    static CONSOLE_STATE: std::sync::LazyLock<Mutex<usize>> = std::sync::LazyLock::new(|| Mutex::new(0));

    extern "C" fn console_line(ctx: *mut c_void, line: *const c_char, len: usize) {
        let text = if line.is_null() || len > 1 << 26 {
            String::new()
        } else {
            String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(line.cast::<u8>(), len) }).into_owned()
        };
        let output = unsafe { &mut *ctx.cast::<Vec<String>>() };
        output.push(text);
    }

    unsafe extern "C" {
        fn dusk_host_command_state_new() -> *mut c_void;
        fn dusk_host_command_history_size(state: *mut c_void) -> usize;
        fn dusk_host_command_history_at(state: *mut c_void, index: usize, len: *mut usize) -> *const c_char;
        fn dusk_host_command_state_free(state: *mut c_void);
        fn dusk_host_run_command(
            cmd: *const c_char,
            len: usize,
            state: *mut c_void,
            output: extern "C" fn(*mut c_void, *const c_char, usize),
            ctx: *mut c_void,
        );
    }

    pub fn console_exec(cmd: &str) -> Vec<String> {
        let mut output = Vec::new();
        let mut state = CONSOLE_STATE.lock().unwrap();
        if *state == 0 {
            *state = unsafe { dusk_host_command_state_new() } as usize;
        }
        unsafe {
            dusk_host_run_command(
                cmd.as_ptr().cast(),
                cmd.len(),
                *state as *mut c_void,
                console_line,
                std::ptr::from_mut(&mut output).cast(),
            );
        }
        output
    }

    /// Frees the console command state. Runs once the game thread stopped.
    pub fn console_shutdown() {
        let state = std::mem::take(&mut *CONSOLE_STATE.lock().unwrap());
        if state != 0 {
            unsafe { dusk_host_command_state_free(state as *mut c_void) };
        }
    }

    pub fn console_history() -> Vec<String> {
        let state = *CONSOLE_STATE.lock().unwrap();
        if state == 0 {
            return Vec::new();
        }
        let state = state as *mut c_void;
        let count = unsafe { dusk_host_command_history_size(state) };
        (0..count)
            .map(|index| {
                let mut len = 0usize;
                let ptr = unsafe { dusk_host_command_history_at(state, index, &mut len) };
                if ptr.is_null() || len > 1 << 26 {
                    String::new()
                } else {
                    String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) }).into_owned()
                }
            })
            .collect()
    }

    #[repr(C)]
    struct DuskLogLine {
        seq: u64,
        time_ms: i64,
        level: i32,
        module: u16,
        source: u8,
        pad: u8,
        message: *const u8,
        message_len: usize,
    }

    fn log_id(index: usize) -> String {
        let mut len = 0usize;
        let ptr = unsafe { dusk_host_log_id(index, &mut len) };
        if ptr.is_null() || len > 1 << 26 {
            return String::new();
        }
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) }).into_owned()
    }

    pub fn logs_tail(count: i32) -> Option<Value> {
        let (mut first, mut next) = (0u64, 0u64);
        unsafe { dusk_host_log_copy_since(u64::MAX, &mut first, &mut next) };
        let mut first = if count > 0 { next.saturating_sub(count as u64) } else { first };
        let line_count = unsafe { dusk_host_log_copy_since(first, &mut first, &mut next) };
        let lines: &[DuskLogLine] = if line_count == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(dusk_host_log_lines(), line_count) }
        };
        let id_count = unsafe { dusk_host_log_ids() };
        let ids: Vec<String> = (0..id_count).map(log_id).collect();
        Some(Value::Array(lines.iter().map(|line| json!({
            "seq": line.seq,
            "timeMs": line.time_ms,
            "level": line.level,
            "mod": ids.get(line.module as usize).cloned().unwrap_or_default(),
            "message": if line.message_len == 0 {
                String::new()
            } else {
                String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(line.message, line.message_len) })
                    .into_owned()
            },
        })).collect()))
    }

    pub fn logs_clear() {
        unsafe { dusk_host_log_clear() };
    }

    // ------------------------------------------------------------------
    // Warp / binds / toasts / achievements / sentry / reset
    // ------------------------------------------------------------------

    unsafe extern "C" {
        #[link_name = "_Z21dComIfGp_setNextStagePKcsaa"]
        fn set_next_stage(file: *const c_char, point: i16, room: u8, layer: i8);
        #[link_name = "_ZN4dusk17AchievementSystem3getEv"]
        fn achievements_get() -> *mut u8;
        #[link_name = "_ZNK4dusk17AchievementSystem15getAchievementsEv"]
        fn achievements_list(this: *const u8) -> NativeVec<AchievementMirror>;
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

    #[repr(C)]
    struct DuskHostToast {
        r#type: *const c_char,
        type_len: usize,
        title: *const c_char,
        title_len: usize,
        content: *const c_char,
        content_len: usize,
        duration_ns: i64,
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn dusk_host_toast(toast: *const DuskHostToast) {
        if toast.is_null() { return; }
        let toast = unsafe { &*toast };
        crate::overlay::notify(
            host_string(toast.r#type, toast.type_len),
            host_string(toast.title, toast.title_len),
            host_string(toast.content, toast.content_len),
            std::time::Duration::from_nanos(toast.duration_ns.max(0) as u64),
        );
    }

    #[repr(C)]
    struct AchievementMirror {
        key: *const c_char,
        name: *const c_char,
        description: *const c_char,
        category: u8,
        is_counter: bool,
        goal: i32,
        progress: i32,
        unlocked: bool,
    }
    const _: () = assert!(std::mem::size_of::<AchievementMirror>() == 40);
    const _: () = assert!(std::mem::offset_of!(AchievementMirror, goal) == 28);
    const _: () = assert!(std::mem::offset_of!(AchievementMirror, unlocked) == 36);

    pub fn achievements_snapshot() -> Option<Value> {
        let system = unsafe { achievements_get() };
        if system.is_null() {
            return None;
        }
        let vec_buf = unsafe { achievements_list(system) };
        let mut items = Vec::new();
        for a in vec_buf.as_slice() {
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

    pub fn restore_mode(speedrun: bool) {
        unsafe extern "C" {
            #[link_name = "_ZN4dusk8gamemode17g_GameModeManagerE"]
            static mut manager: u8;
            #[link_name = "_ZN4dusk8gamemode15GameModeManager21setGameModeToPreviousEv"]
            fn restore(manager: *mut u8);
        }
        unsafe { restore(std::ptr::addr_of_mut!(manager)) };
        SPEEDRUN.store(speedrun, Ordering::Release);
    }

    pub fn speedrun_active() -> bool {
        SPEEDRUN.load(Ordering::Acquire)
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
        reset_switch_push();
        true
    }

    // ------------------------------------------------------------------
    // Touch icons + layout editor
    // ------------------------------------------------------------------

    unsafe extern "C" {
        fn dusk_host_midna_icon_source(len: *mut usize) -> *const c_char;
        fn dusk_host_item_icon_source(control: i32, len: *mut usize) -> *const c_char;
        #[link_name = "_ZN4dusk2ui19midna_icon_revisionEv"]
        fn midna_icon_revision() -> u64;
        fn dusk_host_icon_rgba(
            source: *const c_char,
            len: usize,
            pixels: *mut *const u8,
            bytes: *mut usize,
            width: *mut i32,
            height: *mut i32,
        ) -> bool;
    }

    fn ui_string(ptr: *const c_char, len: usize) -> String {
        if ptr.is_null() || len > 1 << 26 {
            return String::new();
        }
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) }).into_owned()
    }

    fn fnv_hash_source(source: &str) -> u64 {
        let mut hash = 1469598103934665603u64;
        for byte in source.bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(1099511628211);
        }
        hash
    }

    pub fn icon_source(which: u32) -> Option<(String, u64)> {
        let mut len = 0usize;
        let ptr = unsafe {
            match which {
                0..=2 => dusk_host_item_icon_source(which as i32 + 1, &mut len),
                3 => dusk_host_midna_icon_source(&mut len),
                _ => return None,
            }
        };
        let name = ui_string(ptr, len);
        if name.is_empty() {
            return None;
        }
        let revision = if which == 3 {
            unsafe { midna_icon_revision() }
        } else {
            fnv_hash_source(&name)
        };
        Some((name, revision))
    }

    pub fn touch_icon(source: &str, revision: u64) -> Option<(u64, u32, u32, Vec<u8>)> {
        let (mut pixels, mut bytes, mut width, mut height) =
            (std::ptr::null(), 0usize, 0i32, 0i32);
        let ok = unsafe {
            dusk_host_icon_rgba(
                source.as_ptr().cast(),
                source.len(),
                &mut pixels,
                &mut bytes,
                &mut width,
                &mut height,
            )
        };
        if !ok || width <= 0 || height <= 0 || pixels.is_null() {
            return None;
        }
        if bytes != width as usize * height as usize * 4 {
            return None;
        }
        Some((
            revision,
            width as u32,
            height as u32,
            unsafe { std::slice::from_raw_parts(pixels, bytes) }.to_vec(),
        ))
    }

}

#[cfg(feature = "real-core")]
pub use imp::*;
