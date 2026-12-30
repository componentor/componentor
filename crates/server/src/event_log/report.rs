//! The Event log for a report to us, which may end up on the open internet (record 0008, Decision 19).
//!
//! It has the version and what kind of things happened, but no content, no names and no addresses. People, tools,
//! entries and pictures get numbers in the order they come. The numbers mean nothing outside the one report, so two
//! reports can't be put together. It's in English whatever the reader's language, because we read it.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::Hash;

use componentor_core::access::Action;
use componentor_core::ports::StoredChange;
use componentor_core::{ActorKind, Id, Kind};
use componentor_migrations::Release;
use laravel::db;
use laravel::str::Uuid;

use super::{Asked, Event, Place, read};
use crate::changes::id;
use crate::contact::VERSION;

/// How many events it has at most.
pub const MOST: usize = 200;

/// A text that is safe to share, and how many events are in it.
pub async fn make() -> laravel::Result<(String, usize)> {
    let mut events = Vec::new();
    let mut at = Place::Newest;
    while events.len() < MOST {
        let page = read(&Asked { at, ..Asked::default() }).await?;
        events.extend(page.events);
        let Some(older) = page.older else { break };
        at = Place::Before(older);
    }
    events.truncate(MOST);
    let mut text = format!(
        "Componentor {VERSION}\nDatabase: {}\nSystem: {} {}\n\nEvents, the newest first, in UTC:\n",
        db::default_connection()?.driver_name(),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    let mut lines = Lines::default();
    for event in &events {
        writeln!(text, "{}  {}", moment(event), lines.of(event))?;
    }
    Ok((text, events.len()))
}

fn moment(event: &Event) -> String {
    let millis = event.at().unix_millis();
    laravel::time::Timestamp::from_second(millis.div_euclid(1_000)).map_or_else(|_| "?".into(), |at| at.to_string())
}

/// Gives each thing a number the first time it comes.
struct Numbers<T>(HashMap<T, usize>);

impl<T> Default for Numbers<T> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<T: Eq + Hash> Numbers<T> {
    fn of(&mut self, one: T) -> usize {
        let next = self.0.len() + 1;
        *self.0.entry(one).or_insert(next)
    }
}

#[derive(Default)]
struct Lines {
    people: Numbers<Id>,
    tools: Numbers<String>,
    things: HashMap<&'static str, Numbers<Id>>,
}

impl Lines {
    fn of(&mut self, event: &Event) -> String {
        match event {
            Event::Changed(StoredChange { event, .. }) => {
                let actor = &event.actor;
                let who = match actor.kind {
                    ActorKind::User => match actor.id.as_ref().and_then(|id| id.parse().ok()) {
                        Some(person) => self.person(person),
                        None => "someone".into(),
                    },
                    _ => self.tool(actor.tool.as_deref(), actor.acts_for),
                };
                let kind = match event.kind {
                    Kind::Media => "picture",
                    Kind::PostType => "content type",
                    Kind::Menu | Kind::MenuLocation => "menu",
                    Kind::IconSet | Kind::Icon => "icon set",
                    _ => "entry",
                };
                let did = plain(event.action.as_deref().unwrap_or("edit"));
                format!("{who}  {did}  {}", self.thing(kind, event.entity_id))
            }
            Event::Audited(line) => {
                let mut said = format!("{}  {}", self.person(id(line.person_id)), plain(&line.action));
                if let Some(with) = &line.provider {
                    said += &format!(" ({})", plain(with));
                }
                if let Some(target) = line.target_id {
                    let target = id(target);
                    said += "  ";
                    said += &if super::is_about_a_user(line) {
                        self.person(target)
                    } else if super::is_about_a_plugin(line) {
                        // Which one can say whose site it is.
                        self.thing("change of a plugin", target)
                    } else {
                        self.thing("connection", target)
                    };
                }
                said
            }
            Event::Refused(refused) => {
                let person = id(refused.person_id);
                let who = if refused.is_by_ai() {
                    self.tool(refused.tool.as_deref(), Some(person))
                } else {
                    self.person(person)
                };
                let mut said = format!("{who}  refused: {}", plain(&refused.action));
                if let Some(entry) = refused.entry_id {
                    let is_one = |actions: &[Action]| actions.iter().any(|action| action.as_str() == refused.action);
                    let kind = match () {
                        () if is_one(&Action::PICTURES) => "picture",
                        () if is_one(&Action::MENUS) => "menu",
                        () if is_one(&Action::ICONS) => "icon set",
                        () => "entry",
                    };
                    said += &format!("  {}", self.thing(kind, id(entry)));
                }
                if refused.times > 1 {
                    said += &format!("  {} times", refused.times);
                }
                said
            }
        }
    }

    fn person(&mut self, person: Id) -> String {
        if person == id(Uuid::nil()) {
            return "the server".into();
        }
        format!("person {}", self.people.of(person))
    }

    /// A tool chooses its own name, so that is left out too.
    fn tool(&mut self, name: Option<&str>, acts_for: Option<Id>) -> String {
        let tool = format!("AI tool {}", self.tools.of(name.unwrap_or_default().to_owned()));
        match acts_for {
            Some(person) => format!("{tool} for {}", self.person(person)),
            None => tool,
        }
    }

    fn thing(&mut self, kind: &'static str, one: Id) -> String {
        format!("{kind} {}", self.things.entry(kind).or_default().of(one))
    }
}

/// One of our own words for what happened, or a version. A database that somebody else has written in could have anything
/// there.
fn plain(word: &str) -> &str {
    if word.parse::<Release>().is_ok() {
        return word;
    }
    let is_ours = word.len() <= 40
        && word
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte == b'_' || byte == b'-');
    if is_ours { word } else { "something else" }
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn only_our_own_words_get_through() {
        assert_eq!(plain("recovery_code_used"), "recovery_code_used");
        assert_eq!(plain("0.12.3"), "0.12.3");
        for other in [
            "Ann Berg",
            "ann@a.example",
            "a.example",
            "https://a",
            "a b",
            &"a".repeat(41),
        ] {
            assert_eq!(plain(other), "something else");
        }
    }
}
