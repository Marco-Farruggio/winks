[v0.3.0] 27/12/2026

- Fixed: Error handling in `LoopingStream::wait_for_notification()`

[v0.3.0] 26/12/2026

- Added: Stream creation capabilities (looping only).
- Added: `stream` module.
- Changed: The `sine` example enumerates as the last one did, but stops at the first valid render pin it can open, and opens it, playing a continuous sine wave.
- Added: `Debug` derives on certain things (such as `driver::PortClass`).
- `WaveFormat` is now a high level wrapper (enum) around both `WaveFormatEx` and `WaveFormatExtensible`. Windows' obsolete, deprecated, KS-unsupported `WAVEFORMAT` is (for obvious reasons) purposefully unsupported.
- Fixed: `PinInstance::likely_driver_type()` no longer falls back to `PortClass::WavePci` on any errors, instead it now returns a `WinResult<PortClass>`.
- Added: `WaveInstance::get_pin_name()`.
- Fixed: Made `DeviceInterfacePath::from_utf16_lossy()` `unsafe`, as it could cause UB.
- Changed: `WaveFilterInstance::open_pin()` now takes `interface_standard`, so that non-looping streams will be supported.
- Added: `WaveFilterInstance::get_pin_default_format()`.
- Added: `WaveFilterInstance::negotiate_format_wildcard()`.
- Changed: `PinInstance::from_raw()` is now `unsafe`.

[v0.2.0] 23/12/2026

- `props` module deleted.
- Safe wrapper around `HANDLE`s, which also ensures handles of wave filter instances and pin instances are typed seperately.
    - No more manual memory management / unsafe code anywhere for users dealing with `HANDLE`s
- Global shift from a function-based approach to OOP.
    - `WaveFilterInstance::get_filter_property()`
    - `WaveFilterInstance::get_pin_factory_property()`
- Added port opening to `examples/enumeration.rs`
- Added safe wrappers around commonly queried fixed-size properties, e.g.: `WaveFilterInstance::npins()`
- Added the ability to open pins (see `WaveFilterInstance::open_pin()`)
- Added driver Wave family detection (see `PinInstance::likely_driver_type()`)
- Added: `WaveFilterInstance`
- Added: `PinInstance`
- Added: `WaveFormatExtensible` (in the new `wavefmt` module)
- Added: `PortClass` (in the new `driver` module)

[v0.1.0] 21/12/2026

- Initial library created