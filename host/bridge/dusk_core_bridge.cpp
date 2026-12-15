#include "global.h"
#include "../include/dusk_host.h"

#include <aurora/aurora.h>
#include <aurora/aurora_readback.h>
#include <aurora/lib/window.hpp>
#include "../../extern/aurora/lib/rmlui.hpp"
#include "../../extern/aurora/lib/device.hpp"
#include "../../extern/aurora/lib/dolphin/vi/vi_internal.hpp"
#include <SDL3/SDL_events.h>
#include <SDL3/SDL_keyboard.h>
#include <SDL3/SDL_scancode.h>
#include <SDL3/SDL_log.h>
#include <SDL3/SDL_thread.h>
#if defined(__ANDROID__)
#include <SDL3/SDL_system.h>
#endif
#include <dolphin/pad.h>
#include <dusk/audio/DuskAudioSystem.h>
#include <dusk/presentation.hpp>
#include <dusk/main.h>
#include <dusk/dusk.h>
#include <dusk/ui/ui.hpp>
#include <dusk/ui/touch_snapshot.h>
#include <dusk/ui/icon_provider.hpp>
#include <dusk/ui/touch_controls_common.hpp>
#include <dusk/ui/prelaunch.hpp>
#include <dusk/ui/editor.hpp>
#include <dusk/settings.h>
#include <dusk/config.hpp>
#include <dusk/iso_validate.hpp>
#include <dusk/save_manager.hpp>
#include <dusk/mod_loader.hpp>
#include <dusk/mods/catalog.hpp>
#include <dusk/mods/queue.hpp>
#include <dusk/mods/log_buffer.hpp>
#include <dusk/commands.hpp>
#include <dusk/action_bindings.h>
#include <dusk/map_loader_definitions.h>
#include <dusk/achievements.h>
#include <dusk/language.hpp>
#include <dusk/livesplit.h>
#include <dusk/speedrun.h>
#include <dusk/game_mode.hpp>
#include <dolphin/gx/GXAurora.h>
#include <dolphin/vi.h>
#include <m_Do/m_Do_graphic.h>
#include <dusk/data.hpp>
#include <nlohmann/json.hpp>
#include <borealis/sentry.hpp>
#include <d/d_com_inf_game.h>
#include <f_op/f_op_overlap_mng.h>
#include <fmt/format.h>
#include <cstdio>

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstring>
#include <thread>
#include <cstdlib>
#include <deque>
#include <string>
#include <thread>
#include <vector>
#include <mutex>

#if defined(__ANDROID__)
#include <jni.h>
#endif

int game_main(int argc, char* argv[]);

#ifdef DUSK_RECKO_GX
extern void* MEM1Start;
extern void* MEM1End;

struct ReckoMem1Info {
    uintptr_t base;
    uintptr_t size;
};

extern "C" {
typedef ReckoMem1Info (*ReckoMem1Provider)();
void recko_gx_set_mem1_provider(ReckoMem1Provider provider);
void recko_gx_present(uint32_t width, uint32_t height);
int recko_gx_readback_rgba8(uint8_t* dst, uint32_t capacity, uint32_t* width, uint32_t* height);
}

static ReckoMem1Info recko_mem1_info() {
    auto* begin = static_cast<uint8_t*>(MEM1Start);
    auto* end = static_cast<uint8_t*>(MEM1End);
    return {reinterpret_cast<uintptr_t>(begin), static_cast<uintptr_t>(end - begin)};
}

#endif

static void dump_shot_if_due(uint32_t w, uint32_t h, const uint8_t* rgba) {
    static uint32_t frames = 0;
    static const char* shot_path = std::getenv("DUSK_SHOT_PATH");
    if (shot_path == nullptr) {
        return;
    }
    static const uint32_t shot_frame = [] {
        const char* v = std::getenv("DUSK_SHOT_FRAME");
        return v != nullptr ? static_cast<uint32_t>(std::atoi(v)) : 300;
    }();
    if (++frames < shot_frame || w == 0 || h == 0) {
        return;
    }
    if (FILE* f = std::fopen(shot_path, "wb")) {
        std::fprintf(f, "P6\n%u %u\n255\n", w, h);
        for (uint32_t y = 0; y < h; ++y) {
            for (uint32_t x = 0; x < w; ++x) {
                const uint8_t* px = rgba + (static_cast<size_t>(y) * w + x) * 4;
                std::fputc(px[0], f);
                std::fputc(px[1], f);
                std::fputc(px[2], f);
            }
        }
        std::fclose(f);
        std::fprintf(stderr, "DUSK_SHOT wrote %s (%ux%u)\n", shot_path, w, h);
    }
}


#ifdef DUSK_RECKO_GX
extern "C" {
GXRenderModeObj GXNtsc480IntDf = {
    VI_TVMODE_NTSC_INT, 640, 480, 480, 40, 0, 640, 480, VI_XFBMODE_DF, 0, 0,
    {6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6},
    {8, 8, 10, 12, 10, 8, 8},
};
GXRenderModeObj GXNtsc480Int = {
    VI_TVMODE_NTSC_INT, 640, 480, 480, 40, 0, 640, 480, VI_XFBMODE_DF, 0, 0,
    {6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6},
    {0, 0, 21, 22, 21, 0, 0},
};
} // extern "C"

namespace aurora::gx {
void copy_tex(const void*, bool) noexcept {}
} // namespace aurora::gx
#endif

namespace {

std::thread g_gameThread;
std::atomic<bool> g_gameFinished{false};
uint32_t g_width = 1;
uint32_t g_height = 1;
std::vector<uint8_t> g_frame;
std::mutex g_frameMutex;
uint32_t g_frameWidth = 0;
uint32_t g_frameHeight = 0;
std::mutex g_touchMutex;
std::deque<SDL_Event> g_touchQueue;
std::mutex g_touchSnapshotMutex;
dusk::ui::TouchSnapshot g_touchSnapshot{};
bool g_touchSnapshotValid = false;
dusk::ui::ControlLayout g_touchWorkingLayout{};
bool g_touchWorkingActive = false;

static void dusk_apply_disc_result();

static uint64_t dusk_touch_hash_source(const std::string& source) noexcept {
    uint64_t hash = 1469598103934665603ull;
    for (const unsigned char ch : source) {
        hash ^= ch;
        hash *= 1099511628211ull;
    }
    return hash;
}

}  // namespace

namespace dusk::ui {
void publish_touch_snapshot(const TouchSnapshot& snapshot) noexcept {
    std::lock_guard<std::mutex> lock(g_touchSnapshotMutex);
    g_touchSnapshot = snapshot;
    g_touchSnapshotValid = true;
}

bool copy_touch_snapshot(TouchSnapshot& out) noexcept {
    std::lock_guard<std::mutex> lock(g_touchSnapshotMutex);
    if (!g_touchSnapshotValid) {
        return false;
    }
    out = g_touchSnapshot;
    return true;
}
}  // namespace dusk::ui

