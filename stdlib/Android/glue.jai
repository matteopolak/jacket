// The procedure types the activity glue's callbacks use.

// Handles a lifecycle command of the activity.
Android_Command_Proc :: #type (app: *Android_App, cmd: s32);

// Handles an input event; returns whether it did.
Android_Input_Proc :: #type (event: *AInputEvent) -> handled: bool;

// Whether the module warns when an asset hides another with the same name.
ANDROID_WARN_ABOUT_SHADOWED_ASSETS :: WARN_ABOUT_SHADOWED_ASSETS;
