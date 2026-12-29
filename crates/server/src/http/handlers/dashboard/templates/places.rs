//! Where templates are, in plain words: what the rules of one say, what visitors see where, and why (record 0005, decision 23).

use std::collections::{BTreeMap, BTreeSet};

use componentor_core::content::template::{self, Because, On, Part, Rule, Spot};
use componentor_core::content::{Post, language, post_type};
use componentor_core::visitors::Visitors;
use componentor_core::{Error, Id, LanguageTag};
use fluent_bundle::FluentArgs;
use serde_json::{Map, Value as Json};

use super::super::content::{Desk, name_of};
use super::super::visit::Visit;

/// A page in a language.
type Place = (Spot, LanguageTag);

/// The kinds of pages that visitors can see, with every one that a rule names. What holds for these holds for all there are.
///
/// "Front page" is one of them, whatever is there. In a language where that is a page, the newest posts are another.
pub struct Places {
    /// The page that somebody chose as the front page, where it's published.
    chosen: BTreeMap<LanguageTag, Id>,
    spots: Vec<(Spot, String)>,
    /// The main one first.
    pub languages: Vec<(LanguageTag, String)>,
    /// What each type is called.
    types: BTreeMap<String, String>,
    /// The type and the title of each entry that is named.
    entries: BTreeMap<Id, (String, String)>,
    main: LanguageTag,
}

/// What visitors see at one place, for the table: the ids of the templates, in the order of the columns.
#[derive(Debug, serde::Serialize)]
pub struct Line {
    place: String,
    parts: Vec<Option<String>>,
}

impl Places {
    /// Those that the rules in these fields are about, and the usual ones.
    pub async fn of(
        visit: &Visit,
        desk: &Desk,
        fields: impl Iterator<Item = &Map<String, Json>>,
    ) -> laravel::Result<Self> {
        let named: BTreeSet<Id> = fields
            .flat_map(Rule::all)
            .filter_map(|rule| match rule.on {
                On::Entry(group) => Some(group),
                _ => None,
            })
            .collect();
        let main = language::main(desk.storage()).await?;
        let mut languages: Vec<_> = language::list(desk.storage())
            .await?
            .into_iter()
            .map(|language| (language.tag, language.name))
            .collect();
        languages.sort_by_key(|(tag, _)| *tag != main);
        let mut types = Vec::new();
        for ty in post_type::list(desk.storage()).await?.iter().filter(|ty| !ty.hidden) {
            types.push((ty.name.clone(), name_of(visit, ty)?));
        }
        let visitors = Visitors::new(desk.storage(), desk.elements().clone())
            .await?
            .ok_or(Error::NotFound)?;
        let entries = if named.is_empty() {
            BTreeMap::new()
        } else {
            visitors.named(named, &main).await?
        };
        let chosen: BTreeMap<_, _> = visitors
            .front_choice()
            .page()
            .into_iter()
            .flat_map(|group| languages.iter().map(move |(tag, _)| (tag.clone(), group)))
            .filter(|(tag, _)| visitors.front_page(tag).is_some())
            .collect();
        let mut spots = vec![(Spot::Front, visit.text("place-front")?)];
        if !chosen.is_empty() {
            spots.push((Spot::Posts, visit.text("place-posts")?));
        }
        for (ty, name) in &types {
            spots.push((Spot::Entry(ty.clone(), None), name.clone()));
        }
        for (group, (ty, title)) in &entries {
            spots.push((Spot::Entry(ty.clone(), Some(*group)), titled(visit, title)?));
        }
        spots.push((Spot::NotFound, visit.text("place-not-found")?));
        Ok(Self {
            chosen,
            spots,
            languages,
            types: types.into_iter().collect(),
            entries,
            main,
        })
    }

    /// What is there in this language, for the rules. `None` when there's no such page, or when it's another one of these.
    fn at(&self, spot: &Spot, tag: &LanguageTag) -> Option<Spot> {
        let chosen = self.chosen.get(tag).copied();
        match (spot, chosen) {
            (Spot::Front, Some(group)) => Some(Spot::Chosen(group)),
            (Spot::Posts, None) => None,
            (Spot::Entry(_, Some(group)), Some(front)) if *group == front => None,
            _ => Some(spot.clone()),
        }
    }

    /// All of them in every language, each with what is there.
    fn all(&self) -> Vec<(Place, Spot)> {
        let all = self
            .spots
            .iter()
            .flat_map(|(spot, _)| self.languages.iter().map(move |(tag, _)| (spot, tag)));
        all.filter_map(|(spot, tag)| Some(((spot.clone(), tag.clone()), self.at(spot, tag)?)))
            .collect()
    }

    /// What visitors see where, of these published templates.
    pub fn seen(&self, live: &[Post]) -> BTreeMap<(Part, Spot, LanguageTag), Id> {
        let all = self.all();
        let pages: Vec<Place> = all
            .iter()
            .map(|((_, tag), there)| (there.clone(), tag.clone()))
            .collect();
        let mut seen = BTreeMap::new();
        for part in Part::ALL {
            let found = template::seen(live, part, &pages, &self.main);
            for (((spot, tag), _), page) in all.iter().zip(&pages) {
                if let Some(id) = found.get(page) {
                    seen.insert((part, spot.clone(), tag.clone()), *id);
                }
            }
        }
        seen
    }

    /// Where another one is seen in the place of the template `id`: which one, why, and where.
    pub fn instead_of(&self, live: &[Post], id: Id) -> Vec<(Id, Because, Vec<Place>)> {
        let mut found: BTreeMap<(Id, Because), Vec<Place>> = BTreeMap::new();
        for (place, there) in self.all() {
            if let Some(instead) = template::instead_of(live, id, &there, &place.1, &self.main) {
                found.entry(instead).or_default().push(place);
            }
        }
        found.into_iter().map(|((id, why), places)| (id, why, places)).collect()
    }

