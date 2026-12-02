# Icon

## Public declaration inventory

- `get_plugin :: () -> *Metaprogram_Plugin`
- `message :: (p: *Metaprogram_Plugin, message: *Message)`
- `shutdown :: (p: *Metaprogram_Plugin)`
- `init :: (p: *Metaprogram_Plugin, options: [] string) -> bool`
- `log_help :: (p: *Metaprogram_Plugin)`
- `HELP_STRING :: #string DONE`

## Behavioral contract and constraints

`get_plugin` allocates a plugin record and fills the public plugin callbacks. `init` accepts `-icon <filename>`; no other option is accepted. A missing value or unknown option logs an error and returns false. Repeated `-icon` options replace the prior stored value, so the last one is used. The filename is kept as a view into the options, so it must remain valid through the post-write message. `shutdown` frees the plugin record. No additional plugin-owned filename copy is allocated.

The `message` callback responds only to a `PHASE` message whose phase is `POST_WRITE_EXECUTABLE`; it builds the executable path from that message's workspace output path and executable name. With no `-icon` option it logs and leaves the executable unchanged. On Windows it sets the executable's icon from the ICO filename, using the default resource ID and preserving existing resources; failure is logged. On other target operating systems it logs that icon setting is unsupported. PNG/JPEG/BMP input is not converted: ICO is the supported input format.

The host is responsible for calling the plugin callbacks and for the option storage lifetime. If an implementation invokes `message` without a usable workspace/output path or executable name, this module defines no fallback path policy. Platform/resource support depends on the selected executable target.
