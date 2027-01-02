//! Pin data ranges (from `KSPROPERTY_PIN_DATARANGES` and `KSPROPERTY_PIN_CONSTRAINEDDATARANGES`).
//!
//! Currently, only audio data ranges are supported.

use windows::{
    core::{Error, GUID},
    Win32::{
        Foundation::ERROR_INVALID_DATA,
        Media::KernelStreaming::{
            KSMULTIPLE_ITEM,
            KSDATAFORMAT,
            KSDATAFORMAT_TYPE_AUDIO,
            KSDATARANGE_AUDIO,
        },
    },
};

use crate::errors::WinResult;
use crate::size;

/// The general `KSDATAFORMAT` header shared by all data ranges.
/// 
/// For audio, `sample_size` can be ignored (and should be), and
/// instead the values from `AudioDataRange` should be used.
#[derive(Debug, Clone, Copy)]
pub struct FormatHeader {
    pub format_size: u32,
    pub flags:       u32,
    pub sample_size: u32,
    pub major_format: GUID,
    pub sub_format:   GUID,
    pub specifier:    GUID,
}

impl From<KSDATAFORMAT> for FormatHeader {
    fn from(raw: KSDATAFORMAT) -> Self {
        // another classic situation where KSDATAFORMAT is a union of
        // KSDATAFORMAT_0 and an i64 for alignment. KSDATAFORMAT_0 is the
        // real struct
        let inner = unsafe { raw.Anonymous };
        Self {
            format_size:  inner.FormatSize,
            flags:        inner.Flags,
            sample_size:  inner.SampleSize,
            major_format: inner.MajorFormat,
            sub_format:   inner.SubFormat,
            specifier:    inner.Specifier,
        }
    }
}

/// A safe wrapper around `KSDATARANGE_AUDIO`.
#[derive(Debug, Clone, Copy)]
pub struct AudioDataRange {
    pub format: FormatHeader,
    pub max_channels: u32, // [TODO]: NonZeroU32?
    pub min_bits_per_sample: u32,
    pub max_bits_per_sample: u32,
    pub min_sample_rate: u32,
    pub max_sample_rate: u32,
}

impl From<KSDATARANGE_AUDIO> for AudioDataRange {
    fn from(raw: KSDATARANGE_AUDIO) -> Self {
        Self {
            format: FormatHeader::from(raw.DataRange),
            max_channels:        raw.MaximumChannels,
            min_bits_per_sample: raw.MinimumBitsPerSample,
            max_bits_per_sample: raw.MaximumBitsPerSample,
            min_sample_rate:     raw.MinimumSampleFrequency,
            max_sample_rate:     raw.MaximumSampleFrequency,
        }
    }
}

/// Parse a blob of `KSMULTIPLE_ITEM` + aligned `KSDATARANGE[]`s
pub(crate) fn parse_data_ranges(buf: &[u8]) -> WinResult<Vec<AudioDataRange>> {
    if buf.len() < size!(KSMULTIPLE_ITEM) {
        return Err(Error::from(ERROR_INVALID_DATA));
    }

    let multiple = unsafe { buf.as_ptr().cast::<KSMULTIPLE_ITEM>().read_unaligned() };

    let mut offset = size!(KSMULTIPLE_ITEM);
    let mut ranges = Vec::with_capacity(multiple.Count as usize);

    for _ in 0..multiple.Count {
        if offset + size!(KSDATAFORMAT) > buf.len() {
            return Err(Error::from(ERROR_INVALID_DATA));
        }

        let raw = unsafe {
            buf.as_ptr()
                .add(offset)
                .cast::<KSDATAFORMAT>()
                .read_unaligned()
        };

        let inner = unsafe { raw.Anonymous };
        let format_size = inner.FormatSize as usize;

        if format_size < size!(KSDATAFORMAT)
        || format_size < size!(KSDATARANGE_AUDIO)
        || offset + format_size > buf.len()
        || inner.MajorFormat != KSDATAFORMAT_TYPE_AUDIO // [TODO]: Only audio is currently supported
        {
            return Err(Error::from(ERROR_INVALID_DATA));
        }

        let audio = unsafe {
            buf.as_ptr()
                .add(offset)
                .cast::<KSDATARANGE_AUDIO>()
                .read_unaligned()
        };
        ranges.push(AudioDataRange::from(audio));

        // KSDATARANGE entries are 64bit aligned
        // magic numbers
        offset += (format_size + 7) & !7;
    }

    Ok(ranges)
}