use windows::{
    core::{PCWSTR, GUID, HRESULT},
    Win32::{
        Devices::DeviceAndDriverInstallation::{
            SetupDiGetClassDevsW,
            SetupDiDestroyDeviceInfoList,
            SetupDiEnumDeviceInterfaces,
            SetupDiGetDeviceInterfaceDetailW,
            HDEVINFO,
            DIGCF_PRESENT,
            DIGCF_DEVICEINTERFACE,
            SP_DEVICE_INTERFACE_DATA,
            SP_DEVICE_INTERFACE_DETAIL_DATA_W,
        },
        Foundation::{ERROR_NO_MORE_ITEMS, HWND},
    },
};

use crate::errors::WinResult;
use crate::size;

use std::mem::zeroed;

/// A RAII-guarded device interface searcher
pub struct DeviceSearch {
    set: HDEVINFO,
    class: GUID, // needed for the `InterfaceIter` iter
}

impl DeviceSearch {
    /// Create a new search, searching for `class` only.
    /// 
    /// Example:
    /// 
    /// ```rust
    /// let search = DeviceSearch::new(KSCATEGORY_AUDIO)?;
    /// ```
    pub fn new(class: GUID) -> WinResult<Self> {
        let set = unsafe {
            SetupDiGetClassDevsW(
                Some(&class),
                PCWSTR::null(),
                HWND::default(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            )?
        }; 
        Ok(Self { set, class })
    }

    pub fn interfaces(&self) -> InterfaceIter<'_> {
        InterfaceIter { search: self, index: 0, done: false }
    }
}

impl Drop for DeviceSearch {
    fn drop(&mut self) {
        unsafe { let _ = SetupDiDestroyDeviceInfoList(self.set); }
    }
}

pub struct InterfaceIter<'a> {
    search: &'a DeviceSearch, // prevent a use-after-free, the search must be valid for the whole lifetime 'a of the iter
    index: u32,
    done: bool,
}

impl Iterator for InterfaceIter<'_> {
    type Item = WinResult<DeviceInterfacePath>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        match self.fetch() {
            Ok(Some(path)) => { self.index += 1;  Some(Ok(path)) }
            Ok(None)                            => { self.done = true; None           } // clean end of the list
            Err(e)                       => { self.done = true; Some(Err(e))   } // real failure, so stop
        }
    }
}

impl InterfaceIter<'_> {
    /// Ok(Some(path)) -> the next valid path was found
    /// Ok(None)       -> gracefully reached the end, no more interfaces
    /// Err(e)         -> a real error occured
    fn fetch(&self) -> WinResult<Option<DeviceInterfacePath>> {
        unsafe {
            let mut data: SP_DEVICE_INTERFACE_DATA = zeroed();
            data.cbSize = size!(SP_DEVICE_INTERFACE_DATA as u32);

            if let Err(e) = SetupDiEnumDeviceInterfaces(
                self.search.set,
                None,
                &self.search.class,
                self.index,
                &mut data,
            ) {
                return if e.code() == HRESULT::from_win32(ERROR_NO_MORE_ITEMS.0) {
                    Ok(None)
                } else {
                    Err(e)
                };
            }

            let mut required = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(
                self.search.set,
                &data,
                None,
                0,
                Some(&mut required),
                None,
            );
            if required == 0 {
                return Err(windows::core::Error::from_win32());
            }

            let mut buf = vec![0u32; (required as usize + 3) / 4];
            let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = size!(SP_DEVICE_INTERFACE_DETAIL_DATA_W as u32);
            SetupDiGetDeviceInterfaceDetailW(
                self.search.set,
                &data,
                Some(detail),
                required,
                None,
                None,
            )?;

            let p = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
            let mut len = 0;
            while *p.add(len) != 0 { len += 1; }
            Ok(Some(DeviceInterfacePath::from_utf16_lossy(p, len)))
        }
    }
}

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