namespace {

extern "C" bool dusk_core_touch_snapshot(dusk::ui::TouchSnapshot* out) {
    return out != nullptr && dusk::ui::copy_touch_snapshot(*out);
}

extern "C" bool dusk_core_touch_icon(
    uint32_t which, uint8_t* dst, uint32_t cap, uint32_t* w, uint32_t* h, uint64_t* rev_out) {
    using namespace dusk::ui;
    std::string source;
    uint64_t revision = 0;
    switch (which) {
    case 0:
        source = item_icon_source_for_button(Control::B);
        break;
    case 1:
        source = item_icon_source_for_button(Control::X);
        break;
    case 2:
        source = item_icon_source_for_button(Control::Y);
        break;
    case 3:
        source = midna_icon_source();
        revision = midna_icon_revision();
        break;
    default:
        return false;
    }
    if (which != 3) {
        revision = dusk_touch_hash_source(source);
    }
    if (rev_out != nullptr) {
        *rev_out = revision;
    }
    if (source.empty()) {
        return false;
    }
    auto pixels = icon_rgba_for_source(source);
    if (!pixels || pixels->width <= 0 || pixels->height <= 0) {
        return false;
    }
    if (w != nullptr) {
        *w = static_cast<uint32_t>(pixels->width);
    }
    if (h != nullptr) {
        *h = static_cast<uint32_t>(pixels->height);
    }
    if (dst == nullptr || cap < pixels->rgba.size()) {
        return false;
    }
    std::memcpy(dst, pixels->rgba.data(), pixels->rgba.size());
    return true;
}

extern "C" void dusk_core_touch_layout_begin() {
    g_touchWorkingLayout = dusk::getSettings().game.touchControlsLayout.getValue();
    g_touchWorkingLayout.version = dusk::ui::ControlLayout::Version;
    g_touchWorkingActive = true;
}

extern "C" uint32_t dusk_core_touch_layout_get_all(
    dusk::ui::TouchLayoutEntry* out, uint32_t cap) {
    const auto& layout = g_touchWorkingActive
        ? g_touchWorkingLayout
        : dusk::getSettings().game.touchControlsLayout.getValue();
    uint32_t count = 0;
    for (const auto& info : dusk::ui::touch_layout_controls()) {
        if (out != nullptr && count < cap) {
            auto props = info.props;
            if (const auto iter = layout.controls.find(info.layoutId);
                iter != layout.controls.end())
            {
                props = iter->second;
            }
            auto& entry = out[count];
            entry = {};
            std::snprintf(entry.id, sizeof(entry.id), "%s", std::string(info.layoutId).c_str());
            entry.x = props.x;
            entry.y = props.y;
            entry.w = props.w;
            entry.h = props.h;
            entry.scale = props.scale;
            entry.anchor = static_cast<int32_t>(props.anchor);
            entry.control = info.hasControl ? static_cast<int32_t>(info.control) : -1;
            entry.has_control = info.hasControl ? 1 : 0;
        }
        ++count;
    }
    return count;
}

extern "C" bool dusk_core_touch_layout_set(
    uint32_t index, float x, float y, float w, float h, float scale, int32_t anchor) {
    if (!g_touchWorkingActive) {
        return false;
    }
    const auto controls = dusk::ui::touch_layout_controls();
    if (index >= controls.size()) {
        return false;
    }
    dusk::ui::ControlProps props;
    props.x = x;
    props.y = y;
    props.w = std::max(w, 1.0f);
    props.h = std::max(h, 1.0f);
    props.scale = std::max(scale, 0.25f);
    props.anchor = static_cast<dusk::ui::ControlAnchor>(anchor);
    g_touchWorkingLayout.controls[std::string(controls[index].layoutId)] = props;
    g_touchWorkingLayout.version = dusk::ui::ControlLayout::Version;
    return true;
}

extern "C" void dusk_core_touch_layout_commit() {
    if (!g_touchWorkingActive) {
        return;
    }
    g_touchWorkingLayout.version = dusk::ui::ControlLayout::Version;
    dusk::getSettings().game.touchControlsLayout.setValue(g_touchWorkingLayout);
    dusk::config::save();
    g_touchWorkingActive = false;
}

extern "C" void dusk_core_touch_layout_cancel() {
    g_touchWorkingActive = false;
}

extern "C" bool dusk_core_touch_layout_reset_working() {
    if (!g_touchWorkingActive) {
        return false;
    }
    g_touchWorkingLayout = dusk::ui::ControlLayout{};
    g_touchWorkingLayout.version = dusk::ui::ControlLayout::Version;
    return true;
}

static uint32_t dusk_copy_json(const std::string& text, char* buf, uint32_t cap) {
    const auto size = static_cast<uint32_t>(text.size());
    if (buf != nullptr && cap > size) {
        std::memcpy(buf, text.data(), size);
        buf[size] = '\0';
    }
    return size;
}

static std::string dusk_result_json(bool ok, const std::string& message) {
    return nlohmann::json{{"ok", ok}, {"message", message}}.dump();
}

extern "C" uint32_t dusk_settings_snapshot(char* buf, uint32_t cap) {
    nlohmann::json out = nlohmann::json::object();
    dusk::config::EnumerateRegistered([&out](dusk::config::ConfigVarBase& var) {
        const std::string name = var.getName();
        if (name == "game.touchControlsLayout") {
            return;
        }
        out[name] = var.getImpl()->dumpToJson(var);
    });
    return dusk_copy_json(out.dump(), buf, cap);
}

extern "C" bool dusk_settings_set(const char* name, const char* json_text) {
    if (name == nullptr || json_text == nullptr) {
        return false;
    }
    auto* var = dusk::config::GetConfigVar(name);
    if (var == nullptr) {
        return false;
    }
    try {
        var->getImpl()->loadFromJson(*var, nlohmann::json::parse(json_text));
    } catch (...) {
        return false;
    }
    auto& s = dusk::getSettings();
    const std::string key = name;
    if (key == "video.enableFullscreen") {
        VISetWindowFullscreen(s.video.enableFullscreen.getValue());
    } else if (key == "video.lockAspectRatio") {
        AuroraSetViewportPolicy(s.video.lockAspectRatio.getValue() ? AURORA_VIEWPORT_FIT
                                                                    : AURORA_VIEWPORT_STRETCH);
    } else if (key == "game.internalResolutionScale") {
        dusk::applyInternalResolutionScale(s.game.internalResolutionScale.getValue());
    } else if (key == "game.resampler") {
        dusk::applyResampler(s.game.resampler.getValue());
    } else if (key == "audio.masterVolume") {
        dusk::audio::SetMasterVolume(
            dusk::audio::MasterVolumeToLinear(s.audio.masterVolume.getValue() / 100.0f));
    } else if (key == "audio.enableReverb") {
        dusk::audio::SetEnableReverb(s.audio.enableReverb.getValue());
    } else if (key == "audio.outputMode") {
        dusk::audio::Reinitialize();
    } else if (key == "game.allowBackgroundInput") {
        aurora_set_background_input(s.game.allowBackgroundInput.getValue());
    } else if (key == "game.enableFrameInterpolation" || key == "video.maxFrameRate") {
        dusk::presentation::update_frame_rate_preference();
    } else if (key == "game.speedrunMode") {
        if (s.game.speedrunMode.getValue()) {
            dusk::speedrun::registerSpeedrunGameMode();
        } else {
            if (dusk::speedrun::isActive()) {
                // C++ pops the settings window here; host panels live outside the game.
            }
            dusk::speedrun::unregisterSpeedrunGameMode();
        }
    } else if (key == "game.liveSplitEnabled") {
        if (s.game.liveSplitEnabled.getValue()) {
            dusk::speedrun::connectLiveSplit();
        } else {
            dusk::speedrun::disconnectLiveSplit();
        }
    }
#if BOREALIS_HAS_DISCORD
    else if (key == "game.enableDiscordPresence") {
        if (s.game.enableDiscordPresence.getValue()) {
            dusk::discord::initialize();
        } else {
            dusk::discord::shutdown();
        }
    }
#endif
    dusk::config::save();
    return true;
}

extern "C" void dusk_settings_save() {
    dusk::config::save();
}

extern "C" void dusk_restore_window_size() {
    VISetWindowFullscreen(false);
    VISetWindowSize(FB_WIDTH * 2, FB_HEIGHT * 2);
    VICenterWindow();
}

extern "C" bool dusk_open_data_path() {
    return dusk::data::open_data_path();
}

extern "C" bool dusk_speedrun_active() {
    return dusk::speedrun::isActive();
}

extern "C" uint32_t dusk_prelaunch_info(char* buf, uint32_t cap) {
    const auto& state = dusk::ui::prelaunch_state();
    const auto region_name = [](dusk::iso::Region region) {
        switch (region) {
        case dusk::iso::Region::NorthAmerica:
            return "USA";
        case dusk::iso::Region::Japan:
            return "JPN";
        case dusk::iso::Region::Europe:
            return "EUR";
        case dusk::iso::Region::Korea:
            return "KOR";
        default:
            return "Unknown";
        }
    };
    nlohmann::json modes = nlohmann::json::array();
    const auto& registered = dusk::gamemode::getGameModeManager().getRegisteredGameModes();
    std::vector<const dusk::gamemode::GameMode*> ordered;
    if (const auto it = registered.find(dusk::gamemode::kVanillaGameModeId);
        it != registered.end())
    {
        ordered.push_back(&it->second);
    }
    for (const auto& [id, mode] : registered) {
        if (id != dusk::gamemode::kVanillaGameModeId) {
            ordered.push_back(&mode);
        }
    }
    std::string current_mode;
    if (const auto* current = dusk::gamemode::getGameModeManager().getCurrentGameMode()) {
        current_mode = current->getId();
    }
    for (const auto* mode : ordered) {
        modes.push_back({{"id", mode->getId()}, {"name", mode->getFullName()}});
    }
    nlohmann::json out{
        {"configuredDiscPath", state.configuredDiscPath},
        {"configuredDiscCanLaunch", state.configuredDiscCanLaunch},
        {"validation", static_cast<int>(state.configuredDiscValidation)},
        {"activeDiscPath", state.activeDiscPath},
        {"discChanged", !state.activeDiscPath.empty() && state.configuredDiscPath != state.activeDiscPath},
        {"restartPending", dusk::ui::is_restart_pending()},
        {"errorString", state.errorString},
        {"pendingDiscPath", state.pendingDiscPath},
        {"pendingValidation", static_cast<int>(state.pendingDiscValidation)},
        {"languageNotice", state.pendingLanguageUnavailableNotice},
        {"currentMode", current_mode},
        {"modes", modes},
        {"canCycleModes", !state.activeDiscPath.empty() && registered.size() > 1},
        {"modsInitialized", dusk::mods::ModLoader::instance().initialized()},
    };
    const auto& info = state.configuredDiscInfo;
    out["discDetail"] = fmt::format(
        "{} • {} Rev. {}", info.gameId, region_name(info.region), info.revision);
    out["langUnavailable"] = dusk::language::language_name(state.unavailableLanguage);
    out["langCurrent"] = dusk::language::language_name(dusk::getSettings().game.language.getValue());
    out["discGameId"] = info.gameId;
    return dusk_copy_json(out.dump(), buf, cap);
}

static std::thread g_discVerifyThread;
static std::mutex g_discVerifyMutex;
static bool g_discVerifyReady = false;
static std::string g_discVerifyPath;
static dusk::iso::DiscInfo g_discVerifyInfo{};
static dusk::iso::ValidationError g_discVerifyValidation = dusk::iso::ValidationError::Unknown;

static const char* dusk_disc_error_msg(dusk::iso::ValidationError error) {
    switch (error) {
    case dusk::iso::ValidationError::IOError:
        return "Unable to read the selected file.";
    case dusk::iso::ValidationError::InvalidImage:
        return "The selected file is not a valid disc image.";
    case dusk::iso::ValidationError::WrongGame:
        return "The selected game is not supported by Dusklight.";
    case dusk::iso::ValidationError::WrongVersion:
        return "Dusklight does not currently support the Wii's Korean version.";
    case dusk::iso::ValidationError::Canceled:
        return "Disc verification was canceled. Dusklight cannot guarantee the selected disc "
               "image is compatible.";
    case dusk::iso::ValidationError::HashMismatch:
        return "The selected disc image did not pass hash verification. It may be corrupt or "
               "modified.";
    case dusk::iso::ValidationError::Success:
        return "The selected disc image is valid.";
    default:
        return "The selected disc image could not be validated.";
    }
}

static dusk::DiscVerificationState dusk_verification_to_config(
    dusk::iso::ValidationError validation) {
    switch (validation) {
    case dusk::iso::ValidationError::Success:
        return dusk::DiscVerificationState::Success;
    case dusk::iso::ValidationError::HashMismatch:
        return dusk::DiscVerificationState::HashMismatch;
    default:
        return dusk::DiscVerificationState::Unknown;
    }
}

static void dusk_apply_disc_result() {
    std::string path;
    dusk::iso::DiscInfo info{};
    dusk::iso::ValidationError validation = dusk::iso::ValidationError::Unknown;
    {
        std::lock_guard<std::mutex> lock(g_discVerifyMutex);
        if (!g_discVerifyReady) {
            return;
        }
        g_discVerifyReady = false;
        path = g_discVerifyPath;
        info = g_discVerifyInfo;
        validation = g_discVerifyValidation;
    }
    auto& state = dusk::ui::prelaunch_state();
    if (validation == dusk::iso::ValidationError::HashMismatch ||
        validation == dusk::iso::ValidationError::Canceled)
    {
        state.pendingDiscPath = path;
        state.pendingDiscInfo = info;
        state.pendingDiscValidation = validation;
        state.errorString = dusk_disc_error_msg(validation);
        return;
    }
    if (validation == dusk::iso::ValidationError::Success) {
        state.configuredDiscPath = path;
        state.configuredDiscCanLaunch = true;
        state.configuredDiscInfo = info;
        state.configuredDiscValidation = validation;
        if (state.activeDiscPath.empty() || path == state.activeDiscPath) {
            state.activeDiscPath = path;
            state.activeDiscInfo = info;
        }
        const auto previousPath = dusk::getSettings().backend.isoPath.getValue();
        const auto previousVerification = dusk::getSettings().backend.isoVerification.getValue();
        const auto verification = dusk_verification_to_config(validation);
        dusk::getSettings().backend.isoPath.setValue(path);
        dusk::getSettings().backend.isoVerification.setValue(verification);
        dusk::config::save();
        if (previousPath != path || previousVerification != verification) {
            dusk::iso::log_verification_state(path, verification);
        }
        state.errorString.clear();
        state.pendingDiscPath.clear();
        state.pendingDiscInfo = {};
        state.pendingDiscValidation = dusk::iso::ValidationError::Unknown;
        dusk::ui::refresh_configured_disc_state();
        return;
    }
    state.pendingDiscPath.clear();
    state.pendingDiscInfo = {};
    state.pendingDiscValidation = dusk::iso::ValidationError::Unknown;
    state.errorString = dusk_disc_error_msg(validation);
}

extern "C" bool dusk_prelaunch_set_disc(const char* path) {
    if (path == nullptr) {
        return false;
    }
    if (g_discVerifyThread.joinable()) {
        g_discVerifyThread.join();
    }
    const std::string disc_path = path;
    g_discVerifyThread = std::thread([disc_path] {
        dusk::iso::DiscInfo info{};
        dusk::iso::VerificationStatus status;
        dusk::iso::ValidationError validation = dusk::iso::ValidationError::Unknown;
        try {
            validation = dusk::iso::validate(disc_path.c_str(), status, info);
        } catch (...) {
            validation = dusk::iso::ValidationError::Unknown;
        }
        std::lock_guard<std::mutex> lock(g_discVerifyMutex);
        g_discVerifyPath = disc_path;
        g_discVerifyInfo = info;
        g_discVerifyValidation = validation;
        g_discVerifyReady = true;
    });
    return true;
}

extern "C" bool dusk_prelaunch_cycle_mode(int32_t delta) {
    const auto& registered = dusk::gamemode::getGameModeManager().getRegisteredGameModes();
    if (registered.size() <= 1) {
        return false;
    }
    std::vector<std::string> order;
    if (registered.contains(dusk::gamemode::kVanillaGameModeId)) {
        order.push_back(dusk::gamemode::kVanillaGameModeId);
    }
    for (const auto& [id, mode] : registered) {
        if (id != dusk::gamemode::kVanillaGameModeId) {
            order.push_back(id);
        }
    }
    const auto* current = dusk::gamemode::getGameModeManager().getCurrentGameMode();
    const std::string current_id = current != nullptr ? current->getId() : dusk::gamemode::kVanillaGameModeId;
    size_t index = 0;
    for (size_t i = 0; i < order.size(); ++i) {
        if (order[i] == current_id) {
            index = i;
            break;
        }
    }
    const auto next = (static_cast<int32_t>(index) + delta) % static_cast<int32_t>(order.size());
    const auto wrapped = next < 0 ? next + static_cast<int32_t>(order.size()) : next;
    return dusk::gamemode::getGameModeManager().setCurrentGameMode(order[static_cast<size_t>(wrapped)]);
}

extern "C" int32_t dusk_prelaunch_try_play() {
    const auto& state = dusk::ui::prelaunch_state();
    if (state.activeDiscPath.empty()) {
        return 0;
    }
    if (const auto* gameMode = dusk::gamemode::getGameModeManager().getCurrentGameMode();
        gameMode != nullptr && !gameMode->invokeOnPlayFunction())
    {
        dusk::gamemode::getGameModeManager().setCurrentGameMode(dusk::gamemode::kVanillaGameModeId);
        return 2;
    }
    return 1;
}

extern "C" bool dusk_prelaunch_confirm_mismatch() {
    auto& state = dusk::ui::prelaunch_state();
    if (state.pendingDiscPath.empty()) {
        return false;
    }
    const std::string path = state.pendingDiscPath;
    const auto info = state.pendingDiscInfo;
    const auto validation = state.pendingDiscValidation;
    state.pendingDiscPath.clear();
    state.pendingDiscInfo = {};
    state.pendingDiscValidation = dusk::iso::ValidationError::Unknown;
    state.errorString.clear();
    state.configuredDiscPath = path;
    state.configuredDiscCanLaunch = true;
    state.configuredDiscInfo = info;
    state.configuredDiscValidation = validation;
    if (state.activeDiscPath.empty() || path == state.activeDiscPath) {
        state.activeDiscPath = path;
        state.activeDiscInfo = info;
    }
    dusk::getSettings().backend.isoPath.setValue(path);
    dusk::getSettings().backend.isoVerification.setValue(
        validation == dusk::iso::ValidationError::Success ? dusk::DiscVerificationState::Success
                                                           : dusk::DiscVerificationState::HashMismatch);
    dusk::config::save();
    dusk::ui::refresh_configured_disc_state();
    return true;
}

extern "C" uint32_t dusk_mods_snapshot(char* buf, uint32_t cap) {
    nlohmann::json mods = nlohmann::json::array();
    auto& loader = dusk::mods::ModLoader::instance();
    for (const auto& mod : loader.mods()) {
        mods.push_back({
            {"id", mod.metadata.id},
            {"name", mod.metadata.name},
            {"version", mod.metadata.version},
            {"author", mod.metadata.author},
            {"description", mod.metadata.description},
            {"active", mod.active},
            {"loadFailed", mod.loadFailed},
            {"failureReason", mod.failureReason},
            {"enabled", mod.is_enabled()},
            {"suspended", mod.suspendedByProvider},
            {"canUninstall", loader.can_uninstall(mod)},
        });
    }
    nlohmann::json queue_items = nlohmann::json::array();
    for (const auto& item : dusk::mods::queue::items()) {
        queue_items.push_back({
            {"key", item.id},
            {"modId", item.modId},
            {"name", item.name},
            {"version", item.version},
            {"state", static_cast<int>(item.state)},
            {"completed", item.completed},
            {"total", item.total},
            {"message", item.message},
        });
    }
    nlohmann::json out{
        {"generation", loader.generation()},
        {"initialized", loader.initialized()},
        {"mods", mods},
        {"queue", queue_items},
    };
    return dusk_copy_json(out.dump(), buf, cap);
}

extern "C" bool dusk_mod_set_enabled(const char* id, bool enabled) {
    if (id == nullptr) {
        return false;
    }
    auto& loader = dusk::mods::ModLoader::instance();
    if (enabled) {
        loader.request_enable(id);
    } else {
        loader.request_disable(id);
    }
    return true;
}

extern "C" bool dusk_mod_uninstall(const char* id) {
    if (id == nullptr) {
        return false;
    }
    (void)dusk::mods::ModLoader::instance().request_uninstall(id);
    return true;
}

extern "C" bool dusk_mod_install(const char* path) {
    if (path == nullptr) {
        return false;
    }
    (void)dusk::mods::ModLoader::instance().request_install(std::filesystem::path(path));
    return true;
}

extern "C" bool dusk_mod_reload(const char* id) {
    if (id == nullptr) {
        return false;
    }
    (void)dusk::mods::ModLoader::instance().request_reload(id);
    return true;
}

extern "C" void dusk_queue_action(const char* key, int32_t action) {
    if (key == nullptr) {
        return;
    }
    switch (action) {
    case 0:
        dusk::mods::queue::pause(key);
        break;
    case 1:
        dusk::mods::queue::resume(key);
        break;
    case 2:
        dusk::mods::queue::retry(key);
        break;
    case 3:
        dusk::mods::queue::cancel(key);
        break;
    case 4:
        dusk::mods::queue::clear(key);
        break;
    default:
        break;
    }
}

static borealis::Task<dusk::mods::catalog::FetchResult> g_catalogTask;
static bool g_catalogStarted = false;
static std::optional<dusk::mods::catalog::Detail> g_catalogDetail;
static borealis::Task<dusk::mods::catalog::DetailFetchResult> g_catalogDetailTask;
static bool g_catalogDetailStarted = false;

extern "C" void dusk_catalog_fetch(const char* search, const char* category, int32_t sort, int32_t page) {
    dusk::mods::catalog::Query query;
    query.search = search != nullptr ? search : "";
    query.category = category != nullptr ? category : "";
    query.sort = static_cast<dusk::mods::catalog::Sort>(sort);
    query.page = page > 0 ? page : 1;
    g_catalogTask = dusk::mods::catalog::fetch_page(query);
    g_catalogStarted = true;
}

extern "C" uint32_t dusk_catalog_poll(char* buf, uint32_t cap) {
    static std::optional<std::string> cached;
    if (cached) {
        const uint32_t size = dusk_copy_json(*cached, buf, cap);
        if (cap > size) {
            cached.reset();
        }
        return size;
    }
    nlohmann::json out;
    if (!g_catalogStarted) {
        out = {{"state", "idle"}};
    } else if (!g_catalogTask.ready()) {
        out = {{"state", "loading"}};
    } else {
        auto result = g_catalogTask.try_take();
        g_catalogStarted = false;
        if (!result || !result->page) {
            out = {{"state", "error"}, {"error", result ? result->error : std::string("fetch failed")}};
        } else {
            nlohmann::json mods = nlohmann::json::array();
            for (const auto& mod : result->page->mods) {
                mods.push_back({
                    {"id", mod.id},
                    {"name", mod.name},
                    {"version", mod.version},
                    {"author", mod.author.name},
                    {"summary", mod.summary},
                    {"downloads", mod.downloads},
                    {"endorsements", mod.endorsements},
                    {"packageSize", mod.packageSize},
                    {"nativeCode", mod.containsNativeCode},
                });
            }
            nlohmann::json categories = nlohmann::json::array();
            for (const auto& cat : result->page->categories) {
                categories.push_back({{"slug", cat.slug}, {"name", cat.name}, {"count", cat.modCount}});
            }
            out = {
                {"state", "ready"},
                {"mods", mods},
                {"categories", categories},
                {"page", result->page->pagination.page},
                {"pageCount", result->page->pagination.pageCount},
                {"total", result->page->pagination.total},
            };
        }
        cached = out.dump();
        const uint32_t size = dusk_copy_json(*cached, buf, cap);
        if (cap > size) {
            cached.reset();
        }
        return size;
    }
    return dusk_copy_json(out.dump(), buf, cap);
}

extern "C" void dusk_catalog_detail(const char* id) {
    if (id == nullptr) {
        return;
    }
    g_catalogDetailTask = dusk::mods::catalog::fetch_detail(id);
    g_catalogDetailStarted = true;
    g_catalogDetail.reset();
}

static std::string dusk_strip_html(std::string_view html) {
    std::string out;
    bool in_tag = false;
    for (const char ch : html) {
        if (ch == '<') {
            in_tag = true;
        } else if (ch == '>') {
            in_tag = false;
        } else if (!in_tag) {
            out += ch;
        }
    }
    return out;
}

extern "C" uint32_t dusk_catalog_detail_poll(char* buf, uint32_t cap) {
    static std::optional<std::string> cached;
    if (cached) {
        const uint32_t size = dusk_copy_json(*cached, buf, cap);
        if (cap > size) {
            cached.reset();
        }
        return size;
    }
    nlohmann::json out;
    if (!g_catalogDetailStarted) {
        out = {{"state", "idle"}};
    } else if (!g_catalogDetailTask.ready()) {
        out = {{"state", "loading"}};
    } else {
        auto result = g_catalogDetailTask.try_take();
        g_catalogDetailStarted = false;
        if (!result || !result->detail) {
            out = {{"state", "error"}, {"error", result ? result->error : std::string("fetch failed")}};
        } else {
            g_catalogDetail = result->detail;
            const auto& mod = result->detail->mod;
            out = {
                {"state", "ready"},
                {"id", mod.id},
                {"name", mod.name},
                {"version", mod.version},
                {"author", mod.author.name},
                {"official", mod.author.official},
                {"summary", mod.summary},
                {"description", dusk_strip_html(result->detail->descriptionHtml)},
                {"downloads", mod.downloads},
                {"endorsements", mod.endorsements},
                {"packageSize", mod.packageSize},
                {"nativeCode", mod.containsNativeCode},
                {"siteUrl", result->detail->siteUrl},
                {"license", result->detail->license.value_or("")},
            };
        }
        cached = out.dump();
        const uint32_t size = dusk_copy_json(*cached, buf, cap);
        if (cap > size) {
            cached.reset();
        }
        return size;
    }
    return dusk_copy_json(out.dump(), buf, cap);
}

extern "C" bool dusk_catalog_install() {
    if (!g_catalogDetail) {
        return false;
    }
    const auto& detail = *g_catalogDetail;
    std::optional<dusk::mods::queue::Icon> icon;
    if (detail.mod.icon) {
        const auto* chosen = &detail.mod.icon->sources.back();
        for (const auto& source : detail.mod.icon->sources) {
            if (source.width >= 128) {
                chosen = &source;
                break;
            }
        }
        if (!chosen->pngUrl.empty()) {
            icon = dusk::mods::queue::Icon{
                .url = chosen->pngUrl,
                .width = chosen->width,
                .height = 0,
            };
        }
    }
    dusk::mods::queue::Request request{
        .id = detail.mod.id,
        .name = detail.mod.name,
        .version = detail.mod.version,
        .source = detail.download,
        .icon = icon,
    };
    if (detail.mod.containsNativeCode && !dusk::mods::catalog::supports_native_installs()) {
        return false;
    }
    return dusk::mods::queue::enqueue(request);
}

static dusk::CommandState g_consoleState;

extern "C" uint32_t dusk_console_exec(const char* cmd, char* buf, uint32_t cap) {
    std::vector<std::string> lines;
    if (cmd != nullptr && cmd[0] != '\0') {
        dusk::runCommand(cmd, g_consoleState, [&lines](std::string text) {
            lines.push_back(std::move(text));
        });
    }
    nlohmann::json out = {{"lines", lines}};
    return dusk_copy_json(out.dump(), buf, cap);
}

extern "C" uint32_t dusk_console_history(char* buf, uint32_t cap) {
    return dusk_copy_json(nlohmann::json(g_consoleState.history).dump(), buf, cap);
}

extern "C" uint32_t dusk_logs_tail(int32_t count, char* buf, uint32_t cap) {
    std::vector<dusk::mods::log::Line> lines;
    const auto range = dusk::mods::log::copy_since(0, lines);
    (void)range;
    const auto ids = dusk::mods::log::ids();
    if (count > 0 && lines.size() > static_cast<size_t>(count)) {
        lines.erase(lines.begin(), lines.begin() + (lines.size() - static_cast<size_t>(count)));
    }
    nlohmann::json out = nlohmann::json::array();
    for (const auto& line : lines) {
        out.push_back({
            {"seq", line.seq},
            {"timeMs", line.timeMs},
            {"level", static_cast<int>(line.level)},
            {"mod", line.modIndex < ids.size() ? ids[line.modIndex] : std::string()},
            {"message", line.message},
        });
    }
    return dusk_copy_json(out.dump(), buf, cap);
}

extern "C" void dusk_logs_clear() {
    dusk::mods::log::clear();
}

extern "C" uint32_t dusk_saves_snapshot(char* buf, uint32_t cap) {
    using namespace dusk::save_manager;
    const auto& state = dusk::ui::prelaunch_state();
    nlohmann::json saves = nlohmann::json::array();
    const auto& registered = dusk::gamemode::getGameModeManager().getRegisteredGameModes();
    std::vector<std::pair<std::string, std::string>> modes;
    const auto add_mode = [&modes](const auto& mode) {
        if (std::none_of(modes.begin(), modes.end(),
                         [&mode](const auto& entry) { return entry.first == mode.getSaveName(); }))
        {
            modes.push_back({mode.getSaveName(), mode.getFullName()});
        }
    };
    if (const auto it = registered.find(dusk::gamemode::kVanillaGameModeId); it != registered.end()) {
        add_mode(it->second);
    }
    for (const auto& [id, mode] : registered) {
        if (id != dusk::gamemode::kVanillaGameModeId) {
            add_mode(mode);
        }
    }
    const StorageKind preferred = dusk::getSettings().backend.cardFileType.getValue() == 0
        ? StorageKind::RawImage
        : StorageKind::GciDirectory;
    bool needs_disc = state.configuredDiscPath.empty();
    for (const auto& [save_name, label] : modes) {
        nlohmann::json entry{
            {"saveName", save_name},
            {"label", label},
            {"present", false},
            {"size", 0},
            {"modified", 0},
            {"mods", nlohmann::json::array()},
        };
        if (!needs_disc) {
            if (const auto identity = identity_for_disc(state.configuredDiscInfo, save_name)) {
                if (auto storage = resolve_storage(identity->game, preferred)) {
                    if (auto info = inspect_save(storage.value, *identity)) {
                        entry["present"] = info.value.present;
                        entry["size"] = info.value.size;
                        entry["modified"] = info.value.modifiedTime;
                        for (const auto& mod : info.value.mods) {
                            entry["mods"].push_back(
                                {{"id", mod.id}, {"version", mod.version}, {"size", mod.size}});
                        }
                        if (auto backups = list_backups(storage.value, *identity)) {
                            entry["backupCount"] = backups.value.size();
                        }
                    }
                }
            }
        }
        saves.push_back(entry);
    }
    nlohmann::json out{
        {"needsDisc", needs_disc},
        {"restartPending", dusk::ui::is_restart_pending()},
        {"saves", saves},
    };
    return dusk_copy_json(out.dump(), buf, cap);
}

static bool dusk_save_context(const std::string& save_name, dusk::save_manager::Storage& storage,
                              dusk::save_manager::SaveIdentity& identity, std::string& error) {
    using namespace dusk::save_manager;
    const auto& state = dusk::ui::prelaunch_state();
    if (dusk::ui::is_restart_pending() ||
        (!state.activeDiscPath.empty() && state.configuredDiscPath != state.activeDiscPath))
    {
        error = "Restart required before managing saves.";
        return false;
    }
    auto found = identity_for_disc(state.configuredDiscInfo, save_name);
    if (!state.configuredDiscCanLaunch || !found) {
        error = "A disc must be configured before managing saves.";
        return false;
    }
    const StorageKind preferred = dusk::getSettings().backend.cardFileType.getValue() == 0
        ? StorageKind::RawImage
        : StorageKind::GciDirectory;
    auto resolved = resolve_storage(found->game, preferred);
    if (!resolved) {
        error = resolved.result.message;
        return false;
    }
    identity = *found;
    storage = resolved.value;
    return true;
}

extern "C" uint32_t dusk_save_delete(const char* save_name, char* buf, uint32_t cap) {
    dusk::save_manager::Storage storage;
    dusk::save_manager::SaveIdentity identity;
    std::string error;
    bool ok = false;
    std::string message;
    if (save_name != nullptr && dusk_save_context(save_name, storage, identity, error)) {
        auto result = dusk::save_manager::delete_save(storage, identity);
        ok = result.ok;
        message = result.message;
    } else {
        message = error;
    }
    return dusk_copy_json(dusk_result_json(ok, message), buf, cap);
}

extern "C" uint32_t dusk_save_export(const char* save_name, bool include_mods, const char* dest, char* buf, uint32_t cap) {
    using namespace dusk::save_manager;
    dusk::save_manager::Storage storage;
    dusk::save_manager::SaveIdentity identity;
    std::string error;
    bool ok = false;
    std::string message;
    if (save_name != nullptr && dest != nullptr &&
        dusk_save_context(save_name, storage, identity, error))
    {
        auto result = build_export(storage, identity, include_mods);
        if (result) {
            std::error_code ec;
            std::filesystem::copy_file(result.value.path, dest,
                                         std::filesystem::copy_options::overwrite_existing, ec);
            ok = !ec;
            message = ok ? std::string("Exported.") : ec.message();
            remove_temporary_export(result.value);
        } else {
            message = result.result.message;
        }
    } else {
        message = error;
    }
    return dusk_copy_json(dusk_result_json(ok, message), buf, cap);
}

extern "C" uint32_t dusk_save_import(const char* save_name, const char* src, int32_t mod_action, char* buf, uint32_t cap) {
    using namespace dusk::save_manager;
    dusk::save_manager::Storage storage;
    dusk::save_manager::SaveIdentity identity;
    std::string error;
    bool ok = false;
    std::string message;
    if (save_name != nullptr && src != nullptr &&
        dusk_save_context(save_name, storage, identity, error))
    {
        auto artifact = read_artifact(src);
        if (artifact) {
            auto action = mod_action == 1 ? ModDataAction::Clear
                            : mod_action == 2 ? ModDataAction::Keep
                                               : ModDataAction::Replace;
            auto result = import_artifact(storage, identity, artifact.value, action);
            ok = result.ok;
            message = result.message;
        } else {
            message = artifact.result.message;
        }
    } else {
        message = error;
    }
    return dusk_copy_json(dusk_result_json(ok, message), buf, cap);
}

extern "C" uint32_t dusk_save_backup_create(const char* save_name, char* buf, uint32_t cap) {
    dusk::save_manager::Storage storage;
    dusk::save_manager::SaveIdentity identity;
    std::string error;
    bool ok = false;
    std::string message;
    if (save_name != nullptr && dusk_save_context(save_name, storage, identity, error)) {
        auto result = dusk::save_manager::create_backup(storage, identity);
        ok = result.ok;
        message = result.message;
    } else {
        message = error;
    }
    return dusk_copy_json(dusk_result_json(ok, message), buf, cap);
}

extern "C" uint32_t dusk_save_backups(const char* save_name, char* buf, uint32_t cap) {
    dusk::save_manager::Storage storage;
    dusk::save_manager::SaveIdentity identity;
    std::string error;
    nlohmann::json out;
    if (save_name != nullptr && dusk_save_context(save_name, storage, identity, error)) {
        auto result = dusk::save_manager::list_backups(storage, identity);
        nlohmann::json backups = nlohmann::json::array();
        if (result) {
            for (const auto& backup : result.value) {
                backups.push_back({
                    {"name", backup.name},
                    {"path", backup.path.string()},
                    {"modified", std::chrono::duration_cast<std::chrono::seconds>(
                                     backup.modified.time_since_epoch())
                                     .count()},
                });
            }
        }
        out = {{"ok", static_cast<bool>(result)}, {"error", result.result.message}, {"backups", backups}};
    } else {
        out = {{"ok", false}, {"error", error}, {"backups", nlohmann::json::array()}};
    }
    return dusk_copy_json(out.dump(), buf, cap);
}

extern "C" uint32_t dusk_save_backup_restore(const char* save_name, const char* path, char* buf, uint32_t cap) {
    dusk::save_manager::Storage storage;
    dusk::save_manager::SaveIdentity identity;
    std::string error;
    bool ok = false;
    std::string message;
    if (save_name != nullptr && path != nullptr &&
        dusk_save_context(save_name, storage, identity, error))
    {
        auto result = dusk::save_manager::restore_backup(storage, identity, std::filesystem::path(path));
        ok = result.ok;
        message = result.message;
    } else {
        message = error;
    }
    return dusk_copy_json(dusk_result_json(ok, message), buf, cap);
}

extern "C" uint32_t dusk_save_backup_delete(const char* save_name, const char* path, char* buf, uint32_t cap) {
    dusk::save_manager::Storage storage;
    dusk::save_manager::SaveIdentity identity;
    std::string error;
    bool ok = false;
    std::string message;
    if (save_name != nullptr && path != nullptr &&
        dusk_save_context(save_name, storage, identity, error))
    {
        auto result = dusk::save_manager::delete_backup(storage, std::filesystem::path(path));
        ok = result.ok;
        message = result.message;
    } else {
        message = error;
    }
    return dusk_copy_json(dusk_result_json(ok, message), buf, cap);
}

extern "C" uint32_t dusk_warp_stages(char* buf, uint32_t cap) {
    nlohmann::json regions = nlohmann::json::array();
    for (const auto& region : gameRegions) {
        nlohmann::json maps = nlohmann::json::array();
        for (const auto& map : region.maps) {
            nlohmann::json rooms = nlohmann::json::array();
            for (const auto& room : map.mapRooms) {
                rooms.push_back(
                    {{"roomNo", static_cast<int>(room.roomNo)}, {"points", room.roomPoints}});
            }
            maps.push_back({
                {"label", std::string(dusk::ui::stage_option_label(map, false))},
                {"labelInternal", std::string(dusk::ui::stage_option_label(map, true))},
                {"file", map.mapFile != nullptr ? map.mapFile : ""},
                {"rooms", rooms},
            });
        }
        regions.push_back({{"name", region.regionName != nullptr ? region.regionName : ""}, {"maps", maps}});
    }
    return dusk_copy_json(regions.dump(), buf, cap);
}

extern "C" bool dusk_warp_go(const char* map_file, int32_t point, int32_t room_no, int32_t layer) {
    if (map_file == nullptr) {
        return false;
    }
    dComIfGp_setNextStage(map_file, static_cast<s16>(point), static_cast<u8>(room_no),
                          static_cast<s8>(layer));
    return true;
}

extern "C" uint32_t dusk_binds_snapshot(char* buf, uint32_t cap) {
    static const char* kActionNames[] = {
        "First Person Camera", "Call Midna", "Open Map Screen",
        "Toggle Minimap",     "Open Dusklight Menu", "Turbo Speed Button",
    };
    nlohmann::json actions = nlohmann::json::array();
    auto& binds = dusk::getActionBinds();
    for (int index = 0; index < static_cast<int>(dusk::ActionBinds::COUNT); ++index) {
        const auto action = static_cast<dusk::ActionBinds>(index);
        nlohmann::json ports = nlohmann::json::array();
        const auto it = binds.find(action);
        if (it != binds.end() && it->second.configVars != nullptr) {
            for (const auto& var : *it->second.configVars) {
                ports.push_back(var.getValue());
            }
        }
        actions.push_back({{"name", kActionNames[index]}, {"ports", ports}});
    }
    return dusk_copy_json(actions.dump(), buf, cap);
}

extern "C" bool dusk_bind_set(int32_t port, int32_t action, int32_t value) {
    auto& binds = dusk::getActionBinds();
    const auto it = binds.find(static_cast<dusk::ActionBinds>(action));
    if (it == binds.end() || it->second.configVars == nullptr || port < 0 || port >= 4) {
        return false;
    }
    (*it->second.configVars)[static_cast<size_t>(port)].setValue(value);
    dusk::config::save();
    return true;
}

extern "C" bool dusk_bind_clear_port(int32_t port) {
    if (port < 0 || port >= 4) {
        return false;
    }
    dusk::config::ClearAllActionBindings(port);
    dusk::config::save();
    return true;
}

extern "C" uint32_t dusk_toasts_snapshot(char* buf, uint32_t cap) {
    nlohmann::json toasts = nlohmann::json::array();
    for (const auto& toast : dusk::ui::get_toasts()) {
        toasts.push_back({
            {"type", std::string(toast.type)},
            {"title", std::string(toast.title)},
            {"content", std::string(toast.content)},
            {"durationMs", std::chrono::duration_cast<std::chrono::milliseconds>(toast.duration).count()},
        });
    }
    return dusk_copy_json(toasts.dump(), buf, cap);
}

extern "C" uint32_t dusk_achievements_snapshot(char* buf, uint32_t cap) {
    nlohmann::json items = nlohmann::json::array();
    for (const auto& achievement : dusk::AchievementSystem::get().getAchievements()) {
        items.push_back({
            {"key", achievement.key != nullptr ? achievement.key : ""},
            {"name", achievement.name != nullptr ? achievement.name : ""},
            {"description", achievement.description != nullptr ? achievement.description : ""},
            {"category", static_cast<int>(achievement.category)},
            {"goal", achievement.goal},
            {"progress", achievement.progress},
            {"unlocked", achievement.unlocked},
            {"isCounter", achievement.isCounter},
        });
    }
    return dusk_copy_json(items.dump(), buf, cap);
}

extern "C" bool dusk_achievement_clear(const char* key) {
    if (key == nullptr) {
        return false;
    }
    dusk::AchievementSystem::get().clearOne(key);
    return true;
}

extern "C" void dusk_achievements_clear() {
    dusk::AchievementSystem::get().clearAll();
}

extern "C" bool dusk_reset_game() {
    if (fpcM_SearchByName(fpcNm_LOGO_SCENE_e) != nullptr) {
        return false;
    }
    if (dusk::gamemode::getGameModeManager().getRegisteredGameModes().size() > 1) {
        dusk::ui::prelaunch_state().returnToPrelaunchOnReset = true;
    }
    JUTGamePad::C3ButtonReset::sResetSwitchPushing = true;
    return true;
}

extern "C" void dusk_reset_to_prelaunch() {
    dusk::ui::prelaunch_state().returnToPrelaunchOnReset = true;
    JUTGamePad::C3ButtonReset::sResetSwitchPushing = true;
}

extern "C" void dusk_quit_game() {
    dusk::IsRunning = false;
}

extern "C" bool dusk_reset_run() {
    dusk::speedrun::g_speedrunInfo.reset();
    dusk::speedrun::resetForSpeedrunMode();
    JUTGamePad::C3ButtonReset::sResetSwitchPushing = true;
    return true;
}

extern "C" bool dusk_sentry_available() {
#if BOREALIS_HAS_SENTRY
    return true;
#else
    return false;
#endif
}

extern "C" int32_t dusk_sentry_get() {
#if BOREALIS_HAS_SENTRY
    return borealis::sentry::get_consent() == borealis::sentry::Consent::Given ? 1 : 0;
#else
    return -1;
#endif
}

extern "C" void dusk_sentry_set(bool enabled) {
#if BOREALIS_HAS_SENTRY
    borealis::sentry::set_consent(enabled ? borealis::sentry::Consent::Given
                                          : borealis::sentry::Consent::Declined);
#endif
}

extern "C" void dusk_render_size(uint32_t* w, uint32_t* h) {
    uint32_t width = 0;
    uint32_t height = 0;
    AuroraGetRenderSize(&width, &height);
    if (w != nullptr) {
        *w = width;
    }
    if (h != nullptr) {
        *h = height;
    }
}

}  // namespace

