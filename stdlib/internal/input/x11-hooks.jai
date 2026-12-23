// A seam for libraries that must see every X11 event before `Input` handles it, such as an input method client, which has to
// offer each event to the input method first. `Input.update_window_events` calls the filter for each event it reads. When
// the filter returns true the event is consumed. The filter is set only for the length of one pump.
#scope_module
X11 :: #import "X11";

#scope_export

Filter :: #type (display: *X11.Display, event: *X11.XEvent) -> bool;

filter: Filter;
