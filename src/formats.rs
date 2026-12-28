use windows::{
    core::GUID,
    Win32::{
        Media::{
            KernelStreaming::{
                KSDATAFORMAT_SPECIFIER_WAVEFORMATEX,
                KSDATAFORMAT_SUBTYPE_PCM,
                KSDATAFORMAT_TYPE_AUDIO,
                WAVE_FORMAT_EXTENSIBLE,
                KSDATAFORMAT_SUBTYPE_WAVEFORMATEX,
                KSDATAFORMAT,
                KSDATAFORMAT_0,
            },
            Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
            Audio::{
                WAVEFORMATEX,
                WAVEFORMATEXTENSIBLE,
                WAVEFORMATEXTENSIBLE_0,
            },
        },
    },
};

#[derive(Debug)]
pub enum AudioFormat {
    Extensible(WaveFormatExtensible),
    Ex(WaveFormatEx),
}

impl AudioFormat {
    /// Parse a full `KSDATAFORMAT` blob (header + payload) into the right variant (ex/tensible)
    /// (the only validation this does is that it is the right size to be 'cast'
    /// this could perfectly happily pump out a 0ch 0sample_rate 0bit format)
    pub fn from_ksdataformat_blob(blob: &[u8]) -> Option<Self> {
        let ksd: KSDATAFORMAT = unsafe {
            std::ptr::read_unaligned(
                blob.first_chunk::<{ size_of::<KSDATAFORMAT>() }>()?.as_ptr().cast(),
            )
        };
        let inner = unsafe { ksd.Anonymous };

        if inner.Specifier != KSDATAFORMAT_SPECIFIER_WAVEFORMATEX {
            return None;
        }

        let blob    = blob.get(..inner.FormatSize as usize)?;
        let payload = blob.get(size_of::<KSDATAFORMAT>()..)?;

        let tag = u16::from_le_bytes(*payload.first_chunk::<2>()?);
        if tag == WAVE_FORMAT_EXTENSIBLE as u16 {
            WaveFormatExtensible::from_blob(payload).map(Self::Extensible)
        } else {
            WaveFormatEx::from_blob(payload).map(Self::Ex)
        }
    }

    pub fn to_ksdataformat_blob(&self) -> KsDataFormatBlob {
        let payload_len = match self {
            Self::Ex(_)         => size_of::<WAVEFORMATEX        >(), // 18
            Self::Extensible(_) => size_of::<WAVEFORMATEXTENSIBLE>(), // 40
        };
        let len = size_of::<KSDATAFORMAT>() + payload_len;

        let header = KSDATAFORMAT {
            Anonymous: KSDATAFORMAT_0 {
                FormatSize:  len as u32,
                Flags:       0,
                SampleSize:  self.block_align().into(),
                Reserved:    0,
                MajorFormat: KSDATAFORMAT_TYPE_AUDIO,
                SubFormat:   self.sub_format(),
                Specifier:   KSDATAFORMAT_SPECIFIER_WAVEFORMATEX,
            },
        };

        let mut bytes = [0u8; 104];
        bytes[..64].copy_from_slice(unsafe { as_bytes(&header) });
        match self {
            Self::Ex(f)       => bytes[64..len].copy_from_slice(&f.to_blob()),
            Self::Extensible(f) => bytes[64..len].copy_from_slice(&f.to_blob()),
        }
        KsDataFormatBlob { bytes, len }
    }

    pub fn pcm(
        sample_rate: u32,
        channels: u16,
        container_bits: u16,
        valid_bits: Option<u16>,
        channel_mask: Option<u32>,
    ) -> Self {
        if channels > 2
        || container_bits > 16
        || valid_bits.is_some()
        || channel_mask.is_some() {
            Self::Extensible(WaveFormatExtensible {
                sample_rate,
                channels,
                container_bits,
                valid_bits: valid_bits.unwrap_or(container_bits),
                channel_mask: channel_mask.unwrap_or(0), // means 'no specified' NOT the default FL FR FC SUB etc
                sub_format: KSDATAFORMAT_SUBTYPE_PCM,
            })
        } else {
            Self::Ex(WaveFormatEx {
                sample_rate,
                channels,
                bits: container_bits,
                format_tag: wformat_tag_from_guid(KSDATAFORMAT_SUBTYPE_PCM),
            })
        }
    }

