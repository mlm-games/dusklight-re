// Platform-neutral C shims for the Rust host's C++ interop.
//
// The host used to mirror libc++'s internal layout and mangled symbol names
// directly. These shims keep the ABI knowledge on the C++ side so the same
// Rust code works with libc++ (Android) and libstdc++ (desktop).

#include "d/d_msg_object.h"
#include "dusk/commands.hpp"
#include "dusk/mod_loader.hpp"

#include <vector>
#include "dusk/mods/log_buffer.hpp"
#include "dusk/mods/svc/save.hpp"
#include "dusk/ui/icon_provider.hpp"

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <new>
#include <optional>
#include <string>
#include <string_view>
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

void dusk_host_mod_request_enable(void* loader, const char* id, std::size_t len) {
  static_cast<dusk::mods::ModLoader*>(loader)->request_enable(std::string_view(id, len));
}

void dusk_host_mod_request_disable(void* loader, const char* id, std::size_t len) {
  static_cast<dusk::mods::ModLoader*>(loader)->request_disable(std::string_view(id, len));
}

void* dusk_host_mod_request_reload(void* loader, const char* id, std::size_t len) {
  return new dusk::mods::ModOperationHandle(
      static_cast<dusk::mods::ModLoader*>(loader)->request_reload(std::string_view(id, len)));
}

void* dusk_host_mod_request_uninstall(void* loader, const char* id, std::size_t len) {
  return new dusk::mods::ModOperationHandle(
      static_cast<dusk::mods::ModLoader*>(loader)->request_uninstall(std::string_view(id, len)));
}

void* dusk_host_mod_request_reactivate(void* loader, const char* id, std::size_t len) {
  return new dusk::mods::ModOperationHandle(
      static_cast<dusk::mods::ModLoader*>(loader)->request_reactivate(std::string_view(id, len)));
}

void* dusk_host_mod_request_install(void* loader, const char* path, std::size_t len) {
  return new dusk::mods::ModOperationHandle(static_cast<dusk::mods::ModLoader*>(loader)->request_install(
      std::filesystem::path(std::string(path, len)), std::nullopt));
}

void dusk_host_shared_release(void* handle) {
  delete static_cast<dusk::mods::ModOperationHandle*>(handle);
}

int32_t dusk_host_mod_operation_state(void* handle) {
  if (handle == nullptr) {
    return -1;
  }
  const auto& operation = *static_cast<dusk::mods::ModOperationHandle*>(handle);
  if (!operation) {
    return -2;
  }
  return static_cast<int32_t>(operation->state);
}

const char* dusk_host_mod_operation_message(void* handle, std::size_t* len) {
  *len = 0;
  if (handle == nullptr) {
    return nullptr;
  }
  const auto& operation = *static_cast<dusk::mods::ModOperationHandle*>(handle);
  if (!operation) {
    return nullptr;
  }
  *len = operation->message.size();
  return operation->message.data();
}

struct DuskHostModInfo {
  const char* id;
  std::size_t id_len;
  const char* name;
  std::size_t name_len;
  const char* version;
  std::size_t version_len;
  const char* author;
  std::size_t author_len;
  const char* description;
  std::size_t description_len;
  const char* failure_reason;
  std::size_t failure_reason_len;
  bool active;
  bool load_failed;
  bool suspended;
  bool enabled;
};

namespace {

thread_local std::vector<dusk::mods::LoadedMod*> g_host_mods;

void set_str(const char** data, std::size_t* len, const std::string& value) {
  *data = value.data();
  *len = value.size();
}

} // namespace

std::size_t dusk_host_mods_count() {
  g_host_mods.clear();
  for (auto& mod : dusk::mods::ModLoader::instance().mods()) {
    g_host_mods.push_back(&mod);
  }
  return g_host_mods.size();
}

void* dusk_host_mod_at(std::size_t index) {
  return index < g_host_mods.size() ? g_host_mods[index] : nullptr;
}

