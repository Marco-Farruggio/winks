# winks
[![Actions Status](https://github.com/Marco-Farruggio/winks/actions/workflows/ci.yml/badge.svg)](https://github.com/Marco-Farruggio/winks/actions/workflows/ci.yml) [![Crates.io](https://img.shields.io/crates/v/winks.svg)](https://crates.io/crates/winks) [![docs.rs](https://docs.rs/winks/badge.svg)](https://docs.rs/winks/)

A work-in-progress safe-API Rust crate for WDM-KS.

WINKS stands for Windows Kernel-Streaming.

Currently supported:
- Searching for present device interfaces of a certain class.
- Openening those interfaces as `WaveFilterInstance`s.
- Some safe wrappers for common, fixed size filter property queries, such as `filter.npins()`
- Querying those wave filter instances' filter and pin factory properties.
- Openening those wave filter's pins as `PinInstance`s.
- Querying pin properties of those `PinInstance`s.
- Querying filter's pin factory for the default format of a given pin, in various ways.
- Query a filter's pin factory for the name of a given pin.
- Querying the pin's default format, in various ways, and proposing formats to the pin.
- Opening a stream on a pin with a given `WaveFormat`, buffer size, and number of notifications.
- Full access to the ringbuffer of a `LoopingStream`.

- A safe wrapper and field deriver for `WAVEFORMATEX` and `WAVEFORMATEXTENSIBLE`: `WaveFormat`.
- Heuristical analysis of likely driver type (`PortClass::WavePci`, `WaveCyclic`, `WaveRT`).
- Access to the underling raw handle of various types.
- Conversion to the safe types through `from_raw` and such methods.

---

WinKS is designed to be easy to use, and high-level, whilst still allowing the user full raw access and capabilities.
See `examples/sine.rs` for an extremely simple example of enumerating all interfaces, all their factories,
all their pins, and opening a render stream on a pin, playing a sine wave.

---

### Conventions

winks adheres to SemanticVersioning, Homogeneous-vs-Heterogeneous module naming, and does not conform to any formalised stylistic guidelines (e.g. `rustfmt`).
