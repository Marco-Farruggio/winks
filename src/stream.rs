use windows::{
    core::{GUID, Error},
    Win32::{
        System::{
            Threading::{
                CreateEventW,
                WaitForSingleObject,
            },
            IO::{
                DeviceIoControl,
                GetOverlappedResult,
                OVERLAPPED,
            },
        },
        Media::KernelStreaming::{
            KSIDENTIFIER,
            KSIDENTIFIER_0,
            KSIDENTIFIER_0_0,
            KSPROPERTY_TYPE_GET, // https://learn.microsoft.com/en-gb/windows-hardware/drivers/stream/ksproperty-structure#:~:text=Value,of%20KSPROPERTY_TYPE_SERIALIZERAW.
            KSPROPERTY_TYPE_SET,
            IOCTL_KS_PROPERTY,
            KSPROPERTY_RTAUDIO_BUFFER_WITH_NOTIFICATION,
            KSPROPERTY_RTAUDIO_REGISTER_NOTIFICATION_EVENT,
            KSPROPERTY_RTAUDIO_UNREGISTER_NOTIFICATION_EVENT,
            KSRTAUDIO_NOTIFICATION_EVENT_PROPERTY,
            KSPROPSETID_Audio,
            KSPROPERTY_AUDIO_POSITION,
            KSAUDIO_POSITION,
            KSRTAUDIO_BUFFER,
            KSRTAUDIO_BUFFER_PROPERTY_WITH_NOTIFICATION,

            // Only used for a heuristical (almost guarenteed) guess at the driver WAVE family type
            KSPROPSETID_Connection,
            KSPROPERTY_CONNECTION_STATE,
            KSPROPSETID_RtAudio,

            KSSTATE,
            KSSTATE_STOP,
            KSSTATE_ACQUIRE,
            KSSTATE_PAUSE,
            KSSTATE_RUN,
            
        },
        Foundation::{
            HANDLE,
            CloseHandle,
            ERROR_IO_PENDING,
            E_UNEXPECTED,
            ERROR_TIMEOUT,
            WAIT_OBJECT_0,
            WAIT_TIMEOUT,
        },
    },
};

use std::ffi::c_void;

use crate::errors::WinResult;
use crate::pin::PinInstance;
use crate::size;

/// streams are split into these categories:
/// capture/render
/// looping/standard (wavert vs wavepci&cyclic)
/// when looping: with notifications/without notifications
pub struct LoopingStream {
    pin: PinInstance,
    event: HANDLE,
    registered: bool,
    buffer: *mut u8,
    bytes: usize,
    barrier: bool,
}

impl LoopingStream {
    /// Opens a new `LoopingStream` (WaveRT) on a `PinInstance`.
    pub fn new(pin: PinInstance, requested_buffer_size: u32, notification_count: u32, block_align: u16) -> WinResult<Self> {
        let event = unsafe { CreateEventW(None, false, false, None)? };
        let mut s = Self {
            pin,
            event,
            registered: false,
            buffer: std::ptr::null_mut(),
            bytes: 0,
            barrier: false,
        };

        let request = KSRTAUDIO_BUFFER_PROPERTY_WITH_NOTIFICATION {
            Property: prop(
                KSPROPSETID_RtAudio,
                KSPROPERTY_RTAUDIO_BUFFER_WITH_NOTIFICATION.0 as u32,
                KSPROPERTY_TYPE_GET,
            ),
            BaseAddress: std::ptr::null_mut(),
            RequestedBufferSize: requested_buffer_size,
            NotificationCount: notification_count,
        };
        let mut out = KSRTAUDIO_BUFFER::default();
        unsafe { ioctl(s.pin.as_raw_handle(), &request, &mut out)? };

        s.buffer = out.BufferAddress as *mut u8;
        s.bytes = out.ActualBufferSize as usize;
        s.barrier = out.CallMemoryBarrier.as_bool();

        // sanity checks:
        // - buffer pointer is null
        // - buffer length is 0
        // - buffer length is not evenly divisble into two halves of whole frames
        if s.buffer.is_null() || s.bytes == 0 || s.bytes % (2 * block_align as usize) != 0 {
            return Err(E_UNEXPECTED.into());
        }

        s.notification(KSPROPERTY_RTAUDIO_REGISTER_NOTIFICATION_EVENT.0 as u32)?;
        s.registered = true;
        Ok(s)
    }

    /// Buffer size in bytes (not frames).
    pub fn buffer_size(&self) -> usize {
        self.bytes
    }

    pub fn buffer_ptr(&self) -> *const u8 {
        self.buffer
    }

    pub fn buffer_ptr_mut(&mut self) -> *mut u8 {
        self.buffer
    }

    pub fn barrier(&self) -> bool {
        self.barrier
    }

