use std::ffi::{CStr, c_char, c_int};

unsafe extern "C" {
    /// Apple has called it outdated since macOS 10.8, and may remove it. Then the limits still stand (Decision 2).
    fn sandbox_init(profile: *const c_char, flags: u64, error: *mut *mut c_char) -> c_int;
}

/// `kSBXProfilePureComputation` in Apple's `sandbox.h`: no files, no network, no programs and no services.
const PURE_COMPUTATION: &CStr = c"pure-computation";
/// The profile is a name, and not a text with rules, which Apple doesn't describe.
const SANDBOX_NAMED: u64 = 1;

pub fn sandbox() -> Result<String, String> {
    let mut error = std::ptr::null_mut();
    // SAFETY: both texts end with a zero, and the system makes the second. It's never given back, because this happens
    // once.
    unsafe {
        if sandbox_init(PURE_COMPUTATION.as_ptr(), SANDBOX_NAMED, &raw mut error) == 0 {
            Ok(String::new())
        } else if error.is_null() {
            Err("no reason given".to_owned())
        } else {
            Err(CStr::from_ptr(error).to_string_lossy().into_owned())
        }
    }
}
