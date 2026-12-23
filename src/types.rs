use windows::{
    core::{GUID, PCWSTR},
    Win32::{
        Storage::FileSystem::{
            CreateFileW,
            FILE_FLAGS_AND_ATTRIBUTES,
            FILE_SHARE_READ,
            FILE_SHARE_WRITE,
            OPEN_EXISTING,
        },
        Media::KernelStreaming::{
            KSPROPERTY_PIN,
            KSPROPERTY_PIN_CTYPES,
            KSPROPSETID_Pin,
            KSIDENTIFIER,
            KSIDENTIFIER_0,
            KSIDENTIFIER_0_0,
            KSPROPERTY_TYPE_GET,  // https://learn.microsoft.com/en-gb/windows-hardware/drivers/stream/ksproperty-structure#:~:text=Value,of%20KSPROPERTY_TYPE_SERIALIZERAW.
            IOCTL_KS_PROPERTY,
            KSP_PIN,
            KSP_PIN_0,
            KsCreatePin,
            KSPIN_CONNECT,
            KSPRIORITY,
            KSPRIORITY_NORMAL,
            // set                     narrower
            KSINTERFACESETID_Standard, KSINTERFACE_STANDARD_STREAMING,
            KSMEDIUMSETID_Standard,    KSMEDIUM_TYPE_ANYINSTANCE,

            // Only used for a heuristical (almost guarenteed) guess at the driver Wave* family type (see `PinInstance::likely_driver_type`)
            KSPROPSETID_RtAudio,
            KSPROPSETID_Connection,
            KSPROPERTY_RTAUDIO_BUFFER,
            KSPROPERTY_CONNECTION_ALLOCATORFRAMING,
            KSRTAUDIO_HWLATENCY,
            KSALLOCATOR_FRAMING,
        },
        Foundation::{HANDLE, CloseHandle, GENERIC_ACCESS_RIGHTS, GENERIC_READ, GENERIC_WRITE, NTSTATUS},
        System::IO::DeviceIoControl,
    },
};

pub type WinResult<T> = windows::core::Result<T>;

use std::{
    ffi::c_void,
    mem::MaybeUninit,
};

use crate::wavefmt::{WaveFormatExtensible, KsDataFormatBlob};
use crate::driver::PortClass;

pub struct DeviceInterfacePath {
    path: String, // technically lossy, but Device Interface paths *should* be plain ASCII
}