    pub fn set_state(&mut self, state: LoopingStreamState) -> WinResult<()> {
        let req = prop(
            KSPROPSETID_Connection,
            KSPROPERTY_CONNECTION_STATE.0 as u32,
            KSPROPERTY_TYPE_SET,
        );
        let mut value = state.raw().0;
        unsafe { ioctl(self.pin.as_raw_handle(), &req, &mut value) }
    }

    fn notification(&self, id: u32) -> WinResult<()> {
        let request = KSRTAUDIO_NOTIFICATION_EVENT_PROPERTY {
            Property: prop(KSPROPSETID_RtAudio, id, KSPROPERTY_TYPE_GET),
            NotificationEvent: self.event,
        };
        let mut unused = 0u32;
        unsafe { ioctl(self.pin.as_raw_handle(), &request, &mut unused) }
    }

    fn get_audio_pos(&self) -> WinResult<KSAUDIO_POSITION> {
        let request = prop(
            KSPROPSETID_Audio,
            KSPROPERTY_AUDIO_POSITION.0 as u32,
            KSPROPERTY_TYPE_GET,
        );
        let mut pos = KSAUDIO_POSITION::default();
        unsafe { ioctl(self.pin.as_raw_handle(), &request, &mut pos)? };
        Ok(pos)
    }

    /// Byte offset the hardware is currently playing.
    ///
    /// The behaviour of this value differs between capture/render.
    pub fn play_offset(&self) -> WinResult<usize> {
        Ok(self.get_audio_pos()?.PlayOffset as usize % self.bytes)
    }

    /// Byte offset the hardware is currently writing.
    ///
    /// The behaviour of this value differs between capture/render.
    pub fn write_offset(&self) -> WinResult<usize> {
        Ok(self.get_audio_pos()?.WriteOffset as usize % self.bytes)
    }

    /// Blocks until the driver signals the next notification.
    /// This is only meaningful while the stream is in `LoopingStreamState::Run`.
    pub fn wait_for_notification(&mut self, timeout_ms: u32) -> WinResult<()> {
        match unsafe { WaitForSingleObject(self.event, timeout_ms) } {
            WAIT_OBJECT_0 => Ok(()),
            WAIT_TIMEOUT => Err(Error::from_hresult(ERROR_TIMEOUT.to_hresult())),
            // WAIT_FAILED: the reason is in GetLastError
            _ => Err(Error::from_win32()),
        }
    }

    /// Exposes the underlying pin instance.
    pub fn pin_instance(&self) -> &PinInstance {
        &self.pin
    }
}

impl Drop for LoopingStream {
    fn drop(&mut self) {
        let _ = self.set_state(LoopingStreamState::Pause);
        let _ = self.set_state(LoopingStreamState::Stop);
        if self.registered {
            let _ = self.notification(KSPROPERTY_RTAUDIO_UNREGISTER_NOTIFICATION_EVENT.0 as u32);
        }
        unsafe {
            let _ = CloseHandle(self.event);
        }
    }
}

pub enum LoopingStreamState {
    Stop,
    Aquire,
    Pause,
    Run,
}

impl LoopingStreamState {
    pub(crate) fn raw(&self) -> KSSTATE {
        match self {
            Self::Stop   => KSSTATE_STOP,
            Self::Aquire => KSSTATE_ACQUIRE,
            Self::Pause  => KSSTATE_PAUSE,
            Self::Run    => KSSTATE_RUN,
        }
    }
}

fn prop(set: GUID, id: u32, flags: u32) -> KSIDENTIFIER {
    KSIDENTIFIER {
        Anonymous: KSIDENTIFIER_0 {
            Anonymous: KSIDENTIFIER_0_0 { Set: set, Id: id, Flags: flags },
        },
    }
}

/// does a single KS property request, blocks (waits) if the driver returns it as pending
unsafe fn ioctl<I, O>(pin: HANDLE, input: &I, output: &mut O) -> WinResult<()> {
    let done = unsafe { CreateEventW(None, true, false, None)? };
    let mut ov = OVERLAPPED { hEvent: done, ..Default::default() };
    let mut returned = 0u32;

    let mut result =  unsafe { DeviceIoControl(
        pin,
        IOCTL_KS_PROPERTY,
        Some(input  as *const I as *const c_void),
        size!(I as u32),
        Some(output as *mut   O as *mut   c_void),
        size!(O as u32),
        Some(&mut returned),
        Some(&mut ov),
    ) };

    if matches!(&result, Err(e) if e.code() == ERROR_IO_PENDING.to_hresult()) {
        result = unsafe { GetOverlappedResult(pin, &ov, &mut returned, true) };
    }
    let _ = unsafe { CloseHandle(done) };
    result
}