#include <d/actor/d_a_player.h>
#include <d/d_kankyo.h>
#include <d/d_meter2_info.h>

namespace {
bool dusk_has_save_data() {
    return dComIfGs_getSaveData() != nullptr;
}
dSv_player_status_a_c* dusk_player_status() {
    return dusk_has_save_data() ? &dComIfGs_getSaveData()->getPlayer().getPlayerStatusA() : nullptr;
}
dSv_player_status_b_c* dusk_player_status_b() {
    return dusk_has_save_data() ? &dComIfGs_getSaveData()->getPlayer().getPlayerStatusB() : nullptr;
}
dSv_player_return_place_c* dusk_return_place() {
    return dusk_has_save_data() ? &dComIfGs_getSaveData()->getPlayer().getPlayerReturnPlace()
                                : nullptr;
}
dSv_horse_place_c* dusk_horse_place() {
    return dusk_has_save_data() ? &dComIfGs_getSaveData()->getPlayer().getHorsePlace() : nullptr;
}
dSv_player_item_c* dusk_player_item() {
    return dusk_has_save_data() ? &dComIfGs_getSaveData()->getPlayer().getItem() : nullptr;
}
dSv_player_item_record_c* dusk_item_record() {
    return dusk_has_save_data() ? &dComIfGs_getSaveData()->getPlayer().getItemRecord() : nullptr;
}
dSv_player_item_max_c* dusk_item_max() {
    return dusk_has_save_data() ? &dComIfGs_getSaveData()->getPlayer().getItemMax() : nullptr;
}
dSv_fishing_info_c* dusk_fishing_info() {
    return dusk_has_save_data() ? &dComIfGs_getSaveData()->getPlayer().getFishingInfo() : nullptr;
}
dSv_MiniGame_c* dusk_minigame() {
    return dusk_has_save_data() ? &dComIfGs_getSaveData()->getMiniGame() : nullptr;
}
dSv_player_config_c* dusk_player_config() {
    return dusk_has_save_data() ? &dComIfGs_getSaveData()->getPlayer().getConfig() : nullptr;
}
void dusk_set_item_first_bit(u8 item, bool owned) {
    if (owned) {
        dComIfGs_onItemFirstBit(item);
    } else {
        dComIfGs_offItemFirstBit(item);
    }
}
void dusk_set_event_bit(u16 flag, bool enabled) {
    if (enabled) {
        dComIfGs_onEventBit(flag);
    } else {
        dComIfGs_offEventBit(flag);
    }
}
void dusk_set_letter_get_flag(int index, bool received) {
    if (received) {
        if (dComIfGs_isLetterGetFlag(index)) {
            return;
        }
        dComIfGs_onLetterGetFlag(index);
        const u8 slot = dMeter2Info_getRecieveLetterNum() - 1;
        if (slot < 64) {
            dComIfGs_setGetNumber(slot, static_cast<u8>(index + 1));
        }
    } else {
        if (!dComIfGs_isLetterGetFlag(index)) {
            return;
        }
        auto& info = dComIfGs_getSaveData()->getPlayer().getLetterInfo();
        info.mLetterGetFlags[index >> 5] &= ~(1u << (index & 0x1F));
        for (int slot = 0; slot < 64; ++slot) {
            if (dComIfGs_getGetNumber(slot) != index + 1) {
                continue;
            }
            for (int next = slot; next < 63; ++next) {
                dComIfGs_setGetNumber(next, dComIfGs_getGetNumber(next + 1));
            }
            dComIfGs_setGetNumber(63, 0);
            break;
        }
    }
}
void dusk_editor_set_max_life(int max_life) {
    max_life = std::clamp(max_life, 15, 100);
    dComIfGs_setMaxLife(static_cast<u8>(max_life));
    const u16 max_health = (dComIfGs_getMaxLife() / 5) * 4;
    if (dComIfGs_getLife() > max_health) {
        dComIfGs_setLife(max_health);
    }
}
float dusk_daytime_from_clock(int hour, int minute) {
    hour = std::clamp(hour, 0, 23);
    minute = std::clamp(minute, 0, 59);
    return (hour * 15.0f) + (minute / 60.0f * 15.0f);
}
void dusk_set_clock_time(int hour, int minute) {
    if (auto* status_b = dusk_player_status_b()) {
        status_b->setTime(dusk_daytime_from_clock(hour, minute));
    }
}
bool dusk_parse_vec3(const std::string& value, float& x, float& y, float& z) {
    const char* cursor = value.c_str();
    auto skip = [&cursor] {
        while (std::isspace(static_cast<unsigned char>(*cursor))) {
            ++cursor;
        }
    };
    auto parse_float = [&cursor](float& parsed) {
        char* end = nullptr;
        parsed = std::strtof(cursor, &end);
        if (end == cursor) {
            return false;
        }
        cursor = end;
        return true;
    };
    auto comma = [&cursor]() {
        if (*cursor != ',') {
            return true;
        }
        ++cursor;
        return true;
    };
    skip();
    if (!parse_float(x)) return false;
    skip();
    if (*cursor != ',') return false;
    ++cursor;
    skip();
    if (!parse_float(y)) return false;
    skip();
    if (*cursor != ',') return false;
    ++cursor;
    skip();
    if (!parse_float(z)) return false;
    skip();
    (void)comma;
    return *cursor == '\0';
}
}  // namespace

