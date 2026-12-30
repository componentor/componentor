//! Things with names, in the order that the file has them. JSON readers usually sort them by name.

use std::fmt;
use std::marker::PhantomData;
use std::ops::Index;

use serde::de::{Deserialize, Deserializer, Error, MapAccess, Visitor};
use serde::ser::{Serialize, Serializer};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InOrder<T>(Vec<(String, T)>);

impl<T> Default for InOrder<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> InOrder<T> {
    pub fn iter(&self) -> impl Iterator<Item = (&String, &T)> {
        self.0.iter().map(|(name, one)| (name, one))
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.iter().map(|(name, _)| name)
    }

    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.iter().map(|(_, one)| one)
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&T> {
        self.iter().find(|(other, _)| *other == name).map(|(_, one)| one)
    }

    #[must_use]
    pub fn contains_key(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// Take in what another version has. Its order counts, and what it doesn't have comes last.
    pub(crate) fn grow(&mut self, other: &Self)
    where
        T: Clone,
    {
        let mut all = other.0.clone();
        all.extend(self.0.drain(..).filter(|(name, _)| !other.contains_key(name)));
        self.0 = all;
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<T> FromIterator<(String, T)> for InOrder<T> {
    fn from_iter<All: IntoIterator<Item = (String, T)>>(all: All) -> Self {
        Self(all.into_iter().collect())
    }
}

impl<T: Serialize> Serialize for InOrder<T> {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_map(self.iter())
    }
}

/// # Panics
///
/// When there is none with this name.
impl<T> Index<&str> for InOrder<T> {
    type Output = T;

    fn index(&self, name: &str) -> &T {
        self.get(name).unwrap_or_else(|| panic!("there is no `{name}`"))
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for InOrder<T> {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Reads<T>(PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for Reads<T> {
            type Value = InOrder<T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut all: A) -> Result<InOrder<T>, A::Error> {
                let mut read = InOrder::default();
                while let Some((name, one)) = all.next_entry::<String, T>()? {
                    if read.get(&name).is_some() {
                        return Err(A::Error::custom(format!("`{}` is there twice", name.escape_debug())));
                    }
                    read.0.push((name, one));
                }
                Ok(read)
            }
        }
        from.deserialize_map(Reads(PhantomData))
    }
}
