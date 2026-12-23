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