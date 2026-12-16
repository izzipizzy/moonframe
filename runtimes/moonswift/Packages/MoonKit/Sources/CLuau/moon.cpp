#include "moon.h"

#include <chrono>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <mutex>
#include <string>
#include <unordered_map>

#include "Luau/Common.h"
#include "luacode.h"
#include "lualib.h"

LUAU_FASTINT(LuauRecursionLimit)

namespace {

using Clock = std::chrono::steady_clock;

struct Host {
    std::string chunk;
    size_t used = 0;
    size_t memory = 0;
    uint64_t ticks = 0;
    uint64_t budget = 0;
    // Longest one call may take, 0 for no limit, and when this one must end.
    double seconds = 0;
    Clock::time_point deadline;
    // The cap binds only inside moon_call: there a failed allocation is
    // caught, while outside it would throw into Swift.
    bool armed = false;
    moon_log_fn log = nullptr;
    void* context = nullptr;
};

Host* host(lua_State* L) {
    return static_cast<Host*>(lua_callbacks(L)->userdata);
}

void* allocate(void* data, void* block, size_t before, size_t after) {
    auto* state = static_cast<Host*>(data);
    if (after == 0) {
        std::free(block);
        state->used -= before;
        return nullptr;
    }
    if (state->armed && after > before && state->used + (after - before) > state->memory) {
        return nullptr;
    }
    void* grown = std::realloc(block, after);
    if (grown != nullptr) {
        state->used += after - before;
    }
    return grown;
}

void interrupt(lua_State* L, int gc) {
    Host* state = host(L);
    if (gc >= 0 || !state->armed) {
        return;
    }
    // Both stay over until the next moon_call, so a module that catches the
    // error gets no more.
    if (++state->ticks > state->budget) {
        luaL_error(L, "ran out of instructions; is there an endless loop?");
    }
    if (state->seconds > 0 && Clock::now() > state->deadline) {
        state->ticks = state->budget;
        luaL_error(L, "ran out of time; is there an endless loop?");
    }
}

constexpr int kMaxFrames = 64;

// The line of the module's own file running further up the stack: where a
// `ui` call was made or, from inside a component, where the mod used it.
int caller_line(lua_State* L) {
    const std::string& chunk = host(L)->chunk;
    const size_t chunk_len = chunk.size();
    const char* chunk_data = chunk.c_str();
    lua_Debug frame = {};
    // Level 1 is always `element` in `prelude`, so skip straight to the caller.
    int start = (chunk_len == 7 && std::memcmp(chunk_data, "prelude", 7) == 0) ? 1 : 2;
    for (int level = start; level < kMaxFrames && lua_getinfo(L, level, "sl", &frame); ++level) {
        if (frame.source != nullptr && frame.source[0] == '=' && frame.currentline > 0 &&
            std::strcmp(frame.source + 1, chunk_data) == 0) {
            lua_pushinteger(L, frame.currentline);
            return 1;
        }
    }
    return 0;
}

int log_line(lua_State* L) {
    Host* state = host(L);
    std::string line;
    int count = lua_gettop(L);
    for (int index = 1; index <= count; ++index) {
        size_t length = 0;
        const char* text = luaL_tolstring(L, index, &length);
        line.append(index > 1 ? " " : "").append(text, length);
        lua_pop(L, 1);
    }
    if (state->log != nullptr) {
        state->log(line.c_str(), line.size(), state->context);
    }
    return 0;
}

// `string.find` and `string.split` look for plain text without a check of
// the budget, in time that grows with both lengths: past this the two would
// hold up the app for longer than any budget allows.
constexpr double kMaxSearch = 256.0 * 1024 * 1024;

// The library's function is the upvalue.
int bounded_search(lua_State* L) {
    size_t text = 0;
    size_t sought = 0;
    if (lua_type(L, 1) == LUA_TSTRING && lua_type(L, 2) == LUA_TSTRING) {
        lua_tolstring(L, 1, &text);
        lua_tolstring(L, 2, &sought);
    }
    if (static_cast<double>(text) * static_cast<double>(sought) > kMaxSearch) {
        luaL_error(L, "too much text to search");
    }
    int arguments = lua_gettop(L);
    lua_pushvalue(L, lua_upvalueindex(1));
    lua_insert(L, 1);
    lua_call(L, arguments, LUA_MULTRET);
    return lua_gettop(L);
}

void bound_search(lua_State* L, const char* name) {
    lua_getglobal(L, LUA_STRLIBNAME);
    lua_getfield(L, -1, name);
    lua_pushcclosure(L, bounded_search, name, 1);
    lua_setfield(L, -2, name);
    lua_pop(L, 1);
}

int clock_seconds(lua_State* L) {
    lua_pushnumber(L, static_cast<double>(std::time(nullptr)));
    return 1;
}

// Code loading, environments and the collector stay out of a module's reach.
constexpr const char* kRemoved[] = {
    "collectgarbage", "gcinfo", "getfenv", "loadstring", "newproxy", "print", "require", "setfenv",
};

constexpr size_t kMaxCachedChunks = 256;
std::mutex gBytecodeMutex;
std::unordered_map<std::string, std::string> gBytecodeCache;

} // namespace

