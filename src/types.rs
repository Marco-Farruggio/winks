use windows::{
    core::PCWSTR,
    Win32::{
        Storage::FileSystem::{
            CreateFileW,
            FILE_FLAGS_AND_ATTRIBUTES,
            FILE_SHARE_READ,
            FILE_SHARE_WRITE,
            OPEN_EXISTING,
        },
        Foundation::{HANDLE, GENERIC_READ, GENERIC_WRITE},
    },
};

pub type WinResult<T> = windows::core::Result<T>;

pub struct DeviceInterfacePath {
    path: String, // technically lossy, but device interface paths *should* be plain ASCII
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

    pub fn try_open(&self) -> WinResult<HANDLE> {
        // `CreateFileW` takes NUL-terminated UTF-16
        let wide: Vec<u16> = self.path.encode_utf16().chain(std::iter::once(0)).collect();

        unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                HANDLE::default(),
            )
        }
    }
}