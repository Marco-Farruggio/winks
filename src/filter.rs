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
            KSPROPERTY_PIN_PHYSICALCONNECTION,
            KSPROPERTY_PIN_PROPOSEDATAFORMAT,
            KSPROPERTY_PIN_DATAINTERSECTION,
            KSPROPERTY_PIN_CONSTRAINEDDATARANGES,
            KSPROPERTY_PIN_DATARANGES,
            KSPROPERTY_PIN_COMMUNICATION,
            KSPROPERTY_PIN_DATAFLOW,

            // [TODO]: `try_into`/helpers on PinDataflow and PinCommunication, including to_raw()s
            KSPIN_DATAFLOW_IN,
            KSPIN_DATAFLOW_OUT,
            KSPIN_COMMUNICATION_NONE,
            KSPIN_COMMUNICATION_SINK,
            KSPIN_COMMUNICATION_SOURCE,
            KSPIN_COMMUNICATION_BOTH,
            KSPIN_COMMUNICATION_BRIDGE,

            KSPROPSETID_Pin,
            KSIDENTIFIER,
            KSIDENTIFIER_0,
            KSIDENTIFIER_0_0,
            KSPROPERTY_TYPE_GET, // https://learn.microsoft.com/en-gb/windows-hardware/drivers/stream/ksproperty-structure#:~:text=Value,of%20KSPROPERTY_TYPE_SERIALIZERAW.
            KSPROPERTY_TYPE_SET,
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
            // set                     narrower
            KSINTERFACESETID_Standard,
            KSMEDIUMSETID_Standard,    KSMEDIUM_TYPE_ANYINSTANCE,
        },
        Foundation::{
            HANDLE,
            CloseHandle,
            GENERIC_ACCESS_RIGHTS,
            GENERIC_READ,
            GENERIC_WRITE,
            NTSTATUS,
            ERROR_INSUFFICIENT_BUFFER,
            ERROR_MORE_DATA,
            ERROR_INVALID_DATA,
            ERROR_NO_MATCH,
            STATUS_NO_MATCH,
            STATUS_SUCCESS,
            STATUS_UNSUCCESSFUL,
        },
        System::IO::DeviceIoControl,
    },
};

use crate::{
    formats::{
        KsDataFormatBlob,
        AudioFormat,
        as_bytes,
    },
    pin::{
        PinCommunication,
        PinDataflow,
    },
    enumerate::DeviceInterfacePath,
    errors::WinResult,
    pin::PinInstance,
    data_range,
    size,
};

use std::{
    ffi::c_void,
    mem::MaybeUninit,
};

