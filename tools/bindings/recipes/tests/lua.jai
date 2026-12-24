// Run by tools/bindings/recipe_tests.py for each tested version of the `lua` recipe.

#import "Basic";
#import "Extensions/Bindings/Lua";

// Adds its integer arguments, then the integer the closure was made with.
sum :: (L: *lua_State) -> s32 #c_call {
    total := lua_tointegerx(L, lua_upvalueindex_1, null);

    for 1..lua_gettop(L) total += luaL_checkinteger(L, xx it);

    lua_pushinteger(L, total);

    return 1;
}

// `lua_upvalueindex(1)`, which is a Jai procedure that a `#c_call` one cannot call.
lua_upvalueindex_1 :: LUA_REGISTRYINDEX - 1;

check :: (L: *lua_State, status: s32) {
    if status == LUA_OK return;

    print("lua: %\n", to_string(lua_tostring(L, -1)));
    assert(false);
}

main :: () {
    print("version %.%.%\n", LUA_VERSION_MAJOR_N, LUA_VERSION_MINOR_N, LUA_VERSION_RELEASE_N);

    L := luaL_newstate();

    assert(L != null);
    defer lua_close(L);

    luaL_openlibs(L);

    // A closure of one upvalue, called from a script.
    lua_pushinteger(L, 100);
    lua_pushcclosure(L, sum, 1);
    lua_setglobal(L, "sum");

    check(L, luaL_loadstring(L, "local t = {} for i = 1, 10 do t[#t + 1] = i * i end return sum(table.unpack(t)), #string.rep('ab', 3)"));
    check(L, lua_pcall(L, 0, 2, 0));
    assert(lua_tointeger(L, -2) == 485);
    assert(lua_tointeger(L, -1) == 6);
    lua_pop(L, 2);

    // Upvalue indices are the macro's.
    assert(lua_upvalueindex(1) == lua_upvalueindex_1);

    // A runtime error is caught with its message.
    assert(luaL_dostring(L, "local x = nil return x.field"));
    assert(lua_isstring(L, -1) == 1);
    lua_settop(L, 0);

    // A table built here, read by a script.
    lua_newtable(L);
    lua_pushstring(L, "jacket");
    lua_setfield(L, -2, "name");
    lua_setglobal(L, "info");
    check(L, luaL_loadstring(L, "return info.name:upper()"));
    check(L, lua_pcall(L, 0, 1, 0));
    assert(to_string(lua_tostring(L, -1)) == "JACKET");
    lua_settop(L, 0);

    // A coroutine yields twice and returns.
    co := lua_newthread(L);

    check(L, luaL_loadstring(co, "coroutine.yield(1) coroutine.yield(2) return 3"));

    results: s32;

    for expected: 1..3 {
        status := lua_resume(co, L, 0, *results);

        assert(status == ifx expected < 3 then LUA_YIELD else LUA_OK);
        assert(results == 1 && lua_tointeger(co, -1) == expected);
        lua_settop(co, 0);
    }

    // The collector runs and reports the memory in use.
    assert(lua_gc(L, LUA_GCCOLLECT) == 0);
    assert(lua_gc(L, LUA_GCCOUNT) > 0);

    print("ok\n");
}
