use windows::{
    core::{GUID, PCWSTR, Error, HRESULT},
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
            KSPROPERTY_PIN_NAME,
            KSPROPERTY_PIN_PROPOSEDATAFORMAT,
            KSPROPERTY_PIN_DATAINTERSECTION,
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
            KSDATAFORMAT,
            KSDATAFORMAT_0,
            KSMULTIPLE_ITEM,
            KSINTERFACE_STANDARD,
            // set                      narrower
            KSINTERFACESETID_Standard,
            KSMEDIUMSETID_Standard,    KSMEDIUM_TYPE_ANYINSTANCE,

            // Only used for a heuristical guess at the driver Wave family type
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
            GENERIC_ACCESS_RIGHTS,
            GENERIC_READ,
            GENERIC_WRITE,
            NTSTATUS,
            ERROR_INSUFFICIENT_BUFFER,
            ERROR_SET_NOT_FOUND,
            ERROR_MORE_DATA,
            ERROR_NOT_FOUND,
            ERROR_NO_MATCH,
            ERROR_INVALID_DATA,
            STATUS_SUCCESS,
            STATUS_UNSUCCESSFUL,
        },
        System::IO::DeviceIoControl,
    },
};

const KSDATAFORMAT_TYPE_WILDCARD:      GUID = GUID::zeroed();
const KSDATAFORMAT_SUBTYPE_WILDCARD:   GUID = GUID::zeroed();
const KSDATAFORMAT_SPECIFIER_WILDCARD: GUID = GUID::zeroed();

pub type WinResult<T> = windows::core::Result<T>;

use std::{
    ffi::c_void,
    mem::MaybeUninit,
};

use crate::wavefmt::{WaveFormat, KsDataFormatBlob, as_bytes};
use crate::driver::PortClass;

pub struct DeviceInterfacePath {
    path: String, // technically lossy, but deviceinterface paths *should* be plain ASCII
}

