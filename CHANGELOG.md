# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [v0.5.0]

### Added

- `data_ranges` module.
- `WaveFilterInstance::get_pin_dataflow()`.
- `WaveFilterInstance::get_pin_communication()`.
- `PinDataflow` enum.
- `PinCommunication` enum.
- `WaveFilterInstance::get_pin_data_ranges()`.
- `WaveFilterInstance::get_pin_constrained_data_ranges()`.
- `LoopingStream::pin_instance()`.
- Data range enumeration and dataflow/communication helpers to the `sine` example.

### Chagned

- `LoopingStream` no longer takes a reference to a `PinInstance` with an explicit lifetime, it instead owns it.

## [0.4.0] 2026-12-28

### Added

- Common derives and `Display` to `PortClass`.
- All driver types to `PortClass`.
- `pin` module.
- `filter` module.
- `errors` module.
- `WaveFilterInstance::get_pin_physical_conn()`.
- `WaveFilterInstance::propose_pin_format()`.

### Removed

- `types` module

### Changed

- `wavefmt` module renamed to `formats`.
- `WaveFormat` renamed to `AudioFormat`.

## [0.3.1] 2026-12-27

### Fixed
- A wildcard during error handling in `LoopingStream::wait_for_notification()` would cause it to always return `Ok(())` on error.

## [0.3.0] 2026-12-26

### Added
- The ability to create streams (looping only, see `LoopingStream`).
- The `stream` module.
- `Debug` derives on certain things (such as `driver::PortClass`).
- `WaveFormat` is now a high level wrapper (enum) around both `WaveFormatEx` and `WaveFormatExtensible`. Windows' obsolete, deprecated, KS-unsupported `WAVEFORMAT` is (for obvious reasons) purposefully unsupported.
- `WaveFilterInstance::get_pin_name()`.
- `WaveFilterInstance::get_pin_default_format()`.
- `WaveFilterInstance::negotiate_format_wildcard()`.

### Fixed
- `PinInstance::likely_driver_type()` no longer falls back to `PortClass::WavePci` on any errors, instead it now returns a `WinResult<PortClass>`.
- Made `DeviceInterfacePath::from_utf16_lossy()` `unsafe`, as it could cause UB.

### Changed
- The `sine` example enumerates as the last one did, but stops at the first valid render pin it can open, and opens it, playing a continuous sine wave.
- `WaveFilterInstance::open_pin()` now takes `interface_standard`, so that non-looping streams will be supported.
- `PinInstance::from_raw()` is now `unsafe`.

## [0.2.0] 2026-12-23

### Removed
- The `props` module.

### Changed
- Global shift from a function-based approach to OOP.
    - `WaveFilterInstance::get_filter_property()`
    - `WaveFilterInstance::get_pin_factory_property()`

### Added
- The `wavefmt` module.
- The `driver` module.
- Safe wrapper around `HANDLE`s, which also ensures handles of wave filter instances and pin instances are typed seperately.
    - No more manual memory management / unsafe code anywhere for users dealing with `HANDLE`s
- Port opening to `examples/enumeration.rs`.
- QoL safe wrappers around commonly queried fixed-size properties, e.g.: `WaveFilterInstance::npins()`.
- The ability to open pins (see `WaveFilterInstance::open_pin()`).
- Driver Wave family detection (see `PinInstance::likely_driver_type()`).
- `WaveFilterInstance`
- `PinInstance`
- `WaveFormatExtensible`
- `PortClass`

## [0.1.0] 2026-12-21

### Added
- The initial library.