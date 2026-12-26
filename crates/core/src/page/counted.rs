//! In tests, how often ids of elements and addresses of links are compared. That says how the work grows with a page, which
//! seconds don't: those are other ones on each computer.

#[cfg(test)]
thread_local! {
    static COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Two were compared.
#[inline]
pub(super) fn compare<T: Ord + ?Sized>(one: &T, other: &T) -> std::cmp::Ordering {
    #[cfg(test)]
    COMPARED.set(COMPARED.get() + 1);
    one.cmp(other)
}

/// How often two were compared on this thread while `doing` something.
#[cfg(test)]
pub(super) fn count<T>(doing: impl FnOnce() -> T) -> (T, usize) {
    let before = COMPARED.get();
    let done = doing();
    (done, COMPARED.get() - before)
}
