//! Two people change the same thing at the same time. This is the rule for each field, for whoever has no scripts. It's the
//! one of `resources/dashboard/meanwhile.js`.

/// A field after someone tried to save it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compared<T> {
    /// What stands in it from now on.
    pub value: T,
    /// What someone else wrote, when both have written something and it's not the same.
    pub theirs: Option<T>,
}

/// What becomes of a field. `base` is what it was when the form opened, `mine` is what was sent, and `theirs` is what it is
/// now.
pub fn compare<T: PartialEq>(base: &T, mine: T, theirs: T) -> Compared<T> {
    let (value, theirs) = if mine == theirs || theirs == *base {
        (mine, None)
    } else if mine == *base {
        (theirs, None)
    } else {
        (mine, Some(theirs))
    };
    Compared { value, theirs }
}

#[cfg(test)]
mod tests {
    use super::compare;

    #[test]
    fn only_what_both_have_written_is_something_to_choose_about() {
        for (base, mine, theirs, value, asked) in [
            ("a", "a", "a", "a", None),
            ("a", "a", "b", "b", None),
            ("a", "b", "a", "b", None),
            ("a", "b", "b", "b", None),
            ("a", "b", "c", "b", Some("c")),
            // An empty field is a value like any other.
            ("", "", "b", "b", None),
            ("", "b", "", "b", None),
            ("a", "", "c", "", Some("c")),
            ("a", "b", "", "b", Some("")),
            ("a", "", "", "", None),
        ] {
            let after = compare(&base, mine, theirs);
            assert_eq!(
                (after.value, after.theirs),
                (value, asked),
                "{base:?} {mine:?} {theirs:?}"
            );
        }
    }
}
