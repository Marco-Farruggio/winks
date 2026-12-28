use std::fmt;

/// The kind of port driver behind a KS filter.
/// 
/// https://learn.microsoft.com/en-gb/windows-hardware/drivers/audio/miniport-interfaces#:~:text=Each%20port%20driver,from%20IMiniport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PortClass {
    /// Legacy cyclic-buffer audio.
    WaveCyclic,
    /// Legacy PCI DMA audio.
    WavePci,
    /// Real-time audio with a mapped buffer.
    WaveRt,
    /// Mixer and routing topology.
    Topology,
    /// MIDI.
    Midi,
    /// DirectMusic synthesis and capture.
    DirectMusic,
}

impl fmt::Display for PortClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::WaveCyclic  => "WaveCyclic",
            Self::WavePci     => "WavePci",
            Self::WaveRt      => "WaveRT",
            Self::Topology    => "Topology",
            Self::Midi        => "MIDI",
            Self::DirectMusic => "DirectMusic",
        };
        f.write_str(name)
    }
}