    /// What each entry in these rules is called, by what they say.
    pub fn titles(&self, rules: &[Rule]) -> BTreeMap<String, String> {
        let named = rules.iter().filter_map(|rule| match rule.on {
            On::Entry(group) => Some((group.to_string(), self.entries.get(&group)?.1.clone())),
            _ => None,
        });
        named.collect()
    }

    /// These places in words: "Front page, Posts, About us (Norwegian)".
    pub fn names(&self, places: &[Place]) -> String {
        let mut names = Vec::new();
        for (spot, name) in &self.spots {
            let tags: Vec<_> = self
                .languages
                .iter()
                .filter(|(tag, _)| places.contains(&(spot.clone(), tag.clone())))
                .map(|(_, language)| language.as_str())
                .collect();
            let there = self.languages.iter().filter(|(tag, _)| self.at(spot, tag).is_some());
            if tags.is_empty() {
                continue;
            }
            if tags.len() == there.count() {
                names.push(name.clone());
            } else {
                names.push(format!("{name} ({})", tags.join(", ")));
            }
        }
        names.join(", ")
    }

    /// The table of what is seen where. A language has a line of its own where it isn't as the main one.
    pub fn table(&self, visit: &Visit, live: &[Post]) -> laravel::Result<Vec<Line>> {
        let seen = self.seen(live);
        let versions: BTreeMap<Id, Id> = live.iter().map(|post| (post.id, post.translation_group)).collect();
        let at = |spot: &Spot, tag: &LanguageTag| -> Vec<Option<Id>> {
            let main = match self.at(spot, tag) {
                Some(Spot::Entry(..) | Spot::Chosen(_)) => Part::Single,
                Some(Spot::NotFound) => Part::NotFound,
                _ => Part::List,
            };
            [Part::Header, main, Part::Footer]
                .map(|part| seen.get(&(part, spot.clone(), tag.clone())).copied())
                .into()
        };
        // Two versions of one template are the same here.
        let groups = |ids: &[Option<Id>]| -> Vec<Option<Id>> {
            ids.iter()
                .map(|id| id.and_then(|id| versions.get(&id).copied()))
                .collect()
        };
        let mut lines = Vec::new();
        for (spot, name) in &self.spots {
            let usual = at(spot, &self.main);
            let is_in_main = self.at(spot, &self.main).is_some();
            for (tag, language) in &self.languages {
                if self.at(spot, tag).is_none() {
                    continue;
                }
                let here = at(spot, tag);
                let is_main = *tag == self.main;
                if is_main || !is_in_main || groups(&here) != groups(&usual) {
                    lines.push(Line {
                        place: if is_main {
                            name.clone()
                        } else {
                            let args =
                                FluentArgs::from_iter([("place", name.as_str()), ("language", language.as_str())]);
                            visit.text_with("place-in", &args)?
                        },
                        parts: here.into_iter().map(|id| id.map(|id| id.to_string())).collect(),
                    });
                }
            }
        }
        Ok(lines)
    }

    /// What the rules of a template say, in words.
    pub fn say(&self, visit: &Visit, part: Part, fields: &Map<String, Json>) -> laravel::Result<String> {
        let rules = Rule::all(fields);
        let names = |is_there: bool, of_language: bool| -> laravel::Result<Vec<String>> {
            let ours = rules.iter().filter(|rule| rule.is_there == is_there);
            let ours = ours.filter(|rule| matches!(rule.on, On::Language(_)) == of_language);
            ours.map(|rule| self.name(visit, &rule.on)).collect()
        };
        let mut says = Vec::new();
        let (there, not) = (names(true, false)?, names(false, false)?);
        let mut say = |name: &str, all: &[String]| -> laravel::Result<()> {
            if !all.is_empty() {
                let args = FluentArgs::from_iter([("places", all.join(", "))]);
                says.push(visit.text_with(name, &args)?);
            }
            Ok(())
        };
        // The newest posts and the one for nothing found are only one place each.
        if matches!(part, Part::Header | Part::Footer | Part::Single) {
            say("template-where-on", &there)?;
            say("template-where-not", &not)?;
        }
        say("template-where-only-in", &names(true, true)?)?;
        say("template-where-not-in", &names(false, true)?)?;
        if there.is_empty() {
            match part {
                Part::Header | Part::Footer => says.insert(0, visit.text("template-where-all")?),
                Part::Single => says.insert(0, visit.text("template-where-all-single")?),
                Part::List | Part::NotFound => {}
            }
        }
        Ok(says.join(" "))
    }

    fn name(&self, visit: &Visit, on: &On) -> laravel::Result<String> {
        match on {
            On::Site => visit.text("place-site"),
            On::Front => visit.text("place-front"),
            On::NotFound => visit.text("place-not-found"),
            On::Type(ty) => Ok(self.types.get(ty).unwrap_or(ty).clone()),
            On::Entry(group) => match self.entries.get(group) {
                Some((_, title)) => titled(visit, title),
                None => visit.text("place-gone"),
            },
            On::Language(tag) => {
                let found = self.languages.iter().find(|(known, _)| known == tag);
                Ok(found.map_or_else(|| tag.to_string(), |(_, name)| name.clone()))
            }
        }
    }
}

fn titled(visit: &Visit, title: &str) -> laravel::Result<String> {
    if title.trim().is_empty() {
        visit.text("no-title")
    } else {
        visit.text_with("place-entry", &FluentArgs::from_iter([("title", title)]))
    }
}