extern "C" {

lua_State* moon_open(const char* chunk, size_t memory, uint64_t budget, double seconds, moon_log_fn log, void* context) {
    // Luau's default of 1,000 can overflow a device stack. Set this shared
    // limit before any VM can compile, even when several open concurrently.
    static std::once_flag configured;
    std::call_once(configured, [] { FInt::LuauRecursionLimit.value = 200; });
    auto* state = new Host();
    state->chunk = chunk;
    state->memory = memory;
    state->budget = budget;
    state->seconds = seconds;
    state->log = log;
    state->context = context;

    lua_State* L = lua_newstate(allocate, state);
    if (L == nullptr) {
        delete state;
        return nullptr;
    }
    lua_callbacks(L)->userdata = state;
    lua_callbacks(L)->interrupt = interrupt;

    const luaL_Reg libraries[] = {
        {"", luaopen_base},
        {LUA_TABLIBNAME, luaopen_table},
        {LUA_STRLIBNAME, luaopen_string},
        {LUA_MATHLIBNAME, luaopen_math},
        {LUA_BITLIBNAME, luaopen_bit32},
        {LUA_UTF8LIBNAME, luaopen_utf8},
        {LUA_BUFFERLIBNAME, luaopen_buffer},
    };
    for (const luaL_Reg& library : libraries) {
        lua_pushcfunction(L, library.func, nullptr);
        lua_pushstring(L, library.name);
        lua_call(L, 1, 0);
    }
    bound_search(L, "find");
    bound_search(L, "split");
    for (const char* name : kRemoved) {
        lua_pushnil(L);
        lua_setglobal(L, name);
    }
    lua_pushcfunction(L, caller_line, "__caller_line");
    lua_setglobal(L, "__caller_line");
    lua_pushcfunction(L, log_line, "log");
    lua_setglobal(L, "log");
    return L;
}

void moon_close(lua_State* L) {
    Host* state = host(L);
    lua_close(L);
    delete state;
}

int moon_load(lua_State* L, const char* name, const char* source, size_t length) {
    std::string chunk = std::string("=") + name;
    std::string key(source, length);
    {
        std::lock_guard<std::mutex> lock(gBytecodeMutex);
        auto it = gBytecodeCache.find(key);
        if (it != gBytecodeCache.end()) {
            return luau_load(L, chunk.c_str(), it->second.data(), it->second.size(), 0);
        }
    }
    size_t size = 0;
    char* bytecode = luau_compile(source, length, nullptr, &size);
    int status = luau_load(L, chunk.c_str(), bytecode, size, 0);
    if (status == 0 && bytecode != nullptr && size > 0 && bytecode[0] != 0) {
        std::lock_guard<std::mutex> lock(gBytecodeMutex);
        if (gBytecodeCache.size() >= kMaxCachedChunks) {
            gBytecodeCache.clear();
        }
        gBytecodeCache.emplace(std::move(key), std::string(bytecode, size));
    }
    std::free(bytecode);
    return status;
}

int moon_call(lua_State* L, int arguments, int results) {
    Host* state = host(L);
    state->ticks = 0;
    if (state->seconds > 0) {
        state->deadline = Clock::now() + std::chrono::duration_cast<Clock::duration>(std::chrono::duration<double>(state->seconds));
    }
    state->armed = true;
    int status = lua_pcall(L, arguments, results, 0);
    state->armed = false;
    return status;
}

void moon_seal(lua_State* L) {
    luaL_sandbox(L);
}

void moon_own_globals(lua_State* L) {
    luaL_sandboxthread(L);
}

void moon_push_clock(lua_State* L) {
    lua_pushcfunction(L, clock_seconds, "now");
}

size_t moon_memory(lua_State* L) {
    return host(L)->used;
}

} // extern "C"
