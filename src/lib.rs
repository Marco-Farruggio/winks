//! Windows Kernel Streaming

pub mod data_range;
pub mod enumerate;
pub mod formats;
pub mod filter;
pub mod driver;
pub mod stream;
pub mod errors;
pub mod pin;

macro_rules! size {
    ($($t:ty),+ as $cast:ty) => {
        (size!($($t),+)) as $cast
    };
    ($t:ty) => { std::mem::size_of::<$t>() };
    ($t:ty, $($rest:ty),+) => {
        std::mem::size_of::<$t>() + size!($($rest),+)
    };
}

pub(crate) use size;