    pub fn f32(sample_rate: u32, channels: u16, channel_mask: Option<u32>) -> Self {
        match channel_mask {
            Some(mask) => {
                Self::Extensible(WaveFormatExtensible {
                    sample_rate,
                    channels,
                    container_bits: 32,
                    valid_bits:     32,
                    channel_mask: mask,
                    sub_format: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
                })
            }
            None => {
                Self::Ex(WaveFormatEx {
                    bits: 32,
                    channels,
                    sample_rate,
                    format_tag: wformat_tag_from_guid(KSDATAFORMAT_SUBTYPE_IEEE_FLOAT),
                })
            }
        }   
    }

    /// Frame align
    pub fn block_align(&self) -> u16 {
        match self {
            Self::Extensible(f) => f.channels * (f.container_bits / 8),
            Self::Ex(f) => f.channels * (f.bits / 8),
        }
    }

    pub fn sample_rate(&self) -> u32 {
        match self {
            Self::Extensible(f) => f.sample_rate,
            Self::Ex(f) => f.sample_rate,
        }
    }

    pub fn channels(&self) -> u16 {
        match self {
            Self::Extensible(f) => f.channels,
            Self::Ex(f) => f.channels,
        }
    }

    pub fn container_bits(&self) -> u16 {
        match self {
            Self::Extensible(f) => f.container_bits,
            Self::Ex(f) => f.bits,
        }
    }

    pub fn sub_format(&self) -> GUID {
        match self {
            Self::Extensible(f) => f.sub_format,
            Self::Ex(f) => define_waveformatex_guid(f.format_tag),
        }
    }

    /// the option is NOT 'specifices'/'default' vs explicit etc.
    /// the option is always whether or not it is Extensible or not
    pub fn channel_mask(&self) -> Option<u32> {
        match self {
            Self::Extensible(f) => Some(f.channel_mask),
            Self::Ex(_) => None,
        }
    }
}

/// A `WAVEFORMATEXTENSIBLE` just without all the fields that can be derived easily.
#[derive(Debug)]
pub struct WaveFormatExtensible {
    pub sample_rate:    u32,
    pub channels:       u16,
    pub container_bits: u16,
    pub valid_bits:     u16,
    pub channel_mask:   u32,
    pub sub_format:    GUID,
}

impl WaveFormatExtensible {
    /// Serialize the WAVEFORMATEXTENSIBLE alone (40 bytes)
    pub fn to_blob(&self) -> [u8; 40] {
        let block_align = self.channels * (self.container_bits / 8);
        let wfx = WAVEFORMATEX {
            wFormatTag:      WAVE_FORMAT_EXTENSIBLE as u16,
            nChannels:       self.channels,
            nSamplesPerSec:  self.sample_rate,
            nAvgBytesPerSec: self.sample_rate.saturating_mul(block_align as u32),
            nBlockAlign:     block_align,
            wBitsPerSample:  self.container_bits,
            cbSize:          22,
        };
        let wfe = WAVEFORMATEXTENSIBLE {
            Format: wfx,
            Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: self.valid_bits },
            dwChannelMask: self.channel_mask,
            SubFormat: self.sub_format,
        };
        let mut out = [0u8; 40];
        out.copy_from_slice(unsafe { as_bytes(&wfe) });
        out
    }

    /// parse a waveformatextensible payload (payload starts at wFormatTag)
    /// needs wFormatTag == 0xFFFe and cbSize >= 22 (proper EXTENSIBLE)
    pub fn from_blob(payload: &[u8]) -> Option<Self> {
        if payload.len() < size_of::<WAVEFORMATEXTENSIBLE>() {
            return None;
        }
        let wfe: WAVEFORMATEXTENSIBLE = unsafe {
            std::ptr::read_unaligned(payload.as_ptr().cast())
        };
        if wfe.Format.wFormatTag != WAVE_FORMAT_EXTENSIBLE as u16 {
            return None;
        }
        if wfe.Format.cbSize < 22 {
            return None;
        }
        Some(Self {
            channels:       wfe.Format.nChannels,
            sample_rate:    wfe.Format.nSamplesPerSec,
            container_bits: wfe.Format.wBitsPerSample,
            valid_bits:     unsafe { wfe.Samples.wValidBitsPerSample },
            channel_mask:   wfe.dwChannelMask,
            sub_format:     wfe.SubFormat,
        })
    }
}

