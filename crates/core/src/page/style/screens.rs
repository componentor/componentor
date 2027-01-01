//! How wide a window is that counts as a tablet or a phone. It's one thing for the whole site, in its design as
//! `screen.tablet` and `screen.phone`, and everything that changes with the window asks here: the styles of elements, their own
//! CSS, which file of a picture is fetched, and what somebody builds on.

use std::borrow::Cow;

use serde_json::Value as Json;

/// The widths, in pixels, below which a window is a tablet and a phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Screens {
    pub(crate) tablet: u32,
    pub(crate) phone: u32,
}

impl Default for Screens {
    fn default() -> Self {
        Self::USUAL
    }
}

impl Screens {
    /// Those of a site that hasn't chosen any. The CSS of elements is written for these.
    pub(crate) const USUAL: Self = Self {
        tablet: 1_024,
        phone: 768,
    };
    /// The narrowest and the widest that somebody can choose.
    pub(crate) const LIMITS: (u32, u32) = (320, 2_560);

    /// Below which width that of the place `index` in [`WIDTHS`](super::WIDTHS) counts. The first counts on all of them.
    pub(in crate::page) const fn below(self, index: usize) -> Option<u32> {
        match index {
            0 => None,
            1 => Some(self.tablet),
            _ => Some(self.phone),
        }
    }

    /// Say these in what the core tells of the elements, which knows only the usual ones.
    pub fn tell_in(self, catalog: &mut Json) {
        for (index, width) in catalog["widths"].as_array_mut().into_iter().flatten().enumerate() {
            width["below"] = self.below(index).into();
        }
    }

    /// `css` with these in the conditions of its `@media`, where it has the usual ones. The last width before each of them, as in
    /// `max-width: 767px`, is that of these too.
    pub(super) fn put_in(self, css: &str) -> Cow<'_, str> {
        if self == Self::USUAL {
            return css.into();
        }
        let mut parts = css.split("@media");
        let mut all = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            let (condition, rest) = part.split_at(part.find('{').unwrap_or(part.len()));
            all.push_str("@media");
            self.put_in_condition(condition, &mut all);
            all.push_str(rest);
        }
        all.into()
    }

    fn put_in_condition(self, condition: &str, all: &mut String) {
        let is_of_number = |letter: char| letter.is_ascii_digit() || letter == '.';
        let mut rest = condition;
        while let Some(start) = rest.find(is_of_number) {
            let (before, from) = rest.split_at(start);
            let (number, after) = from.split_at(from.find(|letter| !is_of_number(letter)).unwrap_or(from.len()));
            all.push_str(before);
            let usual = Self::USUAL;
            let other = number
                .parse()
                .ok()
                .filter(|_| after.starts_with("px"))
                .and_then(|number| {
                    [(usual.tablet, self.tablet), (usual.phone, self.phone)]
                        .into_iter()
                        .find_map(|(usual, now)| match usual.checked_sub(number)? {
                            less @ (0 | 1) => Some(now - less),
                            _ => None,
                        })
                });
            match other {
                Some(other) => all.push_str(&other.to_string()),
                None => all.push_str(number),
            }
            rest = after;
        }
        all.push_str(rest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_css_of_elements_changes_where_the_site_does() {
        let screens = Screens {
            tablet: 1_025,
            phone: 700,
        };
        for (css, is) in [
            (
                "a{width:1024px}@media (width>=1024px){a{width:768px}}",
                "a{width:1024px}@media (width>=1025px){a{width:768px}}",
            ),
            (
                "@media (768px<=width<1024px){a{b:c}}",
                "@media (700px<=width<1025px){a{b:c}}",
            ),
            ("@media (max-width:767px){a{b:c}}", "@media (max-width:699px){a{b:c}}"),
            (
                "@media (width<11024px) and (width<1024.5px){a{b:c}}",
                "@media (width<11024px) and (width<1024.5px){a{b:c}}",
            ),
            ("@media print{a{b:c}}", "@media print{a{b:c}}"),
        ] {
            assert_eq!(screens.put_in(css), is);
            assert_eq!(Screens::USUAL.put_in(css), css);
        }
    }
}
