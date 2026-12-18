// The root of a hot-reload library of game code that joins the editor: what `hot_build.jai` compiles the project's
// `scripts/` folder with. It is `hot_scripts.jai` plus the editor's modules, so the library adds the same `#add_context`
// members as the editor and lays `#Context` out as the editor does; scripts see only what `hot_scripts.jai` imports.

#load "../modules/Script_Build/hot_scripts.jai";

// jailint: allow(unused_import) only its `#add_context`s matter
Editor_Context :: #import,dir "../editor";
