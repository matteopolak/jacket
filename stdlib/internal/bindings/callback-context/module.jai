// Synchronous caller context borrowing; callers must restore on every exit.
#load "declarations.jai";

enter :: binding_callback_context_enter;
leave :: binding_callback_context_leave;
current :: binding_callback_context_current;