extern "C" uint32_t dusk_editor_snapshot(char* buf, uint32_t cap) {
    nlohmann::json out;
    out["available"] = dusk_has_save_data();
    out["equipItems"] = nlohmann::json::array();
    for (const auto& [id, name] : dusk::ui::editor_equip_items()) {
        out["equipItems"].push_back({{"id", id}, {"name", name}});
    }
    out["allItems"] = nlohmann::json::array();
    for (const auto& [id, name] : dusk::ui::editor_all_items()) {
        out["allItems"].push_back(
            {{"id", id}, {"name", name}, {"owned", dComIfGs_isItemFirstBit(static_cast<u8>(id))}});
    }
    if (!dusk_has_save_data()) {
        return dusk_copy_json(out.dump(), buf, cap);
    }
    auto* status = dusk_player_status();
    auto* status_b = dusk_player_status_b();
    auto* ret = dusk_return_place();
    auto* horse = dusk_horse_place();
    auto* item = dusk_player_item();
    auto* record = dusk_item_record();
    auto* item_max = dusk_item_max();
    auto* mini = dusk_minigame();
    auto* config = dusk_player_config();
    out["playerName"] = std::string(dComIfGs_getPlayerName().buffer);
    out["horseName"] = std::string(dComIfGs_getHorseName().buffer);
    out["maxLife"] = status->getMaxLife();
    out["life"] = status->getLife();
    out["rupees"] = status->getRupee();
    out["rupeeMax"] = status->getRupeeMax();
    out["maxOil"] = status->getMaxOil();
    out["oil"] = status->getOil();
    out["equipX"] = status->mSelectItem[0];
    out["equipY"] = status->mSelectItem[1];
    out["comboX"] = status->mMixItem[0];
    out["comboY"] = status->mMixItem[1];
    out["clothes"] = status->mSelectEquip[0];
    out["sword"] = status->mSelectEquip[1];
    out["shield"] = status->mSelectEquip[2];
    out["scent"] = status->mSelectEquip[3];
    out["wallet"] = status->getWalletSize();
    out["form"] = status->getTransformStatus();
    out["day"] = status_b->getDate();
    out["hour"] = dKy_getdaytime_hour();
    out["minute"] = dKy_getdaytime_minute();
    out["transformLevel"] = std::popcount(static_cast<unsigned>(status_b->mTransformLevelFlag & 0xF));
    out["twilightClear"] = std::popcount(static_cast<unsigned>(status_b->mDarkClearLevelFlag & 0x7));
    out["roomNo"] = static_cast<int>(ret->mRoomNo);
    out["spawnId"] = static_cast<int>(ret->mPlayerStatus);
    out["horsePos"] = fmt::format("{}, {}, {}",
                                  static_cast<float>(horse->mPos.x),
                                  static_cast<float>(horse->mPos.y),
                                  static_cast<float>(horse->mPos.z));
    out["horseAngle"] = static_cast<int>(horse->mAngleY);
    out["horseRoom"] = static_cast<int>(horse->mRoomNo);
    out["horseSpawn"] = static_cast<int>(horse->mSpawnId);
    nlohmann::json slots = nlohmann::json::array();
    for (int slot = 0; slot < 24; ++slot) {
        slots.push_back(item->mItems[slot]);
    }
    out["slots"] = slots;
    out["arrows"] = record->mArrowNum;
    out["pachinko"] = record->mPachinkoNum;
    out["bombBags"] = {record->mBombNum[0], record->mBombNum[1], record->mBombNum[2]};
    out["bottles"] = {record->mBottleNum[0], record->mBottleNum[1], record->mBottleNum[2],
                      record->mBottleNum[3]};
    out["capArrows"] = item_max->mItemMax[0];
    out["capNormalBombs"] = item_max->mItemMax[1];
    out["capWaterBombs"] = item_max->mItemMax[2];
    out["capBomblings"] = item_max->mItemMax[3];
    out["starMs"] = static_cast<int>(std::min<u32>(mini->getHookGameTime(), std::numeric_limits<int>::max()));
    out["raceMs"] = static_cast<int>(std::min<u32>(mini->getRaceGameTime(), std::numeric_limits<int>::max()));
    out["balloonScore"] = static_cast<int>(std::min<u32>(mini->getBalloonScore(), std::numeric_limits<int>::max()));
    out["vibration"] = config->getVibration() != 0;
    out["targetType"] = static_cast<int>(config->getAttentionType());
    out["soundMode"] = static_cast<int>(config->getSound());
    out["poeSouls"] = dComIfGs_getPohSpiritNum();
    static const u8 kSwords[] = {dItemNo_SWORD_e, dItemNo_MASTER_SWORD_e, dItemNo_WOOD_STICK_e,
                                 dItemNo_LIGHT_SWORD_e};
    static const u8 kShields[] = {dItemNo_SHIELD_e, dItemNo_WOOD_SHIELD_e, dItemNo_HYLIA_SHIELD_e};
    static const u8 kSmells[] = {dItemNo_SMELL_CHILDREN_e, dItemNo_SMELL_YELIA_POUCH_e,
                                 dItemNo_SMELL_POH_e, dItemNo_SMELL_FISH_e, dItemNo_SMELL_MEDICINE_e};
    auto item_group = [&out](const char* key, const u8* entries, size_t count) {
        nlohmann::json arr = nlohmann::json::array();
        for (size_t i = 0; i < count; ++i) {
            arr.push_back({{"id", entries[i]},
                           {"name", dusk::ui::editor_item_name(entries[i])},
                           {"owned", dComIfGs_isItemFirstBit(entries[i])}});
        }
        out[key] = arr;
    };
    item_group("swords", kSwords, std::size(kSwords));
    item_group("shields", kShields, std::size(kShields));
    item_group("smells", kSmells, std::size(kSmells));
    out["clothingOwned"] = {
        dComIfGs_isItemFirstBit(dItemNo_WEAR_CASUAL_e),
        dComIfGs_isCollectClothes(KOKIRI_CLOTHES_FLAG),
        dComIfGs_isItemFirstBit(dItemNo_WEAR_ZORA_e),
        dComIfGs_isItemFirstBit(dItemNo_ARMOR_e),
    };
    out["fusedShadows"] = {
        dComIfGs_isCollectCrystal(0), dComIfGs_isCollectCrystal(1), dComIfGs_isCollectCrystal(2),
    };
    out["mirrorShards"] = {
        dComIfGs_isCollectMirror(1), dComIfGs_isCollectMirror(2), dComIfGs_isCollectMirror(3),
    };
    static const u16 kSkills[] = {dSv_event_flag_c::F_0339, dSv_event_flag_c::F_0338,
                                  dSv_event_flag_c::F_0340, dSv_event_flag_c::F_0341,
                                  dSv_event_flag_c::F_0342, dSv_event_flag_c::F_0343,
                                  dSv_event_flag_c::F_0344};
    nlohmann::json skills = nlohmann::json::array();
    for (const auto flag : kSkills) {
        skills.push_back(dComIfGs_isEventBit(flag));
    }
    out["hiddenSkills"] = skills;
    nlohmann::json letters = nlohmann::json::array();
    for (int i = 0; i < 16; ++i) {
        letters.push_back(dComIfGs_isLetterGetFlag(i));
    }
    out["letters"] = letters;
    out["stageLabel"] =
        fmt::format("{}", dusk::ui::stage_label_for_file(std::string(ret->mName), false));
    out["horseStageLabel"] =
        fmt::format("{}", dusk::ui::stage_label_for_file(std::string(horse->mName), false));
    static const struct {
        const char* name;
        u8 male_item;
        u8 female_item;
        u16 male_flag;
        u16 female_flag;
    } kBugSpecies[] = {
        {"Ant", dItemNo_M_ANT_e, dItemNo_F_ANT_e, dSv_event_flag_c::F_0421, dSv_event_flag_c::F_0422},
        {"Dayfly", dItemNo_M_MAYFLY_e, dItemNo_F_MAYFLY_e, dSv_event_flag_c::F_0423, dSv_event_flag_c::F_0424},
        {"Beetle", dItemNo_M_BEETLE_e, dItemNo_F_BEETLE_e, dSv_event_flag_c::F_0401, dSv_event_flag_c::F_0402},
        {"Mantis", dItemNo_M_MANTIS_e, dItemNo_F_MANTIS_e, dSv_event_flag_c::F_0413, dSv_event_flag_c::F_0414},
        {"Stag Beetle", dItemNo_M_STAG_BEETLE_e, dItemNo_F_STAG_BEETLE_e, dSv_event_flag_c::F_0405, dSv_event_flag_c::F_0406},
        {"Pill Bug", dItemNo_M_DANGOMUSHI_e, dItemNo_F_DANGOMUSHI_e, dSv_event_flag_c::F_0411, dSv_event_flag_c::F_0412},
        {"Butterfly", dItemNo_M_BUTTERFLY_e, dItemNo_F_BUTTERFLY_e, dSv_event_flag_c::F_0403, dSv_event_flag_c::F_0404},
        {"Ladybug", dItemNo_M_LADYBUG_e, dItemNo_F_LADYBUG_e, dSv_event_flag_c::F_0415, dSv_event_flag_c::F_0416},
        {"Snail", dItemNo_M_SNAIL_e, dItemNo_F_SNAIL_e, dSv_event_flag_c::F_0417, dSv_event_flag_c::F_0418},
        {"Phasmid", dItemNo_M_NANAFUSHI_e, dItemNo_F_NANAFUSHI_e, dSv_event_flag_c::F_0409, dSv_event_flag_c::F_0410},
        {"Grasshopper", dItemNo_M_GRASSHOPPER_e, dItemNo_F_GRASSHOPPER_e, dSv_event_flag_c::F_0407, dSv_event_flag_c::F_0408},
        {"Dragonfly", dItemNo_M_DRAGONFLY_e, dItemNo_F_DRAGONFLY_e, dSv_event_flag_c::F_0419, dSv_event_flag_c::F_0420},
    };
    nlohmann::json bugs = nlohmann::json::array();
    for (const auto& bug : kBugSpecies) {
        const bool male_owned = dComIfGs_isItemFirstBit(bug.male_item);
        const bool female_owned = dComIfGs_isItemFirstBit(bug.female_item);
        const bool male_given = dComIfGs_isEventBit(bug.male_flag);
        const bool female_given = dComIfGs_isEventBit(bug.female_flag);
        const int owned = (male_owned ? 1 : 0) + (female_owned ? 1 : 0);
        const int given = (male_given ? 1 : 0) + (female_given ? 1 : 0);
        bugs.push_back({
            {"name", bug.name},
            {"label", fmt::format("{} / 2 owned, {} / 2 given", owned, given)},
            {"maleOwned", male_owned},
            {"femaleOwned", female_owned},
            {"maleGiven", male_given},
            {"femaleGiven", female_given},
        });
    }
    out["bugs"] = bugs;
    static const struct {
        const char* name;
        u8 index;
    } kFishSpecies[] = {
        {"Ordon Catfish", 3}, {"Greengill", 5}, {"Reekfish", 4},
        {"Hyrule Bass", 0},   {"Hylian Pike", 2}, {"Hylian Loach", 1},
    };
    nlohmann::json fish = nlohmann::json::array();
    for (const auto& entry : kFishSpecies) {
        const int caught = dComIfGs_getFishNum(entry.index);
        const int biggest = dComIfGs_getFishSize(entry.index);
        fish.push_back({
            {"name", entry.name},
            {"label", fmt::format("{} caught, {} cm", caught, biggest)},
            {"caught", caught},
            {"biggest", biggest},
        });
    }
    out["fish"] = fish;
    return dusk_copy_json(out.dump(), buf, cap);
}

