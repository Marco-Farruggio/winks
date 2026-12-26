/// This is *incomplete*, on purpose.
/// Technically, it should also include `Midi`, `Topology`, and `DMus`.
/// winks currently focuses on audio (primarily). The other 3 varients
/// may very well be added soon. (Especially `Topology`).
#[derive(Debug)]
pub enum PortClass {
    WavePci,
    WaveCyclic,
    WaveRt,
}