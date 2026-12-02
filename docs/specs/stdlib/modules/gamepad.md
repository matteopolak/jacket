# Gamepad

## Public declaration inventory

- `libevdev :: struct` and `libevdev_uinput :: struct` (opaque handle types, see the type members below)
- Linux foreign bindings (`#foreign evdev_library`): the `libevdev_*` function family from the libevdev library, used by the Linux backend. The binding keeps libevdev's names and signatures, so the libevdev documentation describes their meaning. Groups are device lifecycle and descriptor handling (`libevdev_new`, `libevdev_new_from_fd`, `libevdev_free`, `libevdev_set_fd`, `libevdev_change_fd`, `libevdev_get_fd`, `libevdev_grab`, `libevdev_next_event`, `libevdev_has_event_pending`); device identity and property access (name, phys, uniq, id product/vendor/bustype/version, driver version, properties); event type and code capability checks; absolute-axis range and info; event, slot and repeat values; enabling and disabling of event types and codes; kernel LED and absolute-info updates; clock selection and log priority; event and name lookup helpers; and the `libevdev_uinput_*` virtual device functions.
- `Gamepad :: struct`
- `Gamepad_Code :: enum`

### Linux-specific declarations

- `init_gamepad :: ()`
- `update_gamepad :: ()`

### macOS-specific declarations

- `init_gamepad :: ()`
- `update_gamepad :: ()`

### Windows-specific declarations

- `init_gamepad :: ()`
- `update_gamepad :: ()`

- `gamepad: Gamepad`

## Public type members

#### `libevdev` (empty opaque Linux struct)

```jai
libevdev :: struct {}
```
#### `libevdev_uinput` (empty opaque Linux struct)

```jai
libevdev_uinput :: struct {}
```
#### `Gamepad` (struct)

- `connected: bool`
- `buttons: [] Key_Current_State`
- `left_stick:  Math.Vector2`
- `right_stick: Math.Vector2`
- `left_trigger:  float`
- `right_trigger: float`
- `generate_events: bool`
- `generate_left_stick_events: bool`
- `vendor_id:  u16 = 0xFFFF`
- `product_id: u16 = 0xFFFF`
- `left_stick_threshold    := 0.5`
- `right_stick_threshold   := 0.5`
- `left_trigger_threshold  := 0.3`
- `right_trigger_threshold := 0.3`

#### `Gamepad_Code` (enum)

- `DPAD_UP`
- `DPAD_DOWN`
- `DPAD_LEFT`
- `DPAD_RIGHT`
- `START`
- `BACK`
- `LEFT_SHOULDER`
- `RIGHT_SHOULDER`
- `LEFT_TRIGGER`
- `RIGHT_TRIGGER`
- `FACE_DOWN`
- `FACE_RIGHT`
- `FACE_LEFT`
- `FACE_UP`
- `LEFT_STICK_UP`
- `LEFT_STICK_DOWN`
- `LEFT_STICK_LEFT`
- `LEFT_STICK_RIGHT`
- `RIGHT_STICK_UP`
- `RIGHT_STICK_DOWN`
- `RIGHT_STICK_LEFT`
- `RIGHT_STICK_RIGHT`
- `LEFT_STICK_CLICK`
- `RIGHT_STICK_CLICK`
- `A :: FACE_DOWN`
- `B :: FACE_RIGHT`
- `X :: FACE_LEFT`
- `Y :: FACE_UP`

## Behavioral contract and constraints

The module supports gamepad/HID discovery and input through OS-specific backends, including libevdev on Linux and native device APIs on Apple platforms. Device handles and event data are backend-owned; callers should use the module's close and cleanup operations and treat event availability as asynchronous. Supported controls and error codes depend on the selected backend and connected device.

The public surface is a direct native binding: declared records, constants, and function signatures preserve the represented external ABI; this wrapper does not itself define a different ownership or error model. Native status/error values and handle lifetimes follow the external API. ABI compatibility across external-library versions is not specified unless a version note appears above.


Platform coverage note: exports for PS5 targets are unspecified.
