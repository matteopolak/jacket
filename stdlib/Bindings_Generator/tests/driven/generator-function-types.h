// A callback type and a function whose parameters use Jai's reserved names.
typedef void (*reserved_callback)(void *context, int size);
void takes_reserved(reserved_callback callback, void *context);
// A function type named by a typedef, and taken through a pointer.
typedef void named_callback(int size);
void takes_named(named_callback *callback);
