use windows::{
    core::GUID,
    Win32::{
        Media::KernelStreaming::{
            KSIDENTIFIER,
            KSIDENTIFIER_0,
            KSIDENTIFIER_0_0,
            KSPROPERTY_TYPE_GET,  // https://learn.microsoft.com/en-gb/windows-hardware/drivers/stream/ksproperty-structure#:~:text=Value,of%20KSPROPERTY_TYPE_SERIALIZERAW.
            IOCTL_KS_PROPERTY,

            // Only used for a heuristical (almost guarenteed) guess at the driver WAVE family type
            KSPROPSETID_RtAudio,
            KSPROPSETID_Connection,
            KSPROPERTY_RTAUDIO_HWLATENCY,
            KSPROPERTY_CONNECTION_ALLOCATORFRAMING,
            KSRTAUDIO_HWLATENCY,
            KSALLOCATOR_FRAMING,
            
        },
        Foundation::{
            HANDLE,
            CloseHandle,
            ERROR_SET_NOT_FOUND,
            ERROR_NOT_FOUND,
            ERROR_NO_MATCH,
        },
        System::IO::DeviceIoControl,
    },
};

use crate::driver::PortClass;
use crate::errors::WinResult;
use crate::size;

use std::{
    ffi::c_void,
    mem::MaybeUninit,
};

pub struct PinInstance {
    handle: HANDLE
}

impl PinInstance {
    /// Takes a proper, initializated, not-dropped, valid HANDLE of a
    /// a pin instance (instantiated through a wave filter instance).
    /// 
    /// SAFETY: Ensure the HANDLE suits the above criteria.
    pub unsafe fn from_raw(handle: HANDLE) -> Self {
        Self { handle }
    }

    pub fn as_raw_handle(&self) -> HANDLE {
        self.handle
    }

    pub fn get_pin_property<T>(&self, set: GUID, property_id: u32) -> WinResult<T> {
        // Q&A time
        let request = KSIDENTIFIER {
            // `Anonymous` is a binding artifact due to the fact that C can have unnamed structs/unions, whereas rust can't
            Anonymous: KSIDENTIFIER_0 {
                Anonymous: KSIDENTIFIER_0_0 { // https://learn.microsoft.com/en-gb/windows-hardware/drivers/stream/ksproperty-structure
                    Set: set,         // a GUID which identifies a KS property set
                    Id: property_id, // specifies the member of the property set
                    Flags: KSPROPERTY_TYPE_GET,         // specifies the request type
                },
            },
        };

        let mut value = MaybeUninit::<T>::uninit();
        let mut nbytes_written_by_driver = 0u32;

        unsafe {
            DeviceIoControl(
                self.as_raw_handle(),
                IOCTL_KS_PROPERTY,
                Some(&request as *const KSIDENTIFIER as *const c_void),
                size!(KSIDENTIFIER as u32),
                Some(value.as_mut_ptr() as *mut c_void),
                size!(T as u32),
                Some(&mut nbytes_written_by_driver),
                None, // synchronous IO, not asynchronous ('overlapped')
            )?;

            // Contract: a successful KS GET returns exactly size_of::<T>() bytes
            if nbytes_written_by_driver as usize != size!(T) {
                return Err(windows::core::Error::from(
                    windows::Win32::Foundation::ERROR_INVALID_DATA,
                ));
            }

            Ok(value.assume_init())
        }
    }

    /// The `PortClass` driver exposes no simple 'what driver is this under the hood'.
    /// This is a heuristical approach, probing for properties which each driver should
    /// answer to.
    /// 
    /// What driver is in use is entirely an implementation detail, but determines whether
    /// or not things like a ringbuffer rather than copy-based buffering will be supported.
    /// 
    /// Returns an error if a probe fails for any reason other than the
    /// property being unsupported.
    /// 
    /// (Note, this currently only works for audio (Wave family) drivers.)
    pub fn likely_driver_type(&self) -> WinResult<PortClass> {
        // Probe for WaveRT
        if is_supported(self.get_pin_property::<KSRTAUDIO_HWLATENCY>(
            KSPROPSETID_RtAudio,
            KSPROPERTY_RTAUDIO_HWLATENCY.0 as u32,
        ))? {
            return Ok(PortClass::WaveRt);
        }

        // Probe for WaveCyclic
        if is_supported(self.get_pin_property::<KSALLOCATOR_FRAMING>(
            KSPROPSETID_Connection,
            KSPROPERTY_CONNECTION_ALLOCATORFRAMING.0 as u32,
        ))? {
            return Ok(PortClass::WaveCyclic);
        }

        // Neither: assume WavePCI
        Ok(PortClass::WavePci)
    }
}

impl Drop for PinInstance {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

/// Ok(true)  -> the property request answered happily
/// Ok(false) -> the driver doesn't have it
/// Err(e)    -> an unrelated error occured, doesn't determine if the driver has it or not
fn is_supported<T>(probe: WinResult<T>) -> WinResult<bool> {
    match probe {
        Ok(_) => Ok(true),
        Err(e) if e.code() == ERROR_SET_NOT_FOUND.to_hresult()
                      || e.code() == ERROR_NOT_FOUND    .to_hresult()
                      || e.code() == ERROR_NO_MATCH     .to_hresult() => Ok(false),
        Err(e) => Err(e),
    }
}

/// Describes the flow of streamed data from the perspective of the pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PinDataflow {
    /// Data flows into the pin from outside.
    In,
    /// Data flows out of the pin from inside.
    Out,
}

/// Describes the directions in which a pin instance can communicate via
/// IRP packets.
/// 
/// Windows Docs: [KSPIN_COMMUNICATION](https://learn.microsoft.com/en-gb/windows-hardware/drivers/ddi/ks/ne-ks-kspin_communication)
/// Note: Some documentation regarding this is mistaken. Please see [my PR to fix this](https://github.com/MicrosoftDocs/windows-driver-docs/pull/4066).
/// The above link serves as the source of truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PinCommunication {
    /// No IRP communication. This means that the pin is internal to the filter graph.
    None,
    /// IRP sink only
    Sink,
    /// IRP source only
    Source,
    /// Able to send and receive IRP (duplex)
    Both,
    /// Represents a physical hardwired connections. The pin exists at the edge of the KS graph (an endpoint).
    /// Some [documentation sources][1] state that 'instances can be created on it to receive non-KS I/O requests.'
    /// Note: that page is known to contain some [mistaken documentation](https://github.com/MicrosoftDocs/windows-driver-docs/pull/4066).
    /// 
    /// [1]: https://learn.microsoft.com/en-gb/windows-hardware/drivers/stream/ksproperty-pin-communication
    Bridge,
}