extern "C" bool dusk_editor_set_string(const char* key, const char* value) {
    if (key == nullptr || value == nullptr || !dusk_has_save_data()) {
        return false;
    }
    const std::string name = key;
    if (name == "playerName") {
        dComIfGs_setPlayerName(value);
        return true;
    }
    if (name == "horseName") {
        dComIfGs_setHorseName(value);
        return true;
    }
    if (name == "horsePos") {
        float x = 0.0f, y = 0.0f, z = 0.0f;
        if (!dusk_parse_vec3(value, x, y, z)) {
            return false;
        }
        auto* horse = dusk_horse_place();
        horse->mPos.x = x;
        horse->mPos.y = y;
        horse->mPos.z = z;
        return true;
    }
    return false;
}

extern "C" bool dusk_editor_set_number(const char* key, int64_t value) {
    if (key == nullptr || !dusk_has_save_data()) {
        return false;
    }
    const std::string name = key;
    auto* status = dusk_player_status();
    auto* status_b = dusk_player_status_b();
    auto* ret = dusk_return_place();
    auto* horse = dusk_horse_place();
    auto* record = dusk_item_record();
    auto* item_max = dusk_item_max();
    auto* mini = dusk_minigame();
    auto* config = dusk_player_config();
    auto* fishing = dusk_fishing_info();
    if (name == "maxLife") {
        status->setMaxLife(static_cast<u16>(value));
    } else if (name == "life") {
        status->setLife(static_cast<u16>(value));
    } else if (name == "rupees") {
        status->setRupee(static_cast<u16>(value));
    } else if (name == "maxOil") {
        status->setMaxOil(static_cast<u16>(value));
    } else if (name == "oil") {
        status->setOil(static_cast<u16>(value));
    } else if (name == "equipX") {
        status->mSelectItem[0] = static_cast<u8>(value);
    } else if (name == "equipY") {
        status->mSelectItem[1] = static_cast<u8>(value);
    } else if (name == "comboX") {
        status->mMixItem[0] = static_cast<u8>(value);
    } else if (name == "comboY") {
        status->mMixItem[1] = static_cast<u8>(value);
    } else if (name == "clothes") {
        dMeter2Info_setCloth(static_cast<u8>(value), false);
        daPy_getPlayerActorClass()->setClothesChange(0);
    } else if (name == "sword") {
        status->mSelectEquip[1] = static_cast<u8>(value);
    } else if (name == "shield") {
        status->mSelectEquip[2] = static_cast<u8>(value);
    } else if (name == "scent") {
        status->mSelectEquip[3] = static_cast<u8>(value);
    } else if (name == "wallet") {
        status->setWalletSize(static_cast<u8>(value));
    } else if (name == "form") {
        status->setTransformStatus(static_cast<u8>(value));
    } else if (name == "day") {
        status_b->setDate(static_cast<u16>(value));
    } else if (name == "hour") {
        dusk_set_clock_time(static_cast<int>(value), dKy_getdaytime_minute());
    } else if (name == "minute") {
        dusk_set_clock_time(dKy_getdaytime_hour(), static_cast<int>(value));
    } else if (name == "transformLevel") {
        status_b->mTransformLevelFlag = static_cast<u8>((1u << value) - 1u);
    } else if (name == "twilightClear") {
        status_b->mDarkClearLevelFlag = static_cast<u8>((1u << value) - 1u);
    } else if (name == "roomNo") {
        ret->mRoomNo = static_cast<s8>(value);
    } else if (name == "spawnId") {
        ret->mPlayerStatus = static_cast<u8>(value);
    } else if (name == "horseAngle") {
        horse->mAngleY = static_cast<s16>(value);
    } else if (name == "horseRoom") {
        horse->mRoomNo = static_cast<s8>(value);
    } else if (name == "horseSpawn") {
        horse->mSpawnId = static_cast<u8>(value);
    } else if (name == "arrows") {
        record->mArrowNum = static_cast<u8>(value);
    } else if (name == "pachinko") {
        record->mPachinkoNum = static_cast<u8>(value);
    } else if (name == "capArrows") {
        item_max->mItemMax[0] = static_cast<u8>(value);
    } else if (name == "capNormalBombs") {
        item_max->mItemMax[1] = static_cast<u8>(value);
    } else if (name == "capWaterBombs") {
        item_max->mItemMax[2] = static_cast<u8>(value);
    } else if (name == "capBomblings") {
        item_max->mItemMax[3] = static_cast<u8>(value);
    } else if (name == "starMs") {
        mini->setHookGameTime(static_cast<u32>(std::max<int64_t>(value, 0)));
    } else if (name == "raceMs") {
        mini->setRaceGameTime(static_cast<u32>(std::max<int64_t>(value, 0)));
    } else if (name == "balloonScore") {
        mini->setBalloonScore(static_cast<u32>(std::max<int64_t>(value, 0)));
    } else if (name == "targetType") {
        config->setAttentionType(static_cast<u8>(value));
    } else if (name == "soundMode") {
        config->setSound(static_cast<u8>(value));
    } else if (name == "poeSouls") {
        dComIfGs_setPohSpiritNum(static_cast<u8>(std::clamp<int64_t>(value, 0, 60)));
    } else if (name == "maxLifeHearts") {
        dusk_editor_set_max_life(static_cast<int>(value));
    } else if (name == "maxLifePreset3") {
        dComIfGs_setMaxLife(15);
        dComIfGs_setLife(12);
    } else if (name == "maxLifePreset20") {
        dComIfGs_setMaxLife(100);
        dComIfGs_setLife(80);
    } else if (name == "__slotDefaults") {
        static const std::pair<int, u8> kDefaults[] = {
            {0, dItemNo_BOOMERANG_e}, {1, dItemNo_KANTERA_e}, {2, dItemNo_SPINNER_e},
            {3, dItemNo_HVY_BOOTS_e}, {4, dItemNo_BOW_e}, {5, dItemNo_HAWK_EYE_e},
            {6, dItemNo_IRONBALL_e}, {8, dItemNo_COPY_ROD_e}, {9, dItemNo_HOOKSHOT_e},
            {10, dItemNo_W_HOOKSHOT_e}, {11, dItemNo_EMPTY_BOTTLE_e}, {12, dItemNo_EMPTY_BOTTLE_e},
            {13, dItemNo_EMPTY_BOTTLE_e}, {14, dItemNo_EMPTY_BOTTLE_e}, {15, dItemNo_NORMAL_BOMB_e},
            {16, dItemNo_WATER_BOMB_e}, {17, dItemNo_POKE_BOMB_e}, {18, dItemNo_DUNGEON_EXIT_e},
            {20, dItemNo_FISHING_ROD_1_e}, {21, dItemNo_HORSE_FLUTE_e},
            {22, dItemNo_ANCIENT_DOCUMENT_e}, {23, dItemNo_PACHINKO_e},
        };
        for (int slot = 0; slot < 24; ++slot) {
            u8 item = dItemNo_NONE_e;
            for (const auto& [default_slot, default_item] : kDefaults) {
                if (default_slot == slot) {
                    item = default_item;
                    break;
                }
            }
            dComIfGs_setItem(slot, item);
        }
    } else if (name == "__slotClear") {
        for (int slot = 0; slot < 24; ++slot) {
            dComIfGs_setItem(slot, dItemNo_NONE_e);
        }
    } else if (name.rfind("slotDefault", 0) == 0) {
        const int slot = std::atoi(name.c_str() + 11);
        if (slot < 0 || slot >= 24) {
            return false;
        }
        static const std::pair<int, u8> kDefaults[] = {
            {0, dItemNo_BOOMERANG_e}, {1, dItemNo_KANTERA_e}, {2, dItemNo_SPINNER_e},
            {3, dItemNo_HVY_BOOTS_e}, {4, dItemNo_BOW_e}, {5, dItemNo_HAWK_EYE_e},
            {6, dItemNo_IRONBALL_e}, {8, dItemNo_COPY_ROD_e}, {9, dItemNo_HOOKSHOT_e},
            {10, dItemNo_W_HOOKSHOT_e}, {11, dItemNo_EMPTY_BOTTLE_e}, {12, dItemNo_EMPTY_BOTTLE_e},
            {13, dItemNo_EMPTY_BOTTLE_e}, {14, dItemNo_EMPTY_BOTTLE_e}, {15, dItemNo_NORMAL_BOMB_e},
            {16, dItemNo_WATER_BOMB_e}, {17, dItemNo_POKE_BOMB_e}, {18, dItemNo_DUNGEON_EXIT_e},
            {20, dItemNo_FISHING_ROD_1_e}, {21, dItemNo_HORSE_FLUTE_e},
            {22, dItemNo_ANCIENT_DOCUMENT_e}, {23, dItemNo_PACHINKO_e},
        };
        u8 item = dItemNo_NONE_e;
        for (const auto& [default_slot, default_item] : kDefaults) {
            if (default_slot == slot) {
                item = default_item;
                break;
            }
        }
        dComIfGs_setItem(slot, item);
    } else if (name.rfind("slot", 0) == 0) {
        const int slot = std::atoi(name.c_str() + 4);
        if (slot < 0 || slot >= 24) {
            return false;
        }
        dComIfGs_setItem(slot, static_cast<u8>(value));
    } else if (name.rfind("bombBag", 0) == 0) {
        const int bag = std::atoi(name.c_str() + 7);
        if (bag < 0 || bag >= 3) {
            return false;
        }
        record->mBombNum[bag] = static_cast<u8>(value);
    } else if (name.rfind("bottle", 0) == 0) {
        const int bottle = std::atoi(name.c_str() + 6);
        if (bottle < 0 || bottle >= 4) {
            return false;
        }
        record->mBottleNum[bottle] = static_cast<u8>(value);
    } else if (name.rfind("fishCaught", 0) == 0) {
        static const u8 kFishIndex[] = {3, 5, 4, 0, 2, 1};
        const int species = std::atoi(name.c_str() + 10);
        if (species < 0 || species >= 6) {
            return false;
        }
        fishing->mFishCount[kFishIndex[species]] =
            static_cast<u16>(std::clamp<int64_t>(value, 0, 999));
    } else if (name.rfind("fishBiggest", 0) == 0) {
        static const u8 kFishIndex[] = {3, 5, 4, 0, 2, 1};
        const int species = std::atoi(name.c_str() + 11);
        if (species < 0 || species >= 6) {
            return false;
        }
        dComIfGs_setFishSize(kFishIndex[species],
                             static_cast<u8>(std::clamp<int64_t>(value, 0, 255)));
    } else {
        return false;
    }
    return true;
}

