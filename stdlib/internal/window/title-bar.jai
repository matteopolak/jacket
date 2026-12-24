// The shapes a window that draws its own title bar shares with the program: the part of the window a point is, the space
// the system's controls take and the actions of the title bar's buttons. `Extensions/Desktop` names them for desktop
// programs; `Extensions/UI` uses them on every system, so its layout code compiles where no native window backend exists.

WT :: #import "Window_Type";

// What a point of a window is, for dragging and resizing a window that draws its own title bar.
Window_Hit :: enum u8 {
    CLIENT; // the window's own content takes the pointer
    CAPTION; // dragging moves the window and a double click maximizes it
    MINIMIZE; // the program draws these three buttons; they act as clicks on the content
    MAXIMIZE; // on Windows 11 this is what shows the snap layouts
    CLOSE;
    LEFT;
    RIGHT;
    TOP;
    BOTTOM;
    TOP_LEFT;
    TOP_RIGHT;
    BOTTOM_LEFT;
    BOTTOM_RIGHT;
}

// Answers what lies at a point of the window, in the units `Input` reports the mouse in with the origin at the top
// left of the content. Called on the window thread whenever the system asks.
Window_Hit_Proc :: #type (window: WT.Window_Type, x: float, y: float) -> Window_Hit;

// Space a window's own title bar leaves for the system's controls, in points.
//
// - height: the title bar's height.
// - left: width at the left edge taken by the close, minimize and zoom buttons (macOS).
// - right: width at the right edge for the program to draw its minimize, maximize and close buttons (Windows).
Title_Insets :: struct {
    height: float;
    left: float;
    right: float;
}

// The things a title bar's buttons ask of the window.
Window_Action :: enum u8 {
    MINIMIZE;
    TOGGLE_MAXIMIZE; // maximizes, or restores a maximized window (zooms on macOS)
    CLOSE;
}