bool dusk_host_mod_info(const void* handle, DuskHostModInfo* out) {
  const auto* mod = static_cast<const dusk::mods::LoadedMod*>(handle);
  if (mod == nullptr || out == nullptr) {
    return false;
  }
  set_str(&out->id, &out->id_len, mod->metadata.id);
  set_str(&out->name, &out->name_len, mod->metadata.name);
  set_str(&out->version, &out->version_len, mod->metadata.version);
  set_str(&out->author, &out->author_len, mod->metadata.author);
  set_str(&out->description, &out->description_len, mod->metadata.description);
  set_str(&out->failure_reason, &out->failure_reason_len, mod->failureReason);
  out->active = mod->active;
  out->load_failed = mod->loadFailed;
  out->suspended = mod->suspendedByProvider;
  out->enabled = mod->is_enabled();
  return true;
}

bool dusk_host_mod_can_uninstall(const void* handle) {
  const auto* mod = static_cast<const dusk::mods::LoadedMod*>(handle);
  return mod != nullptr && dusk::mods::ModLoader::instance().can_uninstall(*mod);
}

bool dusk_host_mods_initialized() {
  return dusk::mods::ModLoader::instance().initialized();
}

uint64_t dusk_host_mods_generation() {
  return dusk::mods::ModLoader::instance().generation();
}

void dusk_host_invalidate_save(const char* name, std::size_t len) {
  dusk::mods::svc::invalidate_save(std::string_view(name, len));
}

void* dusk_host_command_state_new() {
  return new dusk::CommandState();
}

void dusk_host_command_state_free(void* state) {
  delete static_cast<dusk::CommandState*>(state);
}

std::size_t dusk_host_command_history_size(void* state) {
  return static_cast<dusk::CommandState*>(state)->history.size();
}

const char* dusk_host_command_history_at(void* state, std::size_t index, std::size_t* len) {
  const auto& entry = static_cast<dusk::CommandState*>(state)->history[index];
  *len = entry.size();
  return entry.data();
}

namespace {

thread_local std::string g_ui_string;
thread_local std::optional<dusk::ui::IconPixels> g_ui_icon;

const char* store_ui_string(std::string value, std::size_t* len) {
  g_ui_string = std::move(value);
  *len = g_ui_string.size();
  return g_ui_string.data();
}

} // namespace

bool dusk_host_talking() {
  return dMsgObject_isTalkNowCheck();
}

const char* dusk_host_midna_icon_source(std::size_t* len) {
  return store_ui_string(dusk::ui::midna_icon_source(), len);
}

const char* dusk_host_item_icon_source(int32_t control, std::size_t* len) {
  return store_ui_string(dusk::ui::item_icon_source_for_button(static_cast<dusk::ui::Control>(control)), len);
}

const char* dusk_host_item_count_label(int32_t control, std::size_t* len) {
  return store_ui_string(dusk::ui::item_count_label_for_button(static_cast<dusk::ui::Control>(control)), len);
}

bool dusk_host_icon_rgba(
    const char* source,
    std::size_t len,
    const uint8_t** pixels,
    std::size_t* bytes,
    int32_t* width,
    int32_t* height) {
  g_ui_icon = dusk::ui::icon_rgba_for_source(std::string(source, len));
  if (!g_ui_icon) {
    return false;
  }
  *pixels = g_ui_icon->rgba.data();
  *bytes = g_ui_icon->rgba.size();
  *width = g_ui_icon->width;
  *height = g_ui_icon->height;
  return true;
}

void dusk_host_run_command(
    const char* cmd,
    std::size_t len,
    void* state,
    void (*output)(void* ctx, const char* line, std::size_t line_len),
    void* ctx) {
  dusk::runCommand(
      std::string_view(cmd, len),
      *static_cast<dusk::CommandState*>(state),
      dusk::CommandOutput([output, ctx](std::string line) { output(ctx, line.data(), line.size()); }));
}

} // extern "C"