extern "C" bool dusk_editor_set_bool(const char* key, bool value) {
    if (key == nullptr || !dusk_has_save_data()) {
        return false;
    }
    if (std::string(key) == "vibration") {
        dusk_player_config()->setVibration(value);
        return true;
    }
    return false;
}

extern "C" bool dusk_editor_toggle_group(const char* group, int32_t index, bool on) {
    if (group == nullptr || !dusk_has_save_data()) {
        return false;
    }
    const std::string name = group;
    static const u8 kSwords[] = {dItemNo_SWORD_e, dItemNo_MASTER_SWORD_e, dItemNo_WOOD_STICK_e,
                                 dItemNo_LIGHT_SWORD_e};
    static const u8 kShields[] = {dItemNo_SHIELD_e, dItemNo_WOOD_SHIELD_e, dItemNo_HYLIA_SHIELD_e};
    static const u16 kSkills[] = {dSv_event_flag_c::F_0339, dSv_event_flag_c::F_0338,
                                  dSv_event_flag_c::F_0340, dSv_event_flag_c::F_0341,
                                  dSv_event_flag_c::F_0342, dSv_event_flag_c::F_0343,
                                  dSv_event_flag_c::F_0344};
    if (name == "swords" && index >= 0 && index < 4) {
        dusk_set_item_first_bit(kSwords[index], on);
    } else if (name == "shields" && index >= 0 && index < 3) {
        dusk_set_item_first_bit(kShields[index], on);
    } else if (name == "clothing" && index >= 0 && index < 4) {
        switch (index) {
        case 0:
            dusk_set_item_first_bit(dItemNo_WEAR_CASUAL_e, on);
            break;
        case 1:
            if (on) {
                dComIfGs_setCollectClothes(KOKIRI_CLOTHES_FLAG);
            } else {
                dComIfGs_offCollectClothes(KOKIRI_CLOTHES_FLAG);
            }
            break;
        case 2:
            dusk_set_item_first_bit(dItemNo_WEAR_ZORA_e, on);
            break;
        default:
            dusk_set_item_first_bit(dItemNo_ARMOR_e, on);
            break;
        }
    } else if (name == "fused" && index >= 0 && index < 3) {
        if (on) {
            dComIfGs_onCollectCrystal(static_cast<u8>(index));
        } else {
            dComIfGs_offCollectCrystal(static_cast<u8>(index));
        }
    } else if (name == "mirrors" && index >= 1 && index <= 3) {
        if (on) {
            dComIfGs_onCollectMirror(static_cast<u8>(index));
        } else {
            dComIfGs_offCollectMirror(static_cast<u8>(index));
        }
    } else if (name == "skills" && index >= 0 && index < 7) {
        dusk_set_event_bit(kSkills[index], on);
    } else if (name == "letters" && index >= 0 && index < 16) {
        dusk_set_letter_get_flag(index, on);
    } else {
        return false;
    }
    return true;
}

