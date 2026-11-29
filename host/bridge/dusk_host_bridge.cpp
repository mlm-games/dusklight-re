#include "../include/dusk_host.h"

#include <algorithm>
#include <cstdint>
#include <vector>

namespace {
uint32_t g_width = 1;
uint32_t g_height = 1;
uint64_t g_tick = 0;
std::vector<uint8_t> g_frame;
}  // namespace

extern "C" void dusk_core_init(uint32_t width, uint32_t height) {
    g_width = std::max<uint32_t>(1, width);
    g_height = std::max<uint32_t>(1, height);
    g_frame.assign(static_cast<size_t>(g_width) * g_height * 4, 0);
}

extern "C" void dusk_core_tick(const DuskHostInput* input, double) {
    ++g_tick;
    if (input != nullptr && input->focused != 0 && (input->buttons & DUSK_BUTTON_A) != 0) {
        ++g_tick;
    }
}

extern "C" void dusk_core_frame(uint8_t* rgba, uint32_t width, uint32_t height) {
    if (rgba == nullptr || width == 0 || height == 0) {
        return;
    }
    const uint32_t phase = static_cast<uint32_t>(g_tick % 256);
    for (uint32_t y = 0; y < height; ++y) {
        for (uint32_t x = 0; x < width; ++x) {
            const uint8_t cell = static_cast<uint8_t>(((x / 32 + y / 32 + phase / 8) & 1) != 0);
            const size_t i = (static_cast<size_t>(y) * width + x) * 4;
            rgba[i] = cell != 0 ? 24 : 208;
            rgba[i + 1] = cell != 0 ? 30 : 92;
            rgba[i + 2] = cell != 0 ? 42 : 116;
            rgba[i + 3] = 255;
        }
    }
}

extern "C" void dusk_core_shutdown() {
    g_frame.clear();
}
