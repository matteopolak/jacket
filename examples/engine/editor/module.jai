// The game engine's editor: a docked UI (Extensions/UI) around a running `Game`.
//
// The editor is a module so its tests (examples/engine/tests/editor_*.jai) and its program
// (main.jai) share one set of files. Everything that edits the scene (selection, undo, play,
// picking, gizmos, reflection over components) works without a window or a GPU; the panes only
// draw those models. `create_editor` builds the panes into a dock, `editor_frame` runs one frame
// of the game and of the viewport, `close_editor` releases it all.
//
// Files, in the order they build on each other:
//   fields        reflection over component types: what the inspector and the settings panes edit
//   commands      the undo/redo stack and the edits it records
//   scene_ops     create, delete, duplicate, reparent, rename, add and remove components
//   play          play, pause, step and stop, with the scene snapshot that stop restores
//   camera        the viewport's camera (fly, orbit, pan, glide), rays and picking
//   gizmo         the transform gizmo: shapes in pixels, hit tests and drags
//   timeline      keyframe curves on any property, scrub and play
//   thumbnails    pictures of meshes, materials and textures, drawn by a preview scene
//   style         icon tints, the icon an entity shows, elided text
//   widgets       slider, number field, drop-down, colour picker and text widgets
//   panes         viewport, hierarchy, inspector, assets, console, profiler, settings, theme, timeline
//   toolbar       play controls, the network popup and the status bar
//   menus         the menu bar, create and entity menus, scene files
//   editor        the `Editor`, its dock layout, detachable panes and the frame loop
//   scripts       the project's scripts: build, reload into the new build, New Script
//   hot           hot reload of the project's scripts and plugins
//   plugins       editor plugins: commands, panes, tools, inspectors and hooks the project's `editor/` files declare
//   plugin_api    what plugins call; palette: the command palette
//   app           `run_editor`: the program, its arguments and the restart after a script build

#import "Basic";
Basic :: #import "Basic";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "String";
#import "File";
#import "Input";
#import "Extensions/UI";
#import "Extensions/Font";
#import "Extensions/Color";
#import "Extensions/WebGPU";
#import "Extensions/Image";
Ease :: #import "Extensions/Ease";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
Engine_Module :: #import,dir "../modules/Engine"; // for names the UI library also uses (Renderer)

Engine_Renderer :: Engine_Module.Renderer;

#load "fields.jai";
#load "commands.jai";
#load "scene_ops.jai";
#load "play.jai";
#load "camera.jai";
#load "gizmo.jai";
#load "timeline.jai";
#load "thumbnails.jai";
#load "style.jai";
#load "inspector_edit.jai";
#load "inspector_drop.jai";
#load "widgets.jai";
#load "inspector_popups.jai";
#load "font_picker.jai";
#load "pane_viewport.jai";
#load "pane_hierarchy.jai";
#load "pane_inspector.jai";
#load "assets_model.jai";
#load "pane_assets.jai";
#load "pane_console.jai";
#load "pane_profiler.jai";
#load "pane_settings.jai";
#load "pane_navigation.jai";
#load "pane_theme.jai";
#load "preferences.jai";
#load "pane_timeline.jai";
#load "toolbar.jai";
#load "menus.jai";
#load "net_panel.jai";
#load "demo_scene.jai";
#load "editor.jai";
#load "scripts.jai";
#load "hot.jai";
#load "pane_scripts.jai";
#load "plugins.jai";
#load "plugin_api.jai";
#load "palette.jai";
#load "app.jai";
