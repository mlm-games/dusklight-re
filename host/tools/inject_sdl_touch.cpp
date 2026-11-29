#include <SDL3/SDL.h>
#include <SDL3/SDL_events.h>
#include <SDL3/SDL_keyboard.h>
#include <SDL3/SDL_gamepad.h>

#include <fcntl.h>
#include <unistd.h>

#include <cerrno>
#include <cstdio>
#include <cstring>
#include <cstdlib>
#include <cstring>
#include <thread>
#include <atomic>

namespace {

void inject(const char* path) {
  int fd = ::open(path, O_RDWR);
  FILE* fifo = fd >= 0 ? fdopen(fd, "r+") : nullptr;
  FILE* debug = std::fopen("/tmp/opencode/inject-debug.log", "a");
  if (debug != nullptr) {
    std::fprintf(debug, "open fd=%d fifo=%p\n", fd, (void*)fifo);
    std::fclose(debug);
  }
  if (fifo == nullptr) {
    return;
  }
  char line[256];
  while (std::fgets(line, sizeof(line), fifo) != nullptr) {
    char kind = 0;
    unsigned long long finger = 0;
    float x = 0.0f;
    float y = 0.0f;
    char button[32] = {};
    int down = 0;
    char axis[32] = {};
    float value = 0.0f;
    if (std::sscanf(line, " axis %31s %f", axis, &value) == 2) {
      SDL_GamepadAxis code = SDL_GAMEPAD_AXIS_INVALID;
      if (std::strcmp(axis, "leftx") == 0) code = SDL_GAMEPAD_AXIS_LEFTX;
      else if (std::strcmp(axis, "lefty") == 0) code = SDL_GAMEPAD_AXIS_LEFTY;
      SDL_Event pad{};
      pad.type = SDL_EVENT_GAMEPAD_AXIS_MOTION;
      pad.gaxis.which = 0;
      pad.gaxis.axis = code;
      pad.gaxis.value = static_cast<Sint16>(value * 32767.0f);
      SDL_PushEvent(&pad);
      continue;
    }
    if (std::sscanf(line, " pad %31s %d", button, &down) == 2) {
      SDL_GamepadButton code = SDL_GAMEPAD_BUTTON_INVALID;
      if (std::strcmp(button, "dpdown") == 0) code = SDL_GAMEPAD_BUTTON_DPAD_DOWN;
      else if (std::strcmp(button, "dpup") == 0) code = SDL_GAMEPAD_BUTTON_DPAD_UP;
      else if (std::strcmp(button, "south") == 0) code = SDL_GAMEPAD_BUTTON_SOUTH;
      else if (std::strcmp(button, "east") == 0) code = SDL_GAMEPAD_BUTTON_EAST;
      else if (std::strcmp(button, "select") == 0) code = SDL_GAMEPAD_BUTTON_BACK;
      else if (std::strcmp(button, "rightshoulder") == 0) code = SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER;
      else if (std::strcmp(button, "start") == 0) code = SDL_GAMEPAD_BUTTON_START;
      SDL_Event pad{};
      pad.type = down ? SDL_EVENT_GAMEPAD_BUTTON_DOWN : SDL_EVENT_GAMEPAD_BUTTON_UP;
      pad.gbutton.which = 0;
      pad.gbutton.button = code;
      SDL_PushEvent(&pad);
      continue;
    }
    if (std::sscanf(line, " %c %llu %f %f", &kind, &finger, &x, &y) != 4) {
      continue;
    }
    SDL_Event event{};
    event.type = kind == 'd' ? SDL_EVENT_FINGER_DOWN
                             : kind == 'u' ? SDL_EVENT_FINGER_UP : SDL_EVENT_FINGER_MOTION;
    event.tfinger.touchID = 1;
    event.tfinger.fingerID = finger;
    event.tfinger.x = x;
    event.tfinger.y = y;
    event.tfinger.pressure = kind == 'u' ? 0.0f : 1.0f;
    SDL_PushEvent(&event);
  }
  std::fclose(fifo);
}

std::atomic<uint32_t> gCoreButtons{0};

uint32_t core_bit_for_scancode(SDL_Scancode code) {
  switch (code) {
  case SDL_SCANCODE_SPACE: return 1u << 0;
  case SDL_SCANCODE_B: return 1u << 1;
  case SDL_SCANCODE_X: return 1u << 2;
  case SDL_SCANCODE_Y: return 1u << 3;
  case SDL_SCANCODE_Q: return 1u << 4;
  case SDL_SCANCODE_E: return 1u << 5;
  case SDL_SCANCODE_Z: return 1u << 6;
  case SDL_SCANCODE_RETURN: return 1u << 7;
  case SDL_SCANCODE_UP: return 1u << 8;
  case SDL_SCANCODE_DOWN: return 1u << 9;
  case SDL_SCANCODE_LEFT: return 1u << 10;
  case SDL_SCANCODE_RIGHT: return 1u << 11;
  default: return 0;
  }
}

uint32_t core_bit_for_gamepad(SDL_GamepadButton button) {
  switch (button) {
  case SDL_GAMEPAD_BUTTON_SOUTH: return 1u << 0;
  case SDL_GAMEPAD_BUTTON_EAST: return 1u << 1;
  case SDL_GAMEPAD_BUTTON_WEST: return 1u << 2;
  case SDL_GAMEPAD_BUTTON_NORTH: return 1u << 3;
  case SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER: return 1u << 6;
  case SDL_GAMEPAD_BUTTON_START: return 1u << 7;
  case SDL_GAMEPAD_BUTTON_DPAD_UP: return 1u << 8;
  case SDL_GAMEPAD_BUTTON_DPAD_DOWN: return 1u << 9;
  case SDL_GAMEPAD_BUTTON_DPAD_LEFT: return 1u << 10;
  case SDL_GAMEPAD_BUTTON_DPAD_RIGHT: return 1u << 11;
  default: return 0;
  }
}

void log_core_state(uint32_t buttons) {
  const char* path = std::getenv("DUSK_CORE_STATE_LOG");
  if (path == nullptr) return;
  FILE* file = std::fopen(path, "a");
  if (file == nullptr) return;
  std::fprintf(file, "buttons=%u stick_x=0 stick_y=0 trigger_l=0 trigger_r=0\n", buttons);
  std::fclose(file);
}

bool SDLCALL watch_core_input(void*, SDL_Event* event) {
  uint32_t bit = 0;
  bool down = false;
  if (event->type == SDL_EVENT_GAMEPAD_BUTTON_DOWN ||
             event->type == SDL_EVENT_GAMEPAD_BUTTON_UP) {
    bit = core_bit_for_gamepad(static_cast<SDL_GamepadButton>(event->gbutton.button));
    down = event->type == SDL_EVENT_GAMEPAD_BUTTON_DOWN;
  } else {
    return true;
  }
  if (bit == 0) return true;
  uint32_t before = gCoreButtons.load();
  uint32_t after = down ? before | bit : before & ~bit;
  if (before == after) return true;
  gCoreButtons.store(after);
  log_core_state(after);
  return true;
}

__attribute__((constructor)) void start_injector() {
  SDL_AddEventWatch(watch_core_input, nullptr);
  const char* path = std::getenv("DUSK_SDL_TOUCH_FIFO");
  if (path != nullptr) {
    std::thread(inject, path).detach();
  }
}

}  // namespace
