// The Win32 window styles Window_Creation gives the windows it opens.
Windows :: #import "internal/bindings/windows-api/user";

// A window with a title bar, a border and the usual caption buttons.
NORMAL_STYLE: u32 : Windows.WS_OVERLAPPEDWINDOW;

// A borderless window that covers its monitor.
FULL_SCREEN_STYLE: u32 : Windows.WS_VISIBLE | Windows.WS_POPUP;