impl DeviceInterfacePath {
    pub fn from_utf16_lossy(data_pointer: *const u16, length: usize) -> Self {
        Self {
            path: String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(data_pointer, length) } )
        }
    }

    pub fn bus(&self) -> Option<&str> {
        self.path.trim_start_matches(r"\\?\").split('#').next()
    }

    pub fn name(&self) -> Option<&str> {
        self.path.rsplit('\\').next() 
    }

    pub fn as_utf16(&self) -> Vec<u16> {
        self.path.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

pub struct WaveFilterInstance {
    handle: HANDLE
}

impl WaveFilterInstance {
    pub fn open(path: &DeviceInterfacePath) -> WinResult<Self> {
        // CreateFileW takes NUL-terminated UTF-16
        let wide = path.as_utf16();

        let h = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                GENERIC_READ.0 | GENERIC_WRITE.0, // allow for both input and output, this is inherited when constructing a pin via DeviceIoControl(IOCTL_KS_CREATE), NOT inherited by `KsCreatePin`
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                HANDLE::default(),
            )
        }?;

        Ok(Self { handle: h })
    }

    pub fn as_raw_handle(&self) -> HANDLE {
        self.handle
    }

    pub fn npins(&self) -> WinResult<u32> {
        self.get_filter_property(KSPROPSETID_Pin, KSPROPERTY_PIN_CTYPES)
    }
    
    pub fn get_filter_property<T>(&self, set: GUID, property_id: KSPROPERTY_PIN) -> WinResult<T> {
        let request = KSIDENTIFIER {
            // `Anonymous` is a binding artifact due to the fact that C can have unnamed structs/unions, whereas rust can't
            Anonymous: KSIDENTIFIER_0 {
                Anonymous: KSIDENTIFIER_0_0 { // https://learn.microsoft.com/en-gb/windows-hardware/drivers/stream/ksproperty-structure
                    Set: set,         // a GUID which identifies a KS property set
                    Id: property_id.0 as u32, // specifies the member of the property set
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
                size_of::<KSIDENTIFIER>() as u32,
                Some(value.as_mut_ptr() as *mut c_void),
                size_of::<T>() as u32,
                Some(&mut nbytes_written_by_driver),
                None, // synchronous IO, not asynchronous ('overlapped')
            )?;

            // Contract: a successful KS GET returns exactly size_of::<T>() bytes
            // [NOTE]: This is only true for fixed size properties. Variable sized
            // ones aren't currently supported.
            if nbytes_written_by_driver as usize != size_of::<T>() {
                return Err(windows::core::Error::from(
                    windows::Win32::Foundation::ERROR_INVALID_DATA,
                ));
            }

            Ok(value.assume_init())
        }
    }

    /// Fetches a property of a pin factory.
    /// 
    /// takes:
    /// pin_id: The 0-based pin ID number
    /// property_id: (bindgen of the C enum) narrows down the property within `KSPROPSETID_Pin`
    /// 
    /// returns:
    /// Should be successful, but if not there's a `windows::core::Result` wrapper.
    /// Any driver errors in writing bytes are reported as `ERROR_INVALID_DATA`
    pub fn get_pin_factory_property<T>(&self, pin_id: u32, property_id: KSPROPERTY_PIN) -> WinResult<T> {
        // KSP_PIN = KSPROPERTY + PinId
        let request = KSP_PIN {
            Property: KSIDENTIFIER {
                Anonymous: KSIDENTIFIER_0 {
                    Anonymous: KSIDENTIFIER_0_0 {
                        Set: KSPROPSETID_Pin, // Set is hardcoded here, `KSPROPSETID_Pin` means specifically the pin factory already.
                        Id: property_id.0 as u32,
                        Flags: KSPROPERTY_TYPE_GET,
                    },
                },
            },
            PinId: pin_id,
            Anonymous: KSP_PIN_0 { Flags: 0 }
        };

        let mut value = MaybeUninit::<T>::uninit();
        let mut nbytes_written_by_driver = 0u32;

        unsafe {
            DeviceIoControl(
                self.as_raw_handle(),
                IOCTL_KS_PROPERTY,
                Some(&request as *const KSP_PIN as *const c_void),
                size_of::<KSP_PIN>() as u32,
                Some(value.as_mut_ptr() as *mut c_void),
                size_of::<T>() as u32,
                Some(&mut nbytes_written_by_driver),
                None,
            )?;

            // Contract: a successful KS GET returns exactly size_of::<T>() bytes
            if nbytes_written_by_driver as usize != size_of::<T>() {
                return Err(windows::core::Error::from(
                    windows::Win32::Foundation::ERROR_INVALID_DATA,
                ));
            }
            Ok(value.assume_init())
        }
    }

    /// Creates a pin instance (opening).
    /// 
    /// Uses `KsCreatePin`, rather than manually using `DeviceIoControl` with `IOCTL_KS_CREATE`.
    /// This is one of the few times where using the wrapper gives you more control than the actual
    /// manual way. This is because `KsCreatePin` does not actually wrap `DeviceIoControl`, it manually
    /// construts an `IRP_MJ_CREATE` request, which is different from `IRP_MJ_DEVICE_CONTROL`.
    /// 
    /// - It's the documented way: [The page on KS Pins][1] quite literally says 'To create a pin connection, call the `KsCreatePin` routine.'
    /// 
    /// - It takes `DesiredAccess`: `IOCTL_KS_CREATE` has no such field, and it inherits (I believe) from
    /// the desired access with which the 'parent' filter was created with. This raises issues
    /// for people who care about abiding to least-privilage. `GENERIC_WRITE` = data flowing
    /// into the pin, `GENERIC_READ`, data flowing out of the pin.
    /// 
    /// - It returns the true, raw `NTSTATUS`: `IOCTL_KS_CREATE` maps to a Win32-error, which loses granularity.
    /// 
    /// Downsides:
    /// - The error type is different
    /// - Alignment applies to the buffer holding `KSPIN_CONNECT` and `KSDATAFORMAT` back-to-back
    /// 
    /// [1]: https://learn.microsoft.com/en-gb/windows-hardware/drivers/stream/ks-pins#:~:text=To%20create%20a%20pin%20connection%2C%20call%20the%20KsCreatePin%20routine.
    pub fn open_pin(
        &self,
        pin_id: u32,
        desired_access: GENERIC_ACCESS_RIGHTS,
        wave_format: &WaveFormatExtensible
    ) -> Result<PinInstance, NTSTATUS> {
        let format_blob = wave_format.to_ksdataformat_blob();

        // KSPIN_CONNECT header
        let connect = KSPIN_CONNECT {
            Interface: KSIDENTIFIER {
                Anonymous: KSIDENTIFIER_0 {
                    Anonymous: KSIDENTIFIER_0_0 {
                        Set: KSINTERFACESETID_Standard,
                        Id: KSINTERFACE_STANDARD_STREAMING.0 as u32,
                        Flags: 0,
                    },
                },
            },
            Medium: KSIDENTIFIER {
                Anonymous: KSIDENTIFIER_0 {
                    Anonymous: KSIDENTIFIER_0_0 {
                        Set: KSMEDIUMSETID_Standard,
                        Id: KSMEDIUM_TYPE_ANYINSTANCE,
                        Flags: 0,
                    },
                },
            },
            PinId: pin_id,
            PinToHandle: HANDLE::default(), // NULL = normal connection, otherwise it would be a bridge
            Priority: KSPRIORITY {
                PriorityClass: KSPRIORITY_NORMAL,
                PrioritySubClass: 1,
            },
        };

        // A stack array of u64 guarentees alignment for `KsCreatePin's` *const KSPIN_CONNECT
        const FORMAT_LEN: usize = size_of::<KsDataFormatBlob>(); // 104
        const TOTAL: usize = size_of::<KSPIN_CONNECT>() + FORMAT_LEN;
        const WORDS: usize = (TOTAL + size_of::<u64>() - 1) / size_of::<u64>();

        let mut buf = [0u64; WORDS];
        unsafe {
            let dst = buf.as_mut_ptr() as *mut u8;
            std::ptr::copy_nonoverlapping(
                &connect as *const KSPIN_CONNECT as *const u8,
                dst,
                size_of::<KSPIN_CONNECT>(),
            );
            std::ptr::copy_nonoverlapping(
                format_blob.as_ptr(),
                dst.add(size_of::<KSPIN_CONNECT>()),
                FORMAT_LEN,
            );
        }

        let mut pin_handle = HANDLE::default();
        let raw_status = unsafe {
            KsCreatePin(
                self.handle,
                buf.as_ptr() as *const KSPIN_CONNECT, // 8-aligned: it's [u64; N] (n is const, see above, could be hardcoded)
                desired_access.0 as u32,
                &mut pin_handle,
            )
        };

        // KsCreatePin's binding unfortunately returns u32 instead of a proper NTSTATUS
        let status = NTSTATUS(raw_status as i32);
        if status.is_err() {
            return Err(status);
        }
        Ok(PinInstance::from_raw(pin_handle))
    }
}

impl Drop for WaveFilterInstance {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

pub struct PinInstance {
    handle: HANDLE
}

impl PinInstance {
    /// Takes a proper, initializated, not-dropped, valid `HANDLE` of a
    /// a pin instance (created through an instance of a wave filter).
    pub fn from_raw(handle: HANDLE) -> Self {
        Self { handle }
    }

    pub fn as_raw_handle(&self) -> HANDLE {
        self.handle
    }

    pub fn get_pin_property<T>(&self, set: GUID, property_id: u32) -> WinResult<T> {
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
                size_of::<KSIDENTIFIER>() as u32,
                Some(value.as_mut_ptr() as *mut c_void),
                size_of::<T>() as u32,
                Some(&mut nbytes_written_by_driver),
                None, // synchronous IO, not asynchronous ('overlapped')
            )?;

            // Contract: a successful KS GET returns exactly size_of::<T>() bytes
            if nbytes_written_by_driver as usize != size_of::<T>() {
                return Err(windows::core::Error::from(
                    windows::Win32::Foundation::ERROR_INVALID_DATA,
                ));
            }

            Ok(value.assume_init())
        }
    }

    /// The `PortClass` driver exposes no simple 'what driver is this under the hood'.
    /// This is an (almost perfect) heuristical analysis approach.
    /// 
    /// What driver is in use is entirely an implementation detail, but determines whether
    /// or not things like a ringbuffer rather than copy-based buffering will be supported.
    pub fn likely_driver_type(&self) -> PortClass {
        let rt_prop     = KSPROPERTY_RTAUDIO_BUFFER             .0 as u32;
        let cyclic_prop = KSPROPERTY_CONNECTION_ALLOCATORFRAMING.0 as u32;

        // Probe for WaveRT
        if self.get_pin_property::<KSRTAUDIO_HWLATENCY>(KSPROPSETID_RtAudio, rt_prop).is_ok(){
            return PortClass::WaveRt;
        }

        // Probe for WaveCyclic
        if self.get_pin_property::<KSALLOCATOR_FRAMING>(KSPROPSETID_Connection, cyclic_prop).is_ok() {
            return PortClass::WaveCyclic;
        }

        // Neither: assume WavePCI
        PortClass::WavePci
    }
}

impl Drop for PinInstance {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.handle) };
    }
}