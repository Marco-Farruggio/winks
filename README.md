# winks
A work-in-progress safe-API Rust crate for WDM-KS.

WINKS stands for Windows Kernel-Streaming.

Currently supported:
- Searching for present device interfaces of a certain class.
- Openening those interfaces as `WaveFilterInstance`s.
- Some safe wrappers for common, fixed size filter property queries, such as `filter.npins()`
- Querying those wave filter instances' filter and pin factory properties.
- Openening those wave filter's pins as `PinInstance`s.
- Querying pin properties of those `PinInstance`s.

- A safe wrapper and field deriver for `WAVEFORMATEXTENSIBLE`: `WaveFormatExtensible`.
- Heuristical analysis of likely driver type (`PortClass::WavePci`, `WaveCyclic`, `WaveRT`).
- Access to the underling raw handle of various types.
- Conversion to the safe types through `from_raw` and such methods.

---
WinKS is designed to be easy to use, and high-level, whilst still allowing the user full raw access and capabilities.
See `examples/enumeration.rs` for an extremely simple example of enumerating all interfaces, all their factories,
all their pins, and opening a render pin.