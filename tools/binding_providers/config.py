"""The build profile of the private rpmalloc C SDK."""

# Explicit private C SDK build profile, not reviewed public Jai option defaults.
RPMALLOC_SDK_BUILD_OPTIONS = {
    'RPMALLOC_FIRST_CLASS_HEAPS': 1, 'RPMALLOC_CONFIGURABLE': 1,
    'ENABLE_STATISTICS': 1, 'ENABLE_ASSERTS': 1,
    'ENABLE_VALIDATE_ARGS': 1, 'ENABLE_OVERRIDE': 0,
}
