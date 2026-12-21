// Private Runtime-owned pending bytes, shared canonically with the system log of Android and iOS.
// The sink preserves Runtime's ordinary raw descriptor output; discard performs
// no sink call. No dependency on Basic or the Android facade is introduced.
//
// An Android app has no console, so its output goes to logcat in place of the descriptors. An iOS app keeps
// its descriptors (`simctl launch --console` shows them) and every line also goes to the unified log, which
// `log stream` and Console show.
append :: (s: string, to_standard_error := false) #no_context {
    Lock.acquire();
    defer unlock();
    append_unsynchronized(s, to_standard_error);
}

append_unsynchronized :: (s: string, to_standard_error := false) #no_context {
    if s.count < 0 || (s.count > 0 && !s.data) {
        c_abort();
        return;
    }

    queue := *standard_output;
    fd: s32 = 1;

    if to_standard_error {
        queue = *standard_error;
        fd = 2;
    }

    for byte: s {
        queue.bytes[queue.count] = byte;
        queue.count += 1;
        if byte == 10 || queue.count == queue.bytes.count emit(queue, fd, queue.count);
    }
}

flush :: (force := false) #no_context {
    Lock.acquire();
    defer unlock();
    flush_queue(*standard_output, 1, force);
    flush_queue(*standard_error, 2, force);
}

discard_pending_output :: () #no_context {
    Lock.acquire();
    defer unlock();
    standard_output.count = 0;
    standard_error.count = 0;
}

#scope_file
Lock :: #import "internal/runtime/output-lock";

Queue :: struct {
    bytes: [4096] u8;
    count: s64;
}

standard_output: Queue;
standard_error: Queue;

#import "internal/libc";

unlock :: () #no_context {
    released := Lock.release();
    if !released c_abort();
}

flush_queue :: (queue: *Queue, fd: s32, force: bool) #no_context {
    amount: s64;
    if force amount = queue.count;
    else for byte, index: string.{ queue.count, queue.bytes.data } if byte == 10 amount = index + 1;
    emit(queue, fd, amount);
}

emit :: (queue: *Queue, fd: s32, amount: s64) #no_context {
    #if OS == .ANDROID || OS == .IOS {
        log_lines(queue, fd, amount);
    } else {
        cursor: s64;
        while cursor < amount {
            written := c_write(fd, queue.bytes.data + cursor, cast(u64) (amount - cursor));
            // Text the stream won't take is dropped, as on other targets.
            if written <= 0 break;

            cursor += written;
        }
    }

    remaining := queue.count - amount;
    for index: 0..remaining - 1 queue.bytes[index] = queue.bytes[amount + index];

    queue.count = remaining;
}

#if OS == .ANDROID {
    // An Android app has no console, so standard output goes to the system log as information and standard error as
    // errors, one entry per line, under the tag `jai`.
    log_lines :: (queue: *Queue, fd: s32, amount: s64) #no_context {
        priority: s32 = 4;
        if fd == 2 priority = 6;

        tag: [4] u8 = .[#char "j", #char "a", #char "i", 0];
        line: [4097] u8;
        cursor: s64;

        while cursor < amount {
            end := cursor;
            while end < amount && queue.bytes[end] != 10 end += 1;

            count := end - cursor;

            // An empty line has nothing to show.
            if count > 0 {
                for index: 0..count - 1 line[index] = queue.bytes[cursor + index];
                line[count] = 0;
                c_android_log_write(priority, tag.data, line.data);
            }

            cursor = end + 1;
        }
    }
}

#if OS == .IOS {
    Os_Log :: #import "internal/runtime/os-log";

    standard_output_log: Os_Log.Log;
    standard_error_log: Os_Log.Log;

    // Standard output as default messages and standard error as errors, one entry per line, in the categories
    // `stdout` and `stderr` of the subsystem `jai`.
    log_lines :: (queue: *Queue, fd: s32, amount: s64) #no_context {
        log := *standard_output_log;
        type := Os_Log.Type.DEFAULT;

        if fd == 2 {
            log = *standard_error_log;
            type = .ERROR;
        }

        if !log.handle {
            category: *u8 = "stdout";
            if fd == 2 category = "stderr";
            log.* = Os_Log.open(category);
        }

        cursor: s64;

        while cursor < amount {
            end := cursor;
            while end < amount && queue.bytes[end] != 10 end += 1;

            // An empty line has nothing to show.
            if end > cursor Os_Log.write(log.*, type, queue.bytes.data + cursor, end - cursor);

            cursor = end + 1;
        }
    }
}
