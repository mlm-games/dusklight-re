#pragma once

#include <cstdint>

namespace dusk::ui {

struct TouchRect {
    float l = 0.0f;
    float t = 0.0f;
    float w = 0.0f;
    float h = 0.0f;
};

struct TouchSnapshot {
    bool visible = false;
    bool stick_active = false;
    bool stick_cstick = false;
    bool l_active = false;
    bool action_bar_visible = false;
    float stick_cx = 0.0f;
    float stick_cy = 0.0f;
    float knob_cx = 0.0f;
    float knob_cy = 0.0f;
    float stick_radius = 62.0f;
    float knob_radius = 24.0f;
    bool ctrl_visible[16] = {};
    bool ctrl_pressed[16] = {};
    TouchRect ctrl_rect[16]{};
    TouchRect action_bar_rect{};
    bool show_icon[4] = {};
    float oil[4] = {-1.0f, -1.0f, -1.0f, -1.0f};
    char count[2][16] = {};
    uint64_t icon_rev[4] = {};
    float doc_w = 0.0f;
    float doc_h = 0.0f;
};

struct TouchLayoutEntry {
    char id[24] = {};
    float x = 0.0f;
    float y = 0.0f;
    float w = 0.0f;
    float h = 0.0f;
    float scale = 1.0f;
    int32_t anchor = 0;
    int32_t control = -1;
    int32_t has_control = 0;
};

void publish_touch_snapshot(const TouchSnapshot& snapshot) noexcept;
bool copy_touch_snapshot(TouchSnapshot& out) noexcept;

}  // namespace dusk::ui
