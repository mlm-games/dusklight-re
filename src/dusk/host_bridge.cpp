// Platform-neutral C shims for the Rust host's C++ interop.
//
// The host used to mirror libc++'s internal layout and mangled symbol names
// directly. These shims keep the ABI knowledge on the C++ side so the same
// Rust code works with libc++ (Android) and libstdc++ (desktop).

#include <cstddef>
#include <new>
#include <string>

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

} // extern "C"
