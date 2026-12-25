//! What a picture took goes back to the computer. In a program of its own with one test, because what others have freed
//! before is used again first.
#![cfg(all(target_os = "linux", target_env = "gnu"))]
#![allow(unsafe_code)]

use std::hint::black_box;

use componentor_pictures::{Limits, make};

/// Whether the system gave this piece by itself, and gets it back when it's freed.
fn is_by_itself(piece: &[u8]) -> bool {
    // SAFETY: the allocator keeps the size of each piece in front of it, and the second bit says this.
    let size = unsafe { piece.as_ptr().cast::<usize>().sub(1).read_unaligned() };
    size & 2 != 0
}

#[test]
fn a_large_piece_is_given_back_also_after_a_larger_one() {
    // Any file will do, also a broken one.
    make(b"\x89PNG\r\n\x1a\n", &Limits::default()).unwrap_err();
    for size in [30_000_000, 20_000_000, 10_000_000, 5_000_000] {
        assert!(is_by_itself(black_box(&vec![1_u8; size])), "{size}");
    }
    assert!(!is_by_itself(black_box(&vec![1_u8; 1_000])));
}
