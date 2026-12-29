//! The browser's own random numbers.

use componentor_core::Result;
use componentor_core::ports::Rng;

#[cfg(target_family = "wasm")]
#[link(wasm_import_module = "browser")]
unsafe extern "C" {
    /// `crypto.getRandomValues` on this part of the memory.
    fn random(at: *mut u8, length: usize);
}

/// New ids come from here.
#[derive(Debug, Clone, Copy)]
pub struct Browser;

impl Rng for Browser {
    #[cfg(target_family = "wasm")]
    fn fill_bytes(&self, buffer: &mut [u8]) -> Result<()> {
        // SAFETY: the script writes in this part of the memory and nowhere else, and is done when it returns.
        unsafe { random(buffer.as_mut_ptr(), buffer.len()) };
        Ok(())
    }

    /// The tests run outside a browser. Whatever isn't one says so instead of giving numbers that anyone can guess.
    #[cfg(not(target_family = "wasm"))]
    fn fill_bytes(&self, _: &mut [u8]) -> Result<()> {
        Err(componentor_core::Error::Port {
            port: "random",
            message: "there's no browser here".into(),
        })
    }
}