impl DeviceInterfacePath {
    /// SAFETY: both the pointer and length must be correct
    pub unsafe fn from_utf16_lossy(data_pointer: *const u16, length: usize) -> Self {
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
    /// Should be successful, but if not there's a `windows::core::Result` wrapper, and also,
    /// any driver errors in writing bytes are reported as `ERROR_INVALID_DATA`
    pub fn get_pin_factory_property<T>(&self, pin_id: u32, property_id: KSPROPERTY_PIN) -> WinResult<T> {
        // Set is hardcoded here, `KSPROPSETID_Pin` means specifically the pin factory already.
        // KSP_PIN = KSPROPERTY + PinId
        let request = pin_prop(pin_id, KSPROPSETID_Pin, property_id.0 as u32, KSPROPERTY_TYPE_GET);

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

    /// Query the pin factory's default (proposed) data format via
    /// `KSPROPERTY_PIN_PROPOSEDATAFORMAT` GET for a specific pin.
    /// 
    /// Not all drivers implement this as it's optional.
    pub fn get_pin_default_format(&self, pin_id: u32) -> WinResult<WaveFormat> {
        let request = pin_prop(pin_id, KSPROPSETID_Pin, KSPROPERTY_PIN_PROPOSEDATAFORMAT.0 as u32, KSPROPERTY_TYPE_GET);

        let mut required = 0u32;
        unsafe {
            if let Err(e) = DeviceIoControl(
                self.handle,
                IOCTL_KS_PROPERTY,
                Some(&request as *const _ as *const c_void),
                size_of::<KSP_PIN>() as u32,
                None,
                0,
                Some(&mut required),
                None,
            ) {
                let code = e.code();
                if code != ERROR_MORE_DATA.to_hresult()
                    && code != ERROR_INSUFFICIENT_BUFFER.to_hresult()
                {
                    return Err(e);
                }
            }
        }
        if required == 0 {
            return Err(Error::from_hresult(STATUS_UNSUCCESSFUL.to_hresult()));
        }

        let mut buf = vec![0u8; required as usize];
        let mut written = 0u32;
        unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_KS_PROPERTY,
                Some(&request as *const _ as *const c_void),
                size_of::<KSP_PIN>() as u32,
                Some(buf.as_mut_ptr() as *mut c_void),
                required,
                Some(&mut written),
                None,
            )?;
        }
        buf.truncate(written as usize);
        
        match WaveFormat::from_ksdataformat_blob(&buf) {
            Some(f) => Ok(f),
            None => Err(ERROR_INVALID_DATA.into()),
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
    /// - It takes `DesiredAccess`: `IOCTL_KS_CREATE` has no such field, and it inherits from
    /// the desired access with which the 'parent' filter was created with. This raises issues
    /// with anyone attempting to abide by least-privilages. `GENERIC_WRITE` = data flowing
    /// into the pin, `GENERIC_READ`, data flowing out of the pin.
    /// 
    /// - It returns the true, raw `NTSTATUS`: `IOCTL_KS_CREATE` maps to a Win32-error, which loses granularity/
    /// detail/truthfullness.
    /// 
    /// Downsides:
    /// - The error type is different
    /// - Alignment applies to the buffer holding `KSPIN_CONNECT` and `KSDATAFORMAT` back-to-back
    /// 
    /// [1]: https://learn.microsoft.com/en-gb/windows-hardware/drivers/stream/ks-pins#:~:text=To%20create%20a%20pin%20connection%2C%20call%20the%20KsCreatePin%20routine.
    pub fn open_pin(
        &self,
        pin_id: u32,
        interface_standard: KSINTERFACE_STANDARD,
        desired_access: GENERIC_ACCESS_RIGHTS,
        wave_format: &WaveFormat,
    ) -> WinResult<PinInstance> {
        let format_blob = wave_format.to_ksdataformat_blob(); // Must be aligned

        // KSPIN_CONNECT header
        let connect = KSPIN_CONNECT {
            Interface: KSIDENTIFIER {
                Anonymous: KSIDENTIFIER_0 {
                    Anonymous: KSIDENTIFIER_0_0 {
                        Set: KSINTERFACESETID_Standard,
                        Id: interface_standard.0 as u32,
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
            PinToHandle: HANDLE::default(), // NULL = normal connection, not a bridge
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

        check_ks_status(raw_status)?;

        // KsCreatePin can report success without writing a usable handle.
        if pin_handle.is_invalid() {
            return Err(Error::from_hresult(STATUS_UNSUCCESSFUL.to_hresult()));
        }

        Ok( unsafe { PinInstance::from_raw(pin_handle) } )
    }

    /// Tries to negotiate an actual format with the pin, via
    /// `KSPROPERTY_PIN_DATAINTERSECTION`, except all three fields are wildcards.
    /// 
    /// The pin should then be able to be opened successfully with the returned `WaveFormat`
    pub fn negotiate_format_wildcard(&self, pin_id: u32) -> WinResult<WaveFormat> {
        let kspin = pin_prop(pin_id, KSPROPSETID_Pin, KSPROPERTY_PIN_DATAINTERSECTION.0 as u32, KSPROPERTY_TYPE_GET);

        let range = KSDATAFORMAT {
            Anonymous: KSDATAFORMAT_0 {
                FormatSize: size_of::<KSDATAFORMAT>() as u32,
                Flags: 0,
                SampleSize: 0,
                Reserved: 0,
                MajorFormat: KSDATAFORMAT_TYPE_WILDCARD,
                SubFormat: KSDATAFORMAT_SUBTYPE_WILDCARD,
                Specifier: KSDATAFORMAT_SPECIFIER_WILDCARD,
            }
        };

        let multiple = KSMULTIPLE_ITEM {
            Size: (size_of::<KSMULTIPLE_ITEM>() + size_of::<KSDATAFORMAT>()) as u32,
            Count: 1,
        };

        let mut input = Vec::new();
        input.extend_from_slice(unsafe { as_bytes(&kspin) });
        input.extend_from_slice(unsafe { as_bytes(&multiple) });
        input.extend_from_slice(unsafe { as_bytes(&range) });

        let mut required = 0u32;
        unsafe {
            if let Err(e) = DeviceIoControl(
                self.handle, IOCTL_KS_PROPERTY,
                Some(input.as_ptr() as *const c_void), input.len() as u32,
                None, 0,
                Some(&mut required), None,
            ) {
                let c = e.code();
                if c != ERROR_MORE_DATA.to_hresult()
                    && c != ERROR_INSUFFICIENT_BUFFER.to_hresult()
                {
                    return Err(e);
                }
            }
        }
        if required == 0 {
            return Err(Error::from_hresult(STATUS_UNSUCCESSFUL.to_hresult()));
        }

        let mut buf = vec![0u8; required as usize];
        let mut written = 0u32;
        unsafe {
            DeviceIoControl(
                self.handle, IOCTL_KS_PROPERTY,
                Some(input.as_ptr() as *const c_void), input.len() as u32,
                Some(buf.as_mut_ptr() as *mut c_void), required,
                Some(&mut written), None,
            )?;
        }
        buf.truncate(written as usize);

        match WaveFormat::from_ksdataformat_blob(&buf) {
            Some(wfmt) => Ok(wfmt),
            None => Err(ERROR_INVALID_DATA.into()),
        }
    }

    pub fn get_pin_name(&self, pin_id: u32) -> WinResult<String> {
        let kspin = pin_prop(pin_id, KSPROPSETID_Pin, KSPROPERTY_PIN_NAME.0 as u32, KSPROPERTY_TYPE_GET);

        let mut required = 0u32;
        unsafe {
            if let Err(e) = DeviceIoControl(
                self.handle, IOCTL_KS_PROPERTY,
                Some(&kspin as *const _ as *const c_void), size_of::<KSP_PIN>() as u32,
                None, 0,
                Some(&mut required), None,
            ) {
                let c = e.code();
                if c != ERROR_MORE_DATA.to_hresult()
                    && c != ERROR_INSUFFICIENT_BUFFER.to_hresult()
                {
                    return Err(e);
                }
            }
        }

        let mut buf = vec![0u16; (required as usize + 1) / 2];
        let mut written = 0u32;
        unsafe {
            DeviceIoControl(
                self.handle, IOCTL_KS_PROPERTY,
                Some(&kspin as *const _ as *const c_void), size_of::<KSP_PIN>() as u32,
                Some(buf.as_mut_ptr() as *mut c_void), required,
                Some(&mut written), None,
            )?;
        }

        // KS strings are NUL-terminated UTF-16
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Ok(String::from_utf16_lossy(&buf[..len]))
    }
}

impl Drop for WaveFilterInstance {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

fn check_ks_status(raw: u32) -> WinResult<()> {
    if raw == STATUS_SUCCESS.0 as u32 {
        return Ok(());
    }
    let signed = raw as i32;
    let hr = if signed < 0 {
        NTSTATUS(signed).to_hresult()   // negative NTSTATUS is already HRESULT-shaped
    } else {
        HRESULT::from_win32(raw)        // positive Win32 error -> 0x8007xxxx
    };
    Err(Error::from_hresult(hr))
}

pub struct PinInstance {
    handle: HANDLE
}

impl PinInstance {
    /// SAFETY: Takes a proper, initializated, not-dropped, valid HANDLE of a
    /// a pin instance (instantiated through a wave filter instance).
    pub unsafe fn from_raw(handle: HANDLE) -> Self {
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
    /// This is a heuristical approach, probing for properties which each driver should
    /// answer to.
    /// 
    /// What driver is in use is entirely an implementation detail, but determines whether
    /// or not things like a ringbuffer rather than copy-based buffering will be supported.
    /// 
    /// Returns an error if a probe fails for any reason other than a
    /// property being unsupported.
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

fn is_supported<T>(probe: WinResult<T>) -> WinResult<bool> {
    match probe {
        Ok(_) => Ok(true),
        Err(e) if e.code() == ERROR_SET_NOT_FOUND.to_hresult()
                      || e.code() == ERROR_NOT_FOUND.to_hresult()
                      || e.code() == ERROR_NO_MATCH.to_hresult() => Ok(false),
        Err(e) => Err(e),
    }
}

fn pin_prop(pin_id: u32, set: GUID, property_id: u32, flags: u32) -> KSP_PIN {
    KSP_PIN {
        Property: KSIDENTIFIER {
            Anonymous: KSIDENTIFIER_0 {
                Anonymous: KSIDENTIFIER_0_0 {
                    Set: set,
                    Id: property_id,
                    Flags: flags,
                },
            },
        },
        PinId: pin_id,
        Anonymous: KSP_PIN_0 { Flags: 0 }
    }
}