pub const KSDATAFORMAT_TYPE_WILDCARD:      GUID = GUID::zeroed();
pub const KSDATAFORMAT_SUBTYPE_WILDCARD:   GUID = GUID::zeroed();
pub const KSDATAFORMAT_SPECIFIER_WILDCARD: GUID = GUID::zeroed();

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
        let request = filter_prop(set, property_id.0 as u32, KSPROPERTY_TYPE_GET);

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

            if nbytes_written_by_driver as usize != size!(T) {
                return Err(windows::core::Error::from(
                    windows::Win32::Foundation::ERROR_INVALID_DATA,
                ));
            }

            Ok(value.assume_init())
        }
    }

    /// Queries this filter's pin factory for the dataflow direction of a given pin.
    pub fn get_pin_dataflow(&self, pin_id: u32) -> WinResult<PinDataflow> {
        match self.get_pin_factory_property(pin_id, KSPROPERTY_PIN_DATAFLOW)? {
            KSPIN_DATAFLOW_IN  => Ok(PinDataflow::In ),
            KSPIN_DATAFLOW_OUT => Ok(PinDataflow::Out),
            _ => Err(windows::core::Error::from(ERROR_INVALID_DATA))
        }
    }

    /// Queries this filter's pin factory for the communication direction of a given pin.
    pub fn get_pin_communication(&self, pin_id: u32) -> WinResult<PinCommunication> {
        match self.get_pin_factory_property(pin_id, KSPROPERTY_PIN_COMMUNICATION)? {
            KSPIN_COMMUNICATION_NONE   => Ok(PinCommunication::None  ),
            KSPIN_COMMUNICATION_SINK   => Ok(PinCommunication::Sink  ),
            KSPIN_COMMUNICATION_SOURCE => Ok(PinCommunication::Source),
            KSPIN_COMMUNICATION_BOTH   => Ok(PinCommunication::Both  ),
            KSPIN_COMMUNICATION_BRIDGE => Ok(PinCommunication::Bridge),
            _ => Err(windows::core::Error::from(ERROR_INVALID_DATA))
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
        let request = pin_factory_prop(pin_id, KSPROPSETID_Pin, property_id.0 as u32, KSPROPERTY_TYPE_GET);

        let mut value = MaybeUninit::<T>::uninit();
        let mut nbytes_written_by_driver = 0u32;

        unsafe {
            DeviceIoControl(
                self.as_raw_handle(),
                IOCTL_KS_PROPERTY,
                Some(&request as *const KSP_PIN as *const c_void),
                size!(KSP_PIN as u32),
                Some(value.as_mut_ptr() as *mut c_void),
                size!(T as u32),
                Some(&mut nbytes_written_by_driver),
                None,
            )?;

            // Contract: a successful KS GET returns exactly size!(T>() bytes
            if nbytes_written_by_driver as usize != size!(T) {
                return Err(windows::core::Error::from(
                    windows::Win32::Foundation::ERROR_INVALID_DATA, // [TODO]: `bail!()` enum, literally this
                ));
            }
            Ok(value.assume_init())
        }
    }

    /// Query the pin factory's default (proposed) data format via
    /// `KSPROPERTY_PIN_PROPOSEDATAFORMAT` GET for a specific pin. Not all drivers implement this as it's optional.
    pub fn get_pin_default_format(&self, pin_id: u32) -> WinResult<AudioFormat> {
        let request = pin_factory_prop(pin_id, KSPROPSETID_Pin, KSPROPERTY_PIN_PROPOSEDATAFORMAT.0 as u32, KSPROPERTY_TYPE_GET);

        // First call: ask how many bytes the driver will return
        let mut required = 0u32;
        unsafe {
            if let Err(e) = DeviceIoControl(
                self.handle,
                IOCTL_KS_PROPERTY,
                Some(&request as *const _ as *const c_void),
                size!(KSP_PIN as u32),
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

        // Second call: read the blob
        let mut buf = vec![0u8; required as usize];
        let mut written = 0u32;
        unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_KS_PROPERTY,
                Some(&request as *const _ as *const c_void),
                size!(KSP_PIN as u32),
                Some(buf.as_mut_ptr() as *mut c_void),
                required,
                Some(&mut written),
                None,
            )?;
        }
        buf.truncate(written as usize);
        
        match AudioFormat::from_ksdataformat_blob(&buf) {
            Some(f) => Ok(f),
            None => Err(ERROR_INVALID_DATA.into()),
        }
    }

    /// KSPROPERTY_PIN_PHYSICALCONNECTION: the (filter_path, pin_id) wired to this pin
    pub fn get_pin_physical_conn(&self, pin_id: u32) -> WinResult<(String, u32)> {
        let request = pin_factory_prop(pin_id, KSPROPSETID_Pin, KSPROPERTY_PIN_PHYSICALCONNECTION.0 as u32, KSPROPERTY_TYPE_GET);

        // KSPIN_PHYSICALCONNECTION { u32 Size; u32 Pin; u16 SymbolicLinkName[] }
        // [TODO]: call twice, not a big buffer (see above). the 'correct' way
        let mut buf = [0u32; 1024];
        let mut written = 0;
        unsafe {
            DeviceIoControl(
                self.as_raw_handle(),
                IOCTL_KS_PROPERTY,
                Some(&request as *const _ as *const c_void),
                size!(KSP_PIN as u32),
                Some(buf.as_mut_ptr() as *mut c_void),
                size_of_val(&buf) as u32,
                Some(&mut written),
                None,
            )?; // fails for pins with no physical connection, which is normal
        }
        let name: Vec<u16> = buf[2..(written as usize / 4).clamp(2, buf.len())]
            .iter()
            .flat_map(|w| [*w as u16, (*w >> 16) as u16])
            .take_while(|&c| c != 0)
            .collect();
        Ok((String::from_utf16_lossy(&name), buf[1]))
    }

    pub fn propose_pin_format(&self, pin_id: u32, format: AudioFormat) -> WinResult<bool> {
        let request = pin_factory_prop(pin_id, KSPROPSETID_Pin, KSPROPERTY_PIN_PROPOSEDATAFORMAT.0 as u32, KSPROPERTY_TYPE_SET);

        let mut data = format.to_ksdataformat_blob();

        let mut written = 0;
        let result = unsafe {
            DeviceIoControl(
                self.as_raw_handle(),
                IOCTL_KS_PROPERTY,
                Some(&request as *const _ as *const c_void),
                size!(KSP_PIN as u32),
                // Even for SET, KS takes the property data in the 'output' buffer
                Some(&mut data as *mut _ as *mut c_void),
                size!(KsDataFormatBlob as u32),
                Some(&mut written),
                None,
            )
        };

        match result {
            Ok(()) => Ok(true),
            Err(e) if e.code() == ERROR_NO_MATCH .to_hresult()
                          || e.code() == STATUS_NO_MATCH.to_hresult() => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Queries this filter's pin factory for a pin's supported data ranges.
    /// 
    /// Currently only supports audio data ranges (`AudioDataRange`).
    pub fn get_pin_data_ranges(&self, pin_id: u32) -> WinResult<Vec<data_range::AudioDataRange>> {
        self.pin_data_ranges_for(pin_id, KSPROPERTY_PIN_DATARANGES)
    }

    ///  Queries this filter's pin factory for a pin's supported data ranges, constrained by it's current operation.
    /// 
    /// Currently only supports audio data ranges (`AudioDataRange`).
    pub fn get_pin_constrained_data_ranges(&self, pin_id: u32) -> WinResult<Vec<data_range::AudioDataRange>> {
        self.pin_data_ranges_for(pin_id, KSPROPERTY_PIN_CONSTRAINEDDATARANGES)
    }

    fn pin_data_ranges_for(&self, pin_id: u32, property: KSPROPERTY_PIN) -> WinResult<Vec<data_range::AudioDataRange>> {
        let buf = self.get_pin_prop_blob(pin_id, property)?;
        data_range::parse_data_ranges(&buf)
    }

    /// The classic two-call model for `DeviceIoControl` for variable-length pin-factory
    /// properties.
    /// 
    /// Returns the raw response as a blob (hence the name).
    fn get_pin_prop_blob(&self, pin_id: u32, property: KSPROPERTY_PIN) -> WinResult<Vec<u8>> {
        let request = pin_factory_prop(pin_id, KSPROPSETID_Pin, property.0 as u32, KSPROPERTY_TYPE_GET);

        // call1: find out the required buffer size.
        // errors other than ERROR_MORE_DATA and ERROR_INSUFFICIENT_BUFFER are treated as fatal and early return
        let mut required = 0u32;
        let first = unsafe {
            DeviceIoControl(
                self.as_raw_handle(),
                IOCTL_KS_PROPERTY,
                Some(&request as *const KSP_PIN as *const _),
                size!(KSP_PIN as u32),
                None,
                0,
                Some(&mut required),
                None,
            )
        };

        if let Err(e) = first {
            let code = e.code();
            if code != ERROR_MORE_DATA          .to_hresult()
            && code != ERROR_INSUFFICIENT_BUFFER.to_hresult()
            {
                return Err(e.into());
            }
        }

        // call2: real data with hopefully a correctly sized buffer
        let mut buf = vec![0u8; required as usize];
        let mut written = 0u32;
        unsafe {
            DeviceIoControl(
                self.as_raw_handle(),
                IOCTL_KS_PROPERTY,
                Some(&request as *const KSP_PIN as *const _),
                size!(KSP_PIN as u32),
                Some(buf.as_mut_ptr().cast()),
                required,
                Some(&mut written),
                None,
            )?;
        }
        buf.truncate(written as usize); // just incase
        Ok(buf)
    }

    /// Creates a pin instance (opening).
    /// 
    /// Uses `KsCreatePin`, rather than manually using `DeviceIoControl` with `IOCTL_KS_CREATE`.
    /// This is one of the few times where using the wrapper gives you more control than the actual
    /// manual way. This is because `KsCreatePin` does not actually wrap `DeviceIoControl`, it manually
    /// constructs an `IRP_MJ_CREATE` request, which is different from `IRP_MJ_DEVICE_CONTROL`.
    /// 
    /// - It's the documented way: [The page on KS Pins](1) quite literally says 'To create a pin connection, call the `KsCreatePin` routine.'
    /// 
    /// - It takes `DesiredAccess`: `IOCTL_KS_CREATE` has no such field, and it inherits (I believe) from
    /// the desired access with which the 'parent' filter was created with. This raises issues
    /// for anyone caring about least-privilages. `GENERIC_WRITE` = data flowing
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
        wave_format: &AudioFormat,
    ) -> WinResult<PinInstance> {
        // The format blob: either from PROPOSEDATAFORMAT, or negotiate format.
        // the default one is actually acquired via proposeddataformat, simply calling
        // with GET.
        let format_blob = wave_format.to_ksdataformat_blob(); // MUST BE ALIGNED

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
        const FORMAT_LEN: usize = size!(KsDataFormatBlob); // 104
        const TOTAL: usize = size!(KSPIN_CONNECT) + FORMAT_LEN;
        const WORDS: usize = (TOTAL + size!(u64) - 1) / size!(u64);

        let mut buf = [0u64; WORDS];
        unsafe {
            let dst = buf.as_mut_ptr() as *mut u8;
            std::ptr::copy_nonoverlapping(
                &connect as *const KSPIN_CONNECT as *const u8,
                dst,
                size!(KSPIN_CONNECT),
            );
            std::ptr::copy_nonoverlapping(
                format_blob.as_ptr(),
                dst.add(size!(KSPIN_CONNECT)),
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

        if pin_handle.is_invalid() {
            return Err(Error::from_hresult(STATUS_UNSUCCESSFUL.to_hresult()));
        }

        Ok( unsafe { PinInstance::from_raw(pin_handle) } )
    }

    /// Tries to negotiate an actual format with the pin, via
    /// `KSPROPERTY_PIN_DATAINTERSECTION`, except all three fields are wildcards.
    /// 
    /// the pin should be perfectly happy to open with the returned `AudioFormat`
    pub fn negotiate_format_wildcard(&self, pin_id: u32) -> WinResult<AudioFormat> {
        let kspin = pin_factory_prop(pin_id, KSPROPSETID_Pin, KSPROPERTY_PIN_DATAINTERSECTION.0 as u32, KSPROPERTY_TYPE_GET);

        let range = KSDATAFORMAT {
            Anonymous: KSDATAFORMAT_0 {
                FormatSize: size!(KSDATAFORMAT as u32),
                Flags: 0,
                SampleSize: 0,
                Reserved: 0,
                MajorFormat: KSDATAFORMAT_TYPE_WILDCARD,
                SubFormat:   KSDATAFORMAT_SUBTYPE_WILDCARD,
                Specifier:   KSDATAFORMAT_SPECIFIER_WILDCARD,
            }
        };

        let multiple = KSMULTIPLE_ITEM {
            Size: size!(KSMULTIPLE_ITEM, KSDATAFORMAT as u32),
            Count: 1,
        };

        // Input = KSP_PIN || KSMULTIPLE_ITEM || KSDATARANGE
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

        match AudioFormat::from_ksdataformat_blob(&buf) {
            Some(wfmt) => Ok(wfmt),
            None => Err(ERROR_INVALID_DATA.into()),
        }
    }

    pub fn get_pin_name(&self, pin_id: u32) -> WinResult<String> {
        let kspin = pin_factory_prop(pin_id, KSPROPSETID_Pin, KSPROPERTY_PIN_NAME.0 as u32, KSPROPERTY_TYPE_GET);

        // Call 1: get required size in bytes
        let mut required = 0u32;
        unsafe {
            if let Err(e) = DeviceIoControl(
                self.handle, IOCTL_KS_PROPERTY,
                Some(&kspin as *const _ as *const c_void), size!(KSP_PIN as u32),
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

        // Call 2: read the WCHAR buffer
        let mut buf = vec![0u16; (required as usize + 1) / 2];
        let mut written = 0u32;
        unsafe {
            DeviceIoControl(
                self.handle, IOCTL_KS_PROPERTY,
                Some(&kspin as *const _ as *const c_void), size!(KSP_PIN as u32),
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

fn pin_factory_prop(pin_id: u32, set: GUID, property_id: u32, flags: u32) -> KSP_PIN {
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

fn filter_prop(set: GUID, property_id: u32, flags: u32) -> KSIDENTIFIER {
    KSIDENTIFIER {
        // `Anonymous` is a binding artifact due to the fact that C can have unnamed structs/unions, whereas rust can't
        Anonymous: KSIDENTIFIER_0 {
            Anonymous: KSIDENTIFIER_0_0 { // https://learn.microsoft.com/en-gb/windows-hardware/drivers/stream/ksproperty-structure
                Set: set,                    // a GUID which identifies a KS property set
                Id: property_id,             // specifies the member of the property set
                Flags: flags,                // specifies the request type
            },
        },
    }
}