extern "C" bool dusk_editor_item_bit(int32_t item_id, bool on) {
    if (!dusk_has_save_data() || item_id < 0 || item_id > 253) {
        return false;
    }
    dusk_set_item_first_bit(static_cast<u8>(item_id), on);
    return true;
}

extern "C" void dusk_editor_items_all(bool owned) {
    if (!dusk_has_save_data()) {
        return;
    }
    for (const auto& [item_id, name] : dusk::ui::editor_all_items()) {
        (void)name;
        dusk_set_item_first_bit(static_cast<u8>(item_id), owned);
    }
}

extern "C" bool dusk_editor_bug_toggle(int32_t species, int32_t field, bool on) {
    if (!dusk_has_save_data() || species < 0 || species >= 12 || field < 0 || field > 3) {
        return false;
    }
    struct BugEntry {
        u8 male_item;
        u8 female_item;
        u16 male_flag;
        u16 female_flag;
    };
    static const BugEntry kBugs[] = {
        {dItemNo_M_ANT_e, dItemNo_F_ANT_e, dSv_event_flag_c::F_0421, dSv_event_flag_c::F_0422},
        {dItemNo_M_MAYFLY_e, dItemNo_F_MAYFLY_e, dSv_event_flag_c::F_0423, dSv_event_flag_c::F_0424},
        {dItemNo_M_BEETLE_e, dItemNo_F_BEETLE_e, dSv_event_flag_c::F_0401, dSv_event_flag_c::F_0402},
        {dItemNo_M_MANTIS_e, dItemNo_F_MANTIS_e, dSv_event_flag_c::F_0413, dSv_event_flag_c::F_0414},
        {dItemNo_M_STAG_BEETLE_e, dItemNo_F_STAG_BEETLE_e, dSv_event_flag_c::F_0405,
         dSv_event_flag_c::F_0406},
        {dItemNo_M_DANGOMUSHI_e, dItemNo_F_DANGOMUSHI_e, dSv_event_flag_c::F_0411,
         dSv_event_flag_c::F_0412},
        {dItemNo_M_BUTTERFLY_e, dItemNo_F_BUTTERFLY_e, dSv_event_flag_c::F_0403,
         dSv_event_flag_c::F_0404},
        {dItemNo_M_LADYBUG_e, dItemNo_F_LADYBUG_e, dSv_event_flag_c::F_0415, dSv_event_flag_c::F_0416},
        {dItemNo_M_SNAIL_e, dItemNo_F_SNAIL_e, dSv_event_flag_c::F_0417, dSv_event_flag_c::F_0418},
        {dItemNo_M_NANAFUSHI_e, dItemNo_F_NANAFUSHI_e, dSv_event_flag_c::F_0409,
         dSv_event_flag_c::F_0410},
        {dItemNo_M_GRASSHOPPER_e, dItemNo_F_GRASSHOPPER_e, dSv_event_flag_c::F_0407,
         dSv_event_flag_c::F_0408},
        {dItemNo_M_DRAGONFLY_e, dItemNo_F_DRAGONFLY_e, dSv_event_flag_c::F_0419,
         dSv_event_flag_c::F_0420},
    };
    const auto& bug = kBugs[species];
    switch (field) {
    case 0:
        dusk_set_item_first_bit(bug.male_item, on);
        break;
    case 1:
        dusk_set_item_first_bit(bug.female_item, on);
        break;
    case 2:
        dusk_set_event_bit(bug.male_flag, on);
        break;
    default:
        dusk_set_event_bit(bug.female_flag, on);
        break;
    }
    return true;
}

void game_entry() {
    const char* backend = std::getenv("DUSK_CORE_BACKEND");
    std::vector<std::string> args{
        "dusklight",
        "--backend", backend != nullptr ? backend : "auto",
        "--cvar", "video.rememberWindowSize=true",
        "--cvar", "video.lastWindowWidth=" + std::to_string(g_width),
        "--cvar", "video.lastWindowHeight=" + std::to_string(g_height),
    };
    if (const char* disc = std::getenv("DUSK_DISC_PATH")) {
        args.push_back("--dvd");
        args.push_back(disc);
    }
    std::vector<char*> argv;
    argv.reserve(args.size());
    for (auto& arg : args) {
        argv.push_back(arg.data());
    }
    game_main(static_cast<int>(argv.size()), argv.data());
    g_gameFinished.store(true, std::memory_order_release);
}

uint16_t map_buttons(uint32_t buttons) {
    uint16_t pad = 0;
    if (buttons & DUSK_BUTTON_A) pad |= PAD_BUTTON_A;
    if (buttons & DUSK_BUTTON_B) pad |= PAD_BUTTON_B;
    if (buttons & DUSK_BUTTON_X) pad |= PAD_BUTTON_X;
    if (buttons & DUSK_BUTTON_Y) pad |= PAD_BUTTON_Y;
    if (buttons & DUSK_BUTTON_START) pad |= PAD_BUTTON_START;
    if (buttons & DUSK_BUTTON_Z) pad |= PAD_TRIGGER_Z;
    if (buttons & DUSK_BUTTON_L) pad |= PAD_TRIGGER_L;
    if (buttons & DUSK_BUTTON_R) pad |= PAD_TRIGGER_R;
    if (buttons & DUSK_BUTTON_DUP) pad |= PAD_BUTTON_UP;
    if (buttons & DUSK_BUTTON_DDOWN) pad |= PAD_BUTTON_DOWN;
    if (buttons & DUSK_BUTTON_DLEFT) pad |= PAD_BUTTON_LEFT;
    if (buttons & DUSK_BUTTON_DRIGHT) pad |= PAD_BUTTON_RIGHT;
    return pad;
}

void inject_key(uint32_t scancode, bool down) {
    SDL_Event event{};
    event.type = down ? SDL_EVENT_KEY_DOWN : SDL_EVENT_KEY_UP;
    event.key.scancode = static_cast<SDL_Scancode>(scancode);
    event.key.key = SDL_GetKeyFromScancode(event.key.scancode, SDL_GetModState(), true);
    event.key.repeat = false;
    SDL_PushEvent(&event);
}

bool g_keysHeld[16] = {};

void inject_keys(const DuskHostInput* input) {
    struct Mapping {
        uint32_t bit;
        uint32_t scancode;
    };
    static const Mapping mappings[] = {
        {DUSK_BUTTON_A, SDL_SCANCODE_SPACE},
        {DUSK_BUTTON_B, SDL_SCANCODE_B},
        {DUSK_BUTTON_X, SDL_SCANCODE_X},
        {DUSK_BUTTON_Y, SDL_SCANCODE_Y},
        {DUSK_BUTTON_START, SDL_SCANCODE_RETURN},
        {DUSK_BUTTON_DUP, SDL_SCANCODE_UP},
        {DUSK_BUTTON_DDOWN, SDL_SCANCODE_DOWN},
        {DUSK_BUTTON_DLEFT, SDL_SCANCODE_LEFT},
        {DUSK_BUTTON_DRIGHT, SDL_SCANCODE_RIGHT},
    };
    for (size_t i = 0; i < sizeof(mappings) / sizeof(mappings[0]); ++i) {
        const bool held = input != nullptr && input->focused != 0 && (input->buttons & mappings[i].bit) != 0;
        if (held != g_keysHeld[i]) {
            g_keysHeld[i] = held;
            inject_key(mappings[i].scancode, held);
        }
    }
}

namespace {
// The game advances the world once per rendered frame, so the host has to keep
// the game's frame rate at the rate the game asks for. Without this the host
// presents as fast as the device allows and the world runs faster than real time.
std::atomic<int64_t> g_nextFrameTicks{0};

int64_t now_ticks() {
    return std::chrono::duration_cast<std::chrono::nanoseconds>(
               std::chrono::steady_clock::now().time_since_epoch())
        .count();
}

void pace_frame() {
    const double fps = dusk::presentation::preferred_frame_rate();
    const double interval = fps > 0.0 ? 1.0 / fps : 0.0;
    const int64_t intervalNs = static_cast<int64_t>(interval * 1e9);
    if (intervalNs <= 0) {
        g_nextFrameTicks.store(0, std::memory_order_relaxed);
        return;
    }

    // Keep the planned wake time as the reference so the work a frame takes
    // does not add to its own period, and so the cadence cannot drift.
    const int64_t planned = g_nextFrameTicks.load(std::memory_order_relaxed);
    const int64_t now = now_ticks();
    const int64_t next = planned == 0 ? now + intervalNs : std::max(now, planned + intervalNs);
    if (now < next) {
        std::this_thread::sleep_for(std::chrono::nanoseconds(next - now));
    }
    g_nextFrameTicks.store(next, std::memory_order_relaxed);
}
}  // namespace

