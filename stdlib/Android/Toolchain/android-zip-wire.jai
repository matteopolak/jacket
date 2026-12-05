// Returns `x` mebibytes in bytes.
// Sources: [@jblow-stream-2025-03-30-fighting-microsoft-so-i-can-tell, 0:25:04]
Megabytes :: (x: int) -> int #expand {
    return x * 1048576;
}

#scope_module
#import "Basic";
