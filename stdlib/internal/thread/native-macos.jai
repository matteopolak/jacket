// The Mach semaphores of macOS, from the SDK's generated declarations (mach/semaphore.h, mach/mach_types.h,
// mach/kern_return.h and mach/sync_policy.h).

#scope_file
Types :: #import "internal/bindings/posix/types";
Mach :: #import "internal/bindings/posix/mach_semaphore";
Threads :: #import "internal/bindings/posix/threads";

#scope_export
task_t :: Types.task_t;
semaphore_t :: Types.semaphore_t;
kern_return_t :: Types.kern_return_t;
mach_timespec_t :: Types.mach_timespec_t;

SYNC_POLICY_FIFO :: Mach.SYNC_POLICY_FIFO;
KERN_ABORTED :: Types.KERN_ABORTED;
KERN_OPERATION_TIMED_OUT :: Types.KERN_OPERATION_TIMED_OUT;

semaphore_create :: Mach.semaphore_create;
semaphore_destroy :: Mach.semaphore_destroy;
semaphore_signal :: Threads.semaphore_signal;
semaphore_wait :: Threads.semaphore_wait;
semaphore_timedwait :: Threads.semaphore_timedwait;
