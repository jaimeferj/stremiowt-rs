//! See README.md: the published crate, except that `DynamicAPI::from_source` loads Cisco's file.

#![allow(non_snake_case)]
#![allow(unpredictable_function_pointer_comparisons)]
#![allow(non_camel_case_types)]
#![allow(non_upper_case_globals)]
#![allow(clippy::all)]

mod error;

/// Generated bindings for OpenH264.
mod generated {
    pub mod fns_libloading;
    pub mod types;
}

use std::os::raw::{c_int, c_long};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub use self::generated::types::*;
use self::generated::fns_libloading::APILoader;
pub use error::Error;

/// Abstraction over `source` or `libloading` APIs.
#[rustfmt::skip]
#[allow(clippy::missing_safety_doc)]
pub trait API {
    unsafe fn WelsCreateSVCEncoder(&self, ppEncoder: *mut *mut ISVCEncoder) -> ::std::os::raw::c_int;
    unsafe fn WelsDestroySVCEncoder(&self, pEncoder: *mut ISVCEncoder);
    unsafe fn WelsGetDecoderCapability(&self, pDecCapability: *mut SDecoderCapability) -> ::std::os::raw::c_int;
    unsafe fn WelsCreateDecoder(&self, ppDecoder: *mut *mut ISVCDecoder) -> ::std::os::raw::c_long;
    unsafe fn WelsDestroyDecoder(&self, pDecoder: *mut ISVCDecoder);
    unsafe fn WelsGetCodecVersion(&self) -> OpenH264Version;
    unsafe fn WelsGetCodecVersionEx(&self, pVersion: *mut OpenH264Version);
}

#[rustfmt::skip]
impl API for APILoader {
    unsafe fn WelsCreateSVCEncoder(&self, ppEncoder: *mut *mut ISVCEncoder) -> c_int { unsafe { APILoader::WelsCreateSVCEncoder(self, ppEncoder) } }
    unsafe fn WelsDestroySVCEncoder(&self, pEncoder: *mut ISVCEncoder) { unsafe { APILoader::WelsDestroySVCEncoder(self, pEncoder) } }
    unsafe fn WelsGetDecoderCapability(&self, pDecCapability: *mut SDecoderCapability) -> c_int { unsafe { APILoader::WelsGetDecoderCapability(self, pDecCapability) } }
    unsafe fn WelsCreateDecoder(&self, ppDecoder: *mut *mut ISVCDecoder) -> c_long { unsafe { APILoader::WelsCreateDecoder(self, ppDecoder) } }
    unsafe fn WelsDestroyDecoder(&self, pDecoder: *mut ISVCDecoder) { unsafe { APILoader::WelsDestroyDecoder(self, pDecoder) } }
    unsafe fn WelsGetCodecVersion(&self) -> OpenH264Version { unsafe { APILoader::WelsGetCodecVersion(self) } }
    unsafe fn WelsGetCodecVersionEx(&self, pVersion: *mut OpenH264Version) { unsafe { APILoader::WelsGetCodecVersionEx(self, pVersion) } }
}
/// Where Cisco's file is, or will be.
static FILE: OnceLock<PathBuf> = OnceLock::new();

/// Only the first call counts. The file may come and go: each new encoder or decoder looks again.
pub fn use_file(path: PathBuf) {
    let _ = FILE.set(path);
}

pub enum DynamicAPI {
    Loaded(APILoader),
    /// It creates nothing, so nobody ever has an encoder or decoder to use with it.
    Missing,
}

impl DynamicAPI {
    /// The name that the library above knows.
    pub fn from_source() -> Self {
        let file = FILE.get().map(|path| Self::from_blob_path(path));
        file.and_then(Result::ok).unwrap_or(Self::Missing)
    }

    /// Fails if it is not one of the files that we know.
    pub fn from_blob_path(path: &Path) -> Result<Self, Error> {
        use sha2::Digest;

        let digest = sha2::Sha256::digest(std::fs::read(path)?);
        let sha256: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        let known = include_str!("blobs/hashes-2.7.0.txt");
        if !known.lines().any(|line| line.split_whitespace().next() == Some(&sha256)) {
            return Err(Error::InvalidHash(sha256));
        }
        Ok(Self::Loaded(unsafe { APILoader::new(path)? }))
    }
}

/// What C++ would answer for a failure.
const FAILED: c_int = 1;

#[rustfmt::skip]
impl API for DynamicAPI {
    unsafe fn WelsCreateSVCEncoder(&self, ppEncoder: *mut *mut ISVCEncoder) -> c_int {
        match self { Self::Loaded(api) => unsafe { api.WelsCreateSVCEncoder(ppEncoder) }, Self::Missing => FAILED }
    }
    unsafe fn WelsDestroySVCEncoder(&self, pEncoder: *mut ISVCEncoder) {
        if let Self::Loaded(api) = self { unsafe { api.WelsDestroySVCEncoder(pEncoder) } }
    }
    unsafe fn WelsGetDecoderCapability(&self, pDecCapability: *mut SDecoderCapability) -> c_int {
        match self { Self::Loaded(api) => unsafe { api.WelsGetDecoderCapability(pDecCapability) }, Self::Missing => FAILED }
    }
    unsafe fn WelsCreateDecoder(&self, ppDecoder: *mut *mut ISVCDecoder) -> c_long {
        match self { Self::Loaded(api) => unsafe { api.WelsCreateDecoder(ppDecoder) }, Self::Missing => FAILED.into() }
    }
    unsafe fn WelsDestroyDecoder(&self, pDecoder: *mut ISVCDecoder) {
        if let Self::Loaded(api) = self { unsafe { api.WelsDestroyDecoder(pDecoder) } }
    }
    unsafe fn WelsGetCodecVersion(&self) -> OpenH264Version {
        match self {
            Self::Loaded(api) => unsafe { api.WelsGetCodecVersion() },
            Self::Missing => OpenH264Version { uMajor: 0, uMinor: 0, uRevision: 0, uReserved: 0 },
        }
    }
    unsafe fn WelsGetCodecVersionEx(&self, pVersion: *mut OpenH264Version) {
        if let Self::Loaded(api) = self { unsafe { api.WelsGetCodecVersionEx(pVersion) } }
    }
}
