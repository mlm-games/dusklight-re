#include "global.h"
#include "../include/dusk_host.h"

#include <aurora/aurora.h>
#include <aurora/aurora_readback.h>
#include <aurora/lib/window.hpp>
#include "../../extern/aurora/lib/rmlui.hpp"
#include "../../extern/aurora/lib/device.hpp"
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
PADStatus g_pad{};
std::mutex g_touchMutex;
std::deque<SDL_Event> g_touchQueue;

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
    const int64_t next = planned == 0 ? now + intervalNs : planned + intervalNs;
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
    if (input == nullptr) {
        g_pad = {};
    } else {
        g_pad.button = map_buttons(input->buttons);
        g_pad.stickX = input->stick_x;
        g_pad.stickY = input->stick_y;
        g_pad.substickX = input->cstick_x;
        g_pad.substickY = input->cstick_y;
        g_pad.triggerLeft = input->trigger_l;
        g_pad.triggerRight = input->trigger_r;
        g_pad.err = input->focused != 0 ? 0 : PAD_ERR_NO_CONTROLLER;
    }
    PADSetVirtualStatus(0, &g_pad);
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
