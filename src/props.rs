use std::{
    mem::MaybeUninit,
    ffi::c_void,
};

use windows::{
    core::GUID,
    Win32::{
        Foundation::HANDLE,
        System::IO::DeviceIoControl,
        Media::KernelStreaming::{
            KSIDENTIFIER,
            KSIDENTIFIER_0,
            KSIDENTIFIER_0_0,
            KSP_PIN,
            KSP_PIN_0,
            KSPROPSETID_Pin,
            KSPROPERTY_TYPE_GET, // https://learn.microsoft.com/en-gb/windows-hardware/drivers/stream/ksproperty-structure#:~:text=Value,of%20KSPROPERTY_TYPE_SERIALIZERAW.
            IOCTL_KS_PROPERTY,
        }
    }
};

use crate::types::WinResult;

pub fn get_pin_property<T>(h: HANDLE, pin_id: u32, property_id: u32) -> WinResult<T> {
    // KSP_PIN = KSPROPERTY + PinId
    let request = KSP_PIN {
        Property: KSIDENTIFIER {
            Anonymous: KSIDENTIFIER_0 {
                Anonymous: KSIDENTIFIER_0_0 {
                    Set: KSPROPSETID_Pin,
                    Id: property_id,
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
            h,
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

pub fn get_filter_property<T>(h: HANDLE, set: GUID, property_id: u32) -> WinResult<T> {
    let request = KSIDENTIFIER {
        // `Anonymous` is a binding artifact due to the fact that C can have unnamed structs/unions, whereas rust can't
        Anonymous: KSIDENTIFIER_0 {
            Anonymous: KSIDENTIFIER_0_0 { // https://learn.microsoft.com/en-us/windows-hardware/drivers/stream/ksproperty-structure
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
            h,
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