#include "log_buffer.hpp"

#include <chrono>
#include <mutex>

#include "dusk/logging.h"

namespace dusk::mods::log {
namespace {

struct BufferState {
    std::mutex mutex;
    std::vector<Line> ring;
    size_t head = 0;
    size_t count = 0;
    uint64_t nextSeq = 0;
    std::vector<std::string> modIds;

    uint16_t intern(std::string_view modId) {
        for (size_t i = 0; i < modIds.size(); ++i) {
            if (modIds[i] == modId) {
                return static_cast<uint16_t>(i);
            }
        }
        modIds.emplace_back(modId);
        return static_cast<uint16_t>(modIds.size() - 1);
    }
};
BufferState g_buffer;

}  // namespace

void emit(Source source, const std::string& modId, LogLevel level, const std::string& message) {
    const auto timeMs = std::chrono::duration_cast<std::chrono::milliseconds>(
        std::chrono::system_clock::now().time_since_epoch())
                            .count();

    {
        std::lock_guard lock{g_buffer.mutex};
        if (g_buffer.ring.empty()) {
            g_buffer.ring.resize(k_capacity);
        }
        auto& slot = g_buffer.ring[(g_buffer.head + g_buffer.count) % k_capacity];
        if (g_buffer.count == k_capacity) {
            g_buffer.head = (g_buffer.head + 1) % k_capacity;
        } else {
            ++g_buffer.count;
        }
        slot.seq = g_buffer.nextSeq++;
        slot.timeMs = timeMs;
        slot.level = level;
        slot.modIndex = g_buffer.intern(modId);
        slot.source = source;
        // assign() reuses the slot's capacity once the ring has wrapped
        slot.message.assign(message);
    }

    auto logLevel = borealis::LogLevel::Info;
    switch (level) {
    case LOG_LEVEL_TRACE:
        logLevel = borealis::LogLevel::Trace;
        break;
    case LOG_LEVEL_DEBUG:
        logLevel = borealis::LogLevel::Debug;
        break;
    case LOG_LEVEL_INFO:
        logLevel = borealis::LogLevel::Info;
        break;
    case LOG_LEVEL_WARN:
        logLevel = borealis::LogLevel::Warning;
        break;
    case LOG_LEVEL_ERROR:
        logLevel = borealis::LogLevel::Error;
        break;
    }
    const borealis::Log modLog{modId.c_str()};
    modLog.report(logLevel, "{}", message);
}

Range copy_since(uint64_t sinceSeq, std::vector<Line>& out) {
    std::lock_guard lock{g_buffer.mutex};
    const Range range{
        .firstSeq = g_buffer.nextSeq - g_buffer.count,
        .nextSeq = g_buffer.nextSeq,
    };
    for (uint64_t seq = std::max(sinceSeq, range.firstSeq); seq < range.nextSeq; ++seq) {
        out.push_back(g_buffer.ring[(g_buffer.head + (seq - range.firstSeq)) % k_capacity]);
    }
    return range;
}

std::vector<std::string> ids() {
    std::lock_guard lock{g_buffer.mutex};
    return g_buffer.modIds;
}

void clear() {
    std::lock_guard lock{g_buffer.mutex};
    g_buffer.head = 0;
    g_buffer.count = 0;
}

}  // namespace dusk::mods::log

#include <nlohmann/json.hpp>

namespace dusk::mods::log {
namespace {

uint32_t dusk_copy_json_text_log(const std::string& text, char* buf, uint32_t cap) {
    const auto size = static_cast<uint32_t>(text.size());
    if (buf != nullptr && cap > size) {
        std::memcpy(buf, text.data(), size);
        buf[size] = '\0';
    }
    return size;
}

}  // namespace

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
    return dusk_copy_json_text_log(out.dump(), buf, cap);
}

extern "C" void dusk_logs_clear() {
    dusk::mods::log::clear();
}

}  // namespace dusk::mods::log
