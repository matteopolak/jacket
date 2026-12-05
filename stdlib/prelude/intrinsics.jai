// Copies `count` bytes from `source` to `dest`. The ranges may overlap.
// Sources: [@52gearsent-svg/focus, modules/uniform/char_class.jai:21], [@0xab3/webrtc-jai, main.jai:104], [@acoto87/jai-modules, utils/memory.jai:3]
memcpy :: (dest: *void, source: *void, count: s64) #intrinsic; @TakesByteCount

// Sets `count` bytes at `dest` to `value`.
// Sources: [@44434241/editool, modules/fson.jai:222], [@52gearsent-svg/focus, modules/uniform/nfa.jai:47], [@0xab3/webrtc-jai, modules/SRtp.jai:139]
memset :: (dest: *void, value: u8, count: s64) #intrinsic; @TakesByteCount

// Compares `count` bytes of `a` and `b`: negative, 0 or positive as `a` sorts before, equal to or
// after `b`.
// Sources: [@ahmedqarmout2/raylib-jai, examples/core/core_undo_redo.jai:102], [@52gearsent-svg/focus, modules/uniform/match.jai:35], [@acoto87/jai-modules, utils/memory.jai:49]
memcmp :: (a: *void, b: *void, count: s64) -> s16 #intrinsic; @TakesByteCount

// Atomically replaces `pointer.*` with `new` if it equals `old`. Returns whether it did and the
// value that was there.
// Sources: [@creikey/fastcord, src/locks/module.jai:21], [@awayofmusic/awayofmusic, thegame_audio.jai:1025], [@52gearsent-svg/focus, modules/File_Async/thread_pool.jai:195]
compare_and_swap :: (pointer: *$T, old: T, new: T) -> (success: bool, old_value: T) #intrinsic;

// Atomically reads `pointer.*`.
// Sources: [@creikey/fastcord, src/tool_capture/recorder.jai:96], [@qiekn/ootss-cmd, src/platform/windows/console.jai:26], [@jai-toolbox/engine, sound.jai:14]
atomic_load :: (pointer: *$T) -> T #intrinsic;

// Atomically writes `new` to `pointer.*`.
// Sources: [@creikey/fastcord, src/tool_capture/recorder.jai:127], [@qiekn/ootss-cmd, src/platform/windows/console.jai:2], [@jai-toolbox/engine, sound.jai:32]
atomic_store :: (pointer: *$T, new: T) #intrinsic;

// Atomically writes `new` to `pointer.*` and returns the value it replaced.
// Sources: [@creikey/fastcord, src/locks/module.jai:179]
atomic_exchange :: (pointer: *$T, new: T) -> old_value: T #intrinsic;