extern "C" {

void dusk_host_touch(uint64_t id, uint32_t phase, float x, float y) {
    SDL_Event event{};
    switch (phase) {
    case 0: event.type = SDL_EVENT_FINGER_DOWN; break;
    case 1: event.type = SDL_EVENT_FINGER_MOTION; break;
    case 2: event.type = SDL_EVENT_FINGER_UP; break;
    default: event.type = SDL_EVENT_FINGER_CANCELED; break;
    }
    event.tfinger.touchID = 0;
    event.tfinger.fingerID = static_cast<SDL_FingerID>(id);
    event.tfinger.x = x;
    event.tfinger.y = y;
    event.tfinger.dx = 0.0f;
    event.tfinger.dy = 0.0f;
    event.tfinger.pressure = 1.0f;
    std::lock_guard<std::mutex> lock(g_touchMutex);
    g_touchQueue.push_back(event);
}

void dusk_drain_host_touches() {
    // Runs on the game's own thread once per frame, which is where the frame
    // rate has to be capped: the game advances the world one tick per frame, so
    // the host's presentation rate is what sets the world's speed.
    pace_frame();

    std::deque<SDL_Event> pending;
    {
        std::lock_guard<std::mutex> lock(g_touchMutex);
        pending.swap(g_touchQueue);
    }
    if (auto* ctx = aurora::rmlui::get_context()) {
        ctx->Update();
    }
    for (auto& event : pending) {
        aurora::rmlui::handle_event(event);
        dusk::ui::handle_event(event);
    }
}

void dusk_host_push_key(uint32_t scancode, uint32_t down) {
    inject_key(scancode, down != 0);
}

void dusk_host_pause(int paused) {
    aurora::window::set_host_paused(paused != 0);
}

#if defined(__ANDROID__)
static void android_vibrate(uint16_t low_freq, uint16_t high_freq, uint16_t duration_ms) {
    JNIEnv* env = static_cast<JNIEnv*>(SDL_GetAndroidJNIEnv());
    jobject activity = static_cast<jobject>(SDL_GetAndroidActivity());
    if (env == nullptr || activity == nullptr) {
        return;
    }
    const float strength = (static_cast<float>(low_freq) * 0.6f + static_cast<float>(high_freq) * 0.4f) / 65535.0f;
    const int amplitude = static_cast<int>(strength * 255.0f + 0.5f);
    SDL_LogInfo(SDL_LOG_CATEGORY_APPLICATION, "DUSK_HAPTICS rumble %u ms amp %d", duration_ms, amplitude);
    env->PushLocalFrame(32);
    jclass contextClass = env->FindClass("android/content/Context");
    jclass activityClass = env->GetObjectClass(activity);
    jobject vibrator = nullptr;
    if (contextClass != nullptr && activityClass != nullptr) {
        jfieldID serviceField = env->GetStaticFieldID(contextClass, "VIBRATOR_SERVICE", "Ljava/lang/String;");
        jmethodID getSystemService =
            env->GetMethodID(contextClass, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;");
        if (serviceField != nullptr && getSystemService != nullptr) {
            jstring service = static_cast<jstring>(env->GetStaticObjectField(contextClass, serviceField));
            if (service != nullptr) {
                vibrator = env->CallObjectMethod(activity, getSystemService, service);
            }
        }
    }
    if (vibrator == nullptr) {
        SDL_LogWarn(SDL_LOG_CATEGORY_APPLICATION, "DUSK_HAPTICS no vibrator service");
        env->PopLocalFrame(nullptr);
        return;
    }
    jclass vibratorClass = env->FindClass("android/os/Vibrator");
    jclass effectClass = env->FindClass("android/os/VibrationEffect");
    if (vibratorClass == nullptr || effectClass == nullptr) {
        env->PopLocalFrame(nullptr);
        return;
    }
    jmethodID cancel = env->GetMethodID(vibratorClass, "cancel", "()V");
    if (duration_ms == 0 || amplitude < 1) {
        SDL_LogInfo(SDL_LOG_CATEGORY_APPLICATION, "DUSK_HAPTICS stop");
        env->CallVoidMethod(vibrator, cancel);
    } else {
        jmethodID createOneShot =
            env->GetStaticMethodID(effectClass, "createOneShot", "(JI)Landroid/os/VibrationEffect;");
        jmethodID vibrate = env->GetMethodID(vibratorClass, "vibrate", "(Landroid/os/VibrationEffect;)V");
        if (createOneShot != nullptr && vibrate != nullptr) {
            jobject effect = env->CallStaticObjectMethod(effectClass, createOneShot, static_cast<jlong>(duration_ms),
                                                        static_cast<jint>(amplitude));
            if (effect != nullptr) {
                env->CallVoidMethod(vibrator, vibrate, effect);
            }
        }
    }
    if (env->ExceptionCheck()) {
        SDL_LogWarn(SDL_LOG_CATEGORY_APPLICATION, "DUSK_HAPTICS vibrate threw");
        env->ExceptionDescribe();
        env->ExceptionClear();
    }
    env->PopLocalFrame(nullptr);
}
#endif

void dusk_host_rumble(uint16_t low_freq, uint16_t high_freq, uint16_t duration_ms) {
#if defined(__ANDROID__)
    android_vibrate(low_freq, high_freq, duration_ms);
#endif
}

extern "C" void dusk_host_gyro(float x, float y, float z) {
    const float data[3] = {x, y, z};
    aurora::device::set_host_sensor_sample(SDL_SENSOR_GYRO, data);
}

extern "C" void dusk_host_accel(float x, float y, float z) {
    const float data[3] = {x, y, z};
    aurora::device::set_host_sensor_sample(SDL_SENSOR_ACCEL, data);
}

extern "C" void dusk_core_audio_fill(float* out, uint32_t frames, uint32_t channels) {
    dusk::audio::FillHostBlock(out, static_cast<int>(channels), static_cast<int>(frames));
}

extern "C" int dusk_core_audio_channels() {
    return dusk::audio::HostChannelCount();
}

extern "C" float dusk_core_preferred_frame_rate() {
    return dusk::presentation::preferred_frame_rate();
}

extern "C" void dusk_core_resize(uint32_t width, uint32_t height) {
    if (width == 0 || height == 0) {
        return;
    }
    g_width = width;
    g_height = height;
    // Aurora sizes its framebuffer from the window, so this is what makes the
    // game follow a window that changed after the core was created.
    aurora::window::set_window_size(width, height);
}

extern "C" void dusk_core_frame_size(uint32_t* width, uint32_t* height) {
    if (width != nullptr) {
        *width = g_frameWidth;
    }
    if (height != nullptr) {
        *height = g_frameHeight;
    }
}

}  // extern "C"


#if defined(__ANDROID__)
#include <dlfcn.h>

static JavaVM* g_jniVm = nullptr;
static jobject g_jniActivity = nullptr;

static bool dusk_attach_env(JNIEnv** env) {
    *env = nullptr;
    if (g_jniVm->GetEnv(reinterpret_cast<void**>(env), JNI_VERSION_1_6) == JNI_OK && *env != nullptr) {
        return false;
    }
    return g_jniVm->AttachCurrentThread(env, nullptr) == JNI_OK && *env != nullptr;
}

extern "C" void dusk_core_set_jni_context(void* vm, void* activity) {
    if (vm == nullptr || activity == nullptr || g_jniVm != nullptr) {
        return;
    }
    g_jniVm = static_cast<JavaVM*>(vm);
    JNIEnv* env = nullptr;
    bool attached = dusk_attach_env(&env);
    if (env == nullptr) {
        g_jniVm = nullptr;
        return;
    }
    g_jniActivity = env->NewGlobalRef(static_cast<jobject>(activity));
    if (g_jniActivity == nullptr) {
        g_jniVm = nullptr;
    }
    if (attached) {
        g_jniVm->DetachCurrentThread();
    }
}

static void dusk_setup_sdl_jni() {
    if (g_jniVm == nullptr || g_jniActivity == nullptr) {
        return;
    }
    JNIEnv* env = nullptr;
    bool attached = dusk_attach_env(&env);
    if (env == nullptr) {
        return;
    }
    auto clear = [&env] {
        if (env->ExceptionCheck()) {
            env->ExceptionClear();
        }
    };
    jclass activityClass = env->GetObjectClass(g_jniActivity);
    jmethodID getLoader = env->GetMethodID(activityClass, "getClassLoader", "()Ljava/lang/ClassLoader;");
    jobject loader = env->CallObjectMethod(g_jniActivity, getLoader);
    clear();
    jclass loaderClass = env->GetObjectClass(loader);
    jmethodID loadClass = env->GetMethodID(loaderClass, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;");
    auto load = [&env, &loader, loadClass, &clear](const char* name) -> jclass {
        jstring className = env->NewStringUTF(name);
        auto result = env->CallObjectMethod(loader, loadClass, className);
        env->DeleteLocalRef(className);
        clear();
        return static_cast<jclass>(result);
    };
    jclass sdlActivityClass = load("org.libsdl.app.SDLActivity");
    jclass sdlClass = load("org.libsdl.app.SDL");
    if (sdlActivityClass == nullptr || sdlClass == nullptr) {
        if (attached) {
            g_jniVm->DetachCurrentThread();
        }
        return;
    }
    {
        jclass sdlInitClass = load("dev.twilitrealm.duskhost.SdlInit");
        if (sdlInitClass != nullptr) {
            jmethodID setup = env->GetStaticMethodID(sdlInitClass, "setup", "()V");
            clear();
            if (setup != nullptr) {
                env->CallStaticVoidMethod(sdlInitClass, setup);
                clear();
            }
        }
    }
    jmethodID setContext = env->GetStaticMethodID(sdlClass, "setContext", "(Landroid/app/Activity;)V");
    if (setContext != nullptr) {
        env->CallStaticVoidMethod(sdlClass, setContext, g_jniActivity);
        clear();
    }
    using OnLoadFn = jint (*)(JavaVM*, void*);
    using SetupFn = void (*)(JNIEnv*, jclass);
    auto* onLoad = reinterpret_cast<OnLoadFn>(dlsym(RTLD_DEFAULT, "JNI_OnLoad"));
    auto* setup = reinterpret_cast<SetupFn>(dlsym(RTLD_DEFAULT, "Java_org_libsdl_app_SDLActivity_nativeSetupJNI"));
    if (setup != nullptr) {
        JNINativeMethod method{"nativeSetupJNI", "()V", reinterpret_cast<void*>(setup)};
        env->RegisterNatives(sdlActivityClass, &method, 1);
        clear();
    }
    (void)onLoad;
    if (setup != nullptr) {
        setup(env, sdlActivityClass);
        clear();
    }
    for (const char* manager : {"org.libsdl.app.SDLControllerManager", "org.libsdl.app.SDLAudioManager"}) {
        jclass managerClass = load(manager);
        if (managerClass == nullptr) {
            continue;
        }
        std::string symbol = "Java_";
        for (const char* p = manager; *p; ++p) {
            symbol += (*p == '.') ? '_' : *p;
        }
        symbol += "_nativeSetupJNI";
        using ManagerSetupFn = void (*)(JNIEnv*, jclass);
        auto* managerSetup = reinterpret_cast<ManagerSetupFn>(dlsym(RTLD_DEFAULT, symbol.c_str()));
        if (managerSetup != nullptr) {
            managerSetup(env, managerClass);
            clear();
        }
        jmethodID initialize = env->GetStaticMethodID(managerClass, "initialize", "()V");
        clear();
        if (initialize != nullptr) {
            env->CallStaticVoidMethod(managerClass, initialize);
            clear();
        }
    }
    {
        using SetMainReadyFn = void (*)();
        auto* setMainReady = reinterpret_cast<SetMainReadyFn>(dlsym(RTLD_DEFAULT, "SDL_SetMainReady"));
        if (setMainReady != nullptr) {
            setMainReady();
        }
    }
    if (attached) {
        g_jniVm->DetachCurrentThread();
    }
}
#endif

#if defined(__ANDROID__)
extern "C" JNIEXPORT void JNICALL Java_dev_twilitrealm_duskhost_SdlInit_setup(JNIEnv* env, jclass) {
    JavaVM* vm = nullptr;
    if (env->GetJavaVM(&vm) == JNI_OK && vm != nullptr) {
        using OnLoadFn = jint (*)(JavaVM*, void*);
        auto* onLoad = reinterpret_cast<OnLoadFn>(dlsym(RTLD_DEFAULT, "JNI_OnLoad"));
        if (onLoad != nullptr) {
            onLoad(vm, nullptr);
        }
        if (env->ExceptionCheck()) {
            env->ExceptionClear();
        }
    }
}
#endif

extern "C" void dusk_core_init(uint32_t width, uint32_t height) {
    if (g_gameThread.joinable()) {
        return;
    }
#if defined(__ANDROID__)
    dusk_setup_sdl_jni();
#endif
    setenv("DUSK_CORE_HIDDEN", "1", 1);
    setenv("DUSK_HOST_HIDDEN", "1", 1);
    aurora::device::set_host_rumble(&dusk_host_rumble);
    dusk::audio::SetHostAudio(true);
    g_width = width > 0 ? width : 640;
    g_height = height > 0 ? height : 360;
#ifndef DUSK_RECKO_HOST_LINKED
    g_frame.assign(static_cast<size_t>(g_width) * g_height * 4, 0);
#endif
    aurora_set_frame_callback([] {
        dusk_apply_disc_result();
#ifdef DUSK_RECKO_GX
        const auto [width, height] = aurora::vi::configured_fb_size();
        recko_gx_present(width, height);
#endif
#ifdef DUSK_RECKO_HOST_LINKED
        return;
#endif
        uint32_t w = 0;
        uint32_t h = 0;
        static std::vector<uint8_t> pixels(4096 * 2160 * 4);
#if defined(DUSK_RECKO_GX)
        if (recko_gx_readback_rgba8(pixels.data(), static_cast<uint32_t>(pixels.size()), &w, &h) == 0) {
            return;
        }
        std::this_thread::sleep_for(std::chrono::milliseconds(6));
#else
        if (!aurora_read_swapchain_rgba8(pixels.data(), static_cast<uint32_t>(pixels.size()), &w, &h)) {
            return;
        }
#endif
        dump_shot_if_due(w, h, pixels.data());
        std::lock_guard<std::mutex> lock(g_frameMutex);
        g_frame.assign(pixels.begin(), pixels.begin() + static_cast<size_t>(w) * h * 4);
        g_frameWidth = w;
        g_frameHeight = h;
    });
#ifdef DUSK_RECKO_GX
    recko_gx_set_mem1_provider(&recko_mem1_info);
#endif
    g_gameThread = std::thread(game_entry);
}

extern "C" void dusk_core_tick(const DuskHostInput* input, double) {
    if (input == nullptr || !input->focused) {
        aurora::device::set_host_pad(nullptr);
    } else {
        PADStatus pad{};
        pad.button = map_buttons(input->buttons);
        pad.stickX = input->stick_x;
        pad.stickY = input->stick_y;
        pad.substickX = input->cstick_x;
        pad.substickY = input->cstick_y;
        pad.triggerLeft = input->trigger_l;
        pad.triggerRight = input->trigger_r;
        aurora::device::set_host_pad(&pad);
    }
    inject_keys(input);
}

extern "C" void dusk_core_frame(uint8_t* rgba, uint32_t width, uint32_t height) {
    if (rgba == nullptr || width == 0 || height == 0) {
        return;
    }
    std::lock_guard<std::mutex> lock(g_frameMutex);
    if (width < g_frameWidth || height < g_frameHeight) {
        return;
    }
    if (g_frameWidth == 0 || g_frameHeight == 0 || g_frame.size() < static_cast<size_t>(g_frameWidth) * g_frameHeight * 4) {
        return;
    }
    const uint32_t srcStride = g_frameWidth * 4;
    const uint32_t dstStride = width * 4;
    if (g_frameWidth == width && g_frameHeight == height) {
        memcpy(rgba, g_frame.data(), static_cast<size_t>(dstStride) * height);
        return;
    }
    for (uint32_t y = 0; y < height; ++y) {
        const uint32_t sy = y * g_frameHeight / height;
        const uint8_t* srcRow = g_frame.data() + static_cast<size_t>(sy) * srcStride;
        uint8_t* dstRow = rgba + static_cast<size_t>(y) * dstStride;
        for (uint32_t x = 0; x < width; ++x) {
            const uint32_t sx = x * g_frameWidth / width;
            memcpy(dstRow + static_cast<size_t>(x) * 4, srcRow + static_cast<size_t>(sx) * 4, 4);
        }
    }
}

extern "C" void dusk_core_shutdown() {
    if (g_gameThread.joinable()) {
        if (!dusk_core_finished()) {
            dusk::IsRunning = false;
        }
        g_gameThread.join();
    }
}

extern "C" bool dusk_core_finished() {
    return g_gameFinished.load(std::memory_order_acquire);
}

extern "C" void dusk_core_set_sensor_orientation(int natural_quarters, int current_quarters) {
    if (std::getenv("DUSK_SENSOR_LOG") != nullptr) {
        std::fprintf(stderr, "DUSK_SENSOR_LOG jni natural=%d current=%d\n",
                     natural_quarters, current_quarters);
    }
    aurora::device::set_sensor_orientation(natural_quarters, current_quarters);
}

#if defined(__ANDROID__)
extern "C" JNIEXPORT void JNICALL
Java_dev_twilitrealm_duskhost_DuskCoreActivity_duskCoreSetSensorOrientation(
    JNIEnv*, jclass, jint natural, jint current) {
    dusk_core_set_sensor_orientation(natural, current);
}
#endif

#if defined(__ANDROID__)
extern "C" JNIEXPORT void JNICALL
Java_dev_twilitrealm_duskhost_DuskCoreActivity_nativeSetSafeInsets(
    JNIEnv*, jclass, jint left, jint top, jint right, jint bottom) {
    aurora::window::set_host_safe_insets(left, top, right, bottom);
}
#endif

#if defined(__ANDROID__)
extern "C" void Java_org_libsdl_app_SDLActivity_nativePause(JNIEnv*, jclass);
extern "C" void Java_org_libsdl_app_SDLActivity_nativeResume(JNIEnv*, jclass);

extern "C" JNIEXPORT void JNICALL
Java_dev_twilitrealm_duskhost_DuskCoreActivity_nativeSetPaused(
    JNIEnv* env, jclass cls, jint paused) {
    if (paused) {
        Java_org_libsdl_app_SDLActivity_nativePause(env, cls);
    } else {
        Java_org_libsdl_app_SDLActivity_nativeResume(env, cls);
    }
    dusk_host_pause(paused);
}

#endif