/// WAVEFORMATEX
/// lacks a ch mask
/// lacks valid_bits
#[derive(Debug)]
pub struct WaveFormatEx {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits: u16,
    pub format_tag: u16, // PCM or IEEE float wformat_tag
}

impl WaveFormatEx {
    /// Serialize the WAVEFORMATEX header alone (18 bytes)
    pub fn to_blob(&self) -> [u8; 18] {
        let block_align = self.channels * (self.bits / 8);
        let wfx = WAVEFORMATEX {
            wFormatTag:      self.format_tag,   // PCM = 1, float = 3
            nChannels:       self.channels,
            nSamplesPerSec:  self.sample_rate,
            nAvgBytesPerSec: self.sample_rate.saturating_mul(block_align as u32),
            nBlockAlign:     block_align,
            wBitsPerSample:  self.bits,
            cbSize:          0,
        };
        let mut out = [0u8; 18];
        out.copy_from_slice(unsafe { as_bytes(&wfx) });
        out
    }

    /// Parse a WAVEFORMATEX payload (payload starts at wFormatTag).
    /// refuses an extensible payload (wFormatTag == 0xFFFE).
    pub fn from_blob(payload: &[u8]) -> Option<Self> {
        if payload.len() < size_of::<WAVEFORMATEX>() {
            return None;
        }
        let wfx: WAVEFORMATEX = unsafe {
            std::ptr::read_unaligned(payload.as_ptr().cast())
        };
        let format_tag = wfx.wFormatTag;
        if format_tag == WAVE_FORMAT_EXTENSIBLE as u16 {
            return None;
        }
        Some(Self {
            format_tag,
            channels:    wfx.nChannels,
            sample_rate: wfx.nSamplesPerSec,
            bits:        wfx.wBitsPerSample,
        })
    }
}

/// Windows' has a macro `DEFINE_WAVEFORMATEX_GUID(tag)`
/// which puts the 16-bit tag in `data1` of the fixed template `{00000000-0000-0010-8000-00aa00389b71}`
/// 
/// this uses KSDATAFORMAT_SUBTYPE_WAVEFORMATEX rather than hardcoding that template
fn define_waveformatex_guid(tag: u16) -> GUID {
    let mut g= KSDATAFORMAT_SUBTYPE_WAVEFORMATEX;
    g.data1 = tag as u32;
    g
}

fn wformat_tag_from_guid(guid: GUID) -> u16 {
    guid.data1 as u16 // truncates, only valid 16bits are the lower ones
}

pub(crate) unsafe fn as_bytes<T>(v: &T) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v as *const T as *const u8, size_of::<T>()) }
}

#[repr(C, align(8))]
pub struct KsDataFormatBlob {
    bytes: [u8; 104],
    len: usize,
}

impl KsDataFormatBlob {
    pub fn as_bytes(&self) -> &[u8] { &self.bytes[..self.len] }
    pub fn as_ptr(&self) -> *const u8 { self.bytes.as_ptr() }
}