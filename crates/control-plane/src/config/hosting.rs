use std::convert::Infallible;
use std::str::FromStr;

use componentor_hosting_wire::Key;
use laravel::config::Section;
use laravel::str::Uuid;

/// Sites that we run for people (record 0011).
#[derive(Debug, Clone, Section)]
pub struct Hosting {
    /// What the program that makes sites proves itself with, as `openssl rand -hex 32` makes it. Without this there is no
    /// hosting: no page says anything about it, and its addresses are like any other that doesn't exist.
    #[env("HOSTING_KEY")]
    pub key: Option<Key>,
    /// The key before this one, while the program doesn't have the new one yet.
    #[env("HOSTING_KEY_BEFORE")]
    pub key_before: Option<Key>,
    /// The IDs of the people who can make sites, with commas between them. The staff pages have a person's ID in their
    /// address. Whoever is taken off the list keeps the sites that are there. `*` is everyone with an account. Only then do the
    /// public pages say that we host sites.
    #[env("HOSTING_PEOPLE")]
    pub people: Option<People>,
    /// How many sites there can be in all. The program has a limit of its own.
    #[env("HOSTING_MOST_SITES", default = 5)]
    pub most_sites: u64,
    /// How many sites an account can have at a time. The deleted ones don't count.
    #[env("HOSTING_SITES_EACH", default = 1)]
    pub sites_each: u64,
    /// How many sites can be made in 24 hours in all, so that nobody fills the server in one night.
    #[env("HOSTING_NEW_A_DAY", default = 50)]
    pub new_a_day: u64,
    /// The address of a site. `{name}` is its name, and `{port}` its port on a developer's computer.
    #[env("HOSTING_SITE_ADDRESS", default = "https://{name}.componentor.app")]
    pub address: String,
}

impl Hosting {
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.key.is_some()
    }

    /// Whether this person is on the list.
    #[must_use]
    pub fn lets(&self, person: Uuid) -> bool {
        self.is_open() && self.people.as_ref().is_some_and(|people| people.has(person))
    }

    /// Whether anybody with an account can make a site.
    #[must_use]
    pub const fn is_for_everyone(&self) -> bool {
        self.is_open() && matches!(self.people, Some(People::Everyone))
    }

    #[must_use]
    pub fn keys(&self) -> Vec<Key> {
        self.key.iter().chain(&self.key_before).cloned().collect()
    }
}

/// Whatever isn't an ID counts as nobody, so a typo never lets anyone in.
#[derive(Debug, Clone)]
pub enum People {
    Everyone,
    These(Vec<Uuid>),
}

impl People {
    fn has(&self, person: Uuid) -> bool {
        match self {
            Self::Everyone => true,
            Self::These(people) => people.contains(&person),
        }
    }
}

impl FromStr for People {
    type Err = Infallible;

    fn from_str(text: &str) -> Result<Self, Infallible> {
        if text.trim() == "*" {
            return Ok(Self::Everyone);
        }
        let ids = text.split(',').filter_map(|id| id.trim().parse().ok());
        Ok(Self::These(ids.collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ids_are_people() {
        let (one, two) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let people: People = format!(" {one},ann, {two},*,").parse().unwrap();
        assert!(people.has(one) && people.has(two) && !people.has(Uuid::nil()));
        assert!(!"".parse::<People>().unwrap().has(one));
        assert!("*".parse::<People>().unwrap().has(one));
    }
}
