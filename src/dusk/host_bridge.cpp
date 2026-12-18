// Platform-neutral C shims for the Rust host's C++ interop.
//
// The host used to mirror libc++'s internal layout and mangled symbol names
// directly. These shims keep the ABI knowledge on the C++ side so the same
// Rust code works with libc++ (Android) and libstdc++ (desktop).

#include "dusk/mods/log_buffer.hpp"

#include <cstddef>
#include <cstdint>
#include <new>
#include <string>
#include <vector>

extern "C" {

void dusk_host_string_init(void* storage, const char* data, std::size_t len) {
  new (storage) std::string(data, len);
}

void dusk_host_string_destroy(void* storage) {
  static_cast<std::string*>(storage)->~basic_string();
}

const char* dusk_host_string_data(const void* storage) {
  return static_cast<const std::string*>(storage)->data();
}

std::size_t dusk_host_string_size(const void* storage) {
  return static_cast<const std::string*>(storage)->size();
}

void dusk_host_operator_delete(void* ptr) {
  ::operator delete(ptr);
}

struct DuskHostLogLine {
  uint64_t seq;
  int64_t time_ms;
  int32_t level;
  uint16_t module;
  uint8_t source;
  uint8_t pad;
  const char* message;
  std::size_t message_len;
};

namespace {

thread_local std::vector<dusk::mods::log::Line> g_log_lines;
thread_local std::vector<std::string> g_log_ids;
thread_local std::vector<DuskHostLogLine> g_log_out;

} // namespace

std::size_t dusk_host_log_copy_since(uint64_t since, uint64_t* first, uint64_t* next) {
  g_log_lines.clear();
  const auto range = dusk::mods::log::copy_since(since, g_log_lines);
  if (first != nullptr) {
    *first = range.firstSeq;
  }
  if (next != nullptr) {
    *next = range.nextSeq;
  }
  g_log_out.clear();
  g_log_out.reserve(g_log_lines.size());
  for (const auto& line : g_log_lines) {
    g_log_out.push_back(DuskHostLogLine{
        line.seq,
        line.timeMs,
        static_cast<int32_t>(line.level),
        line.modIndex,
        static_cast<uint8_t>(line.source),
        0,
        line.message.data(),
        line.message.size(),
    });
  }
  return g_log_out.size();
}

const DuskHostLogLine* dusk_host_log_lines() {
  return g_log_out.data();
}

std::size_t dusk_host_log_ids() {
  g_log_ids = dusk::mods::log::ids();
  return g_log_ids.size();
}

const char* dusk_host_log_id(std::size_t index, std::size_t* len) {
  if (index >= g_log_ids.size()) {
    *len = 0;
    return nullptr;
  }
  *len = g_log_ids[index].size();
  return g_log_ids[index].data();
}

void dusk_host_log_clear() {
  dusk::mods::log::clear();
}

} // extern "C"
