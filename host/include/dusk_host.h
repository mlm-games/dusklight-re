#ifndef DUSK_HOST_H
#define DUSK_HOST_H

#include <stdbool.h>
#include <stdint.h>

#define DUSK_BUTTON_A        (1u << 0)
#define DUSK_BUTTON_B        (1u << 1)
#define DUSK_BUTTON_X        (1u << 2)
#define DUSK_BUTTON_Y        (1u << 3)
#define DUSK_BUTTON_L        (1u << 4)
#define DUSK_BUTTON_R        (1u << 5)
#define DUSK_BUTTON_Z        (1u << 6)
#define DUSK_BUTTON_START    (1u << 7)
#define DUSK_BUTTON_DUP      (1u << 8)
#define DUSK_BUTTON_DDOWN    (1u << 9)
#define DUSK_BUTTON_DLEFT    (1u << 10)
#define DUSK_BUTTON_DRIGHT   (1u << 11)

typedef struct DuskHostInput {
    uint32_t buttons;
    int8_t stick_x;
    int8_t stick_y;
    int8_t cstick_x;
    int8_t cstick_y;
    uint8_t trigger_l;
    uint8_t trigger_r;
    int16_t mouse_dx;
    int16_t mouse_dy;
    uint8_t focused;
    uint8_t reserved[3];
} DuskHostInput;

#ifdef __cplusplus
extern "C" {
#endif

void dusk_core_init(uint32_t width, uint32_t height);
void dusk_core_tick(const DuskHostInput *input, double dt_secs);
void dusk_core_frame(uint8_t *rgba, uint32_t width, uint32_t height);
void dusk_core_shutdown(void);
bool dusk_core_finished(void);
void dusk_core_set_sensor_orientation(int natural_quarters, int current_quarters);
void dusk_host_touch(uint64_t id, uint32_t phase, float x, float y);
void dusk_drain_host_touches(void);
void dusk_host_push_key(uint32_t scancode, uint32_t down);
void dusk_host_pause(int paused);
void dusk_host_rumble(uint16_t low_freq, uint16_t high_freq, uint16_t duration_ms);
/* device-frame motion samples, radians per second and metres per second squared */
void dusk_host_gyro(float x, float y, float z);
void dusk_host_accel(float x, float y, float z);

/* the host owns the output device and pulls rendered audio blocks itself */
void dusk_core_audio_fill(float* out, uint32_t frames, uint32_t channels);
int dusk_core_audio_channels(void);
/* the frame rate the core locks its simulation to; 0 means uncapped */
float dusk_core_preferred_frame_rate(void);
/* makes the game follow a window that changed after the core was created */
void dusk_core_resize(uint32_t width, uint32_t height);
/* the frame size the core actually rendered last */
void dusk_core_frame_size(uint32_t* width, uint32_t* height);

#ifdef __cplusplus
}
#endif

#endif
