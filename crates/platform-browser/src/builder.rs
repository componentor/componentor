//! A page that somebody is working on. Whatever changes it, by dragging, in the panel or as text, goes the same way.
//!
//! | Question | Answer |
//! |---|---|
//! | `open`: `page`, `language`, `pictures`, `design`, `speaks`, `packs`, `site`, `given`, `no_css` | What the page is, as below. `speaks` is the language of whoever works, who may write no CSS with `no_css`, `packs` has the elements of plugins, `site` what a page can show of the site it's on, and `given` what it can show of its entry and of others |
//! | `know`: `icons` | Icons of the site's own, as they are now. Each `drawn`, by its id, and whether the page `is_different` with them |
//! | `design`: `now`, `changes`, `pictures` | The `css`, `tokens`, `styles` and `fonts` of the site's design with these changes, which is what `show` uses then. `faces` has the rules for its fonts, `own` the CSS that somebody wrote for the site, and `lacks` the pictures in that which nobody has said anything about |
//! | `wear`: `blocks`, `text`, `key`, `about` | The same as `edit`: these elements get the look of the first element in the text. CSS that somebody wrote doesn't come along |
//! | `edit`: `edits` as the API takes them, `key`, `about` | The same, and `inserted`. Nothing is done if one can't be |
//! | `undo`, `redo` | The same, and `about`, or `clashed` when somebody else has changed it since |
//! | `take`: `page`, `pictures` | The same. This is what the site has now, and nobody's step |
//! | `give`: `given`, `pictures` | The same. This is what is in the lists that it said it `wants` |
//! | `show` | What to show again since the last time, with the id of each element in `data-block`. `wanted` has the elements that only the site knows all of, by a key, as `asks`, and which show an example until then |
//! | `give_from_plugins`: `given`, `pictures` | Nothing. What the site gives those elements, by the same keys, or `null` when it has nothing, and the pictures in it. `show` then shows it |
//! | `text`: `is_held` | The page as `text`, and the `lines` of each element. It's what `write` compares with when it's held |
//! | `hold`: `page`, `text` | The page that a field shows from an earlier time, or that a `text` was begun from |
//! | `write`: `text`, `key` | The page as somebody has written it, or `error` with its `line`. `held` is the text as the page has it, and `over` what they changed that others have changed since |
//! | `read`: `text` | The elements in a text, as `blocks`, for one that is put on the page, and `without_css` when it had CSS that whoever works here may not write |
//! | `steps`: `from`, `to`, `most` | The `edits` from one page to another, and the `page` after the first of them |
//! | `merge`: `base`, `mine`, `theirs` | The `page` with what both did, and what isn't on it or is somewhere else, as below |
//! | `put_back`: `from`, `blocks` | The same as `edit`: elements of the page `from` that somebody has taken away |
//! | `sample`: `blocks` or `text` | How something looks that isn't on the page: its `html` and `css`, and the `blocks` |
//! | `elements`: `language`, `part` | Everything a page can be made of, with names, and the `sections` that are made already: those for a header or a footer when that is the `part` |
//!
//! What the page is: `page` as it's stored, `reminders` of what people who listen to it would miss, `undo` and `redo` when
//! there's something to do that to, `wants`, the lists that nobody has said yet what is in, and `is_text_old` when it's no longer what the text says that is held. What can't be done
//! is answered with `error`, in the words of the server or in the `language` that it says.
//!
//! When two people's changes are put together, `left_out` has the elements whose change isn't on the page, because somebody
//! took them away, and `elsewhere` those that are in something else than where they were put.

use componentor_core::content::template::Part;
use componentor_core::design::Design;
use std::collections::{BTreeMap, BTreeSet};

use componentor_core::page::{
    BlockId, Edit, Element, Elements, EntryList, Folder, FromPlugins, Given, Icons, Lines, Look, Page, Pictures,
    Reminder, Site, Values, Wanted, mistake_in, ready_parts, ready_sections,
};
use componentor_core::ports::Rng;
use componentor_core::{Error, Result};
use serde_json::{Map, Value as Json, json};

use crate::history::{History, Turned};
use crate::merge::{self, Merged};
use crate::random::Browser;

/// What to say to whoever may write no CSS and does. The site would refuse it, and nothing after it would be saved.
const MAY_NOT_WRITE_CSS: &str = "only administrators can write CSS here";
/// The most edits that go in one request to the site.
const MOST_EDITS: usize = 500;

/// The page, what is known about it, and what was done to it.
#[derive(Debug, Default)]
pub struct Builder {
    /// What a page can be made of here: our own, and those of the site's plugins.
    elements: Elements,
    page: Page,
    language: String,
    pictures: Pictures,
    /// The icons of the site's own that anything here can show.
    icons: Icons,
    history: History,
    /// The page that is on the screen, and its CSS.
    shown: Option<(Page, String)>,
    /// The page that the text says, for whoever has it open.
    text: Page,
    /// The design of the site, with what somebody is trying out.
    design: Design,
    /// The language of whoever works here, which can be another one than that of the page.
    speaks: String,
    /// What the page can show of the site around it.
    site: Site,
    /// What it can show of its entry and of others.
    given: Given,
    /// Whether whoever works here may write no CSS. What the page has already stays, and can be copied within it.
    no_css: bool,
    /// Whether more of that came since the page was shown.
    is_given: bool,
    /// What plugins have given its elements.
    from_plugins: FromPlugins,
    /// What the site was asked for, by its key, and hasn't answered.
    waiting: BTreeMap<String, Wanted>,
    /// What it has answered.
    answered: BTreeSet<String>,
}

impl Builder {
    /// Do what `question` asks, and say what became of it.
    pub fn answer(&mut self, question: &[u8]) -> Json {
        let read = serde_json::from_slice(question).map_err(|_| Error::Invalid("this isn't JSON".into()));
        read.and_then(|question: Json| self.act(&question, &Browser))
            .unwrap_or_else(|error| explained(&error, &self.speaks))
    }

    pub(crate) fn act(&mut self, question: &Json, rng: &impl Rng) -> Result<Json> {
        let words = |name: &str| question[name].as_str();
        match words("do") {
            Some("open") => {
                let elements = with_packs(&question["packs"]);
                let page = page_in(question, "page", &elements)?;
                *self = Self {
                    elements,
                    text: page.clone(),
                    page,
                    language: words("language").unwrap_or("en").to_owned(),
                    pictures: Pictures::from_json(&question["pictures"]),
                    design: Design::from_stored(&question["design"]),
                    speaks: words("speaks").unwrap_or("en").to_owned(),
                    site: Site::from_json(&question["site"]),
                    given: Given::from_json(&question["given"]),
                    no_css: question["no_css"] == true,
                    from_plugins: FromPlugins::or_examples(),
                    ..Self::default()
                };
                Ok(self.now())
            }
            Some("know") => {
                let icons = Icons::from_json(&question["icons"]);
                let drawn: Map<_, _> = icons
                    .drawn("choose")
                    .map(|(id, html)| (id.to_string(), html.into()))
                    .collect();
                let new = self.icons.extend(icons);
                let is_different = self.page.own_icons().any(|icon| new.contains(&icon));
                if is_different {
                    // What is on the screen was made without knowing this.
                    self.shown = None;
                }
                Ok(json!({ "drawn": drawn, "is_different": is_different }))
            }
            Some("edit") => {
                let edits = question["edits"].as_array().map(Vec::as_slice).unwrap_or_default();
                let edits = edits.iter().map(read).collect::<Result<Vec<_>>>()?;
                self.pictures.extend(Pictures::from_json(&question["pictures"]));
                let edited = self.page.edited(&edits, rng)?;
                self.become_mine(edited.page, question);
                let mut now = self.now();
                now["inserted"] = edited.inserted.iter().map(|id| id.as_str()).collect();
                Ok(now)
            }
            Some("wear") => self.wear(question, rng),
            Some("design") => {
                self.pictures.extend(Pictures::from_json(&question["pictures"]));
                let now = Design::from_stored(&question["now"]);
                self.design = match &question["changes"] {
                    Json::Null => now,
                    changes => now.changed(changes)?,
                };
                let address_of = |id| self.pictures.address(id);
                let own = self.design.own_css(&address_of).map(|(css, _)| css);
                let lacks = self
                    .design
                    .pictures()
                    .into_iter()
                    .filter(|id| address_of(*id).is_none());
                Ok(json!({
                    "faces": self.design.all_faces(), "own": own.unwrap_or_default(), "fonts": self.design.fonts().view(),
                    "lacks": lacks.map(|id| id.to_string()).collect::<Json>(),
                    "css": self.design.to_css(), "tokens": self.design.tokens(), "styles": self.design.styles().to_json(),
                    "changed": self.design.to_json(),
                }))
            }
            Some("undo") => {
                let turned = self.history.undo(&self.page)?;
                Ok(self.turned(turned))
            }
            Some("redo") => {
                let turned = self.history.redo(&self.page)?;
                Ok(self.turned(turned))
            }
            Some("take") => {
                self.pictures.extend(Pictures::from_json(&question["pictures"]));
                self.page = page_in(question, "page", &self.elements)?;
                Ok(self.now())
            }
            Some("give") => {
                self.pictures.extend(Pictures::from_json(&question["pictures"]));
                self.given.lists.extend(Given::from_json(&question["given"]).lists);
                self.is_given = true;
                Ok(self.now())
            }
            Some("show") => Ok(self.show(question["all"] == true)),
            Some("give_from_plugins") => {
                let pictures = Pictures::from_json(&question["pictures"]);
                self.from_plugins.pictures.extend(pictures);
                self.give_from_plugins(&question["given"]);
                Ok(json!({}))
            }
            Some("text") => {
                if question["is_held"] == true {
                    self.text = self.page.clone();
                }
                let (text, lines) = self.page.to_text_and_lines();
                Ok(json!({ "text": text, "lines": lines_to_json(&lines) }))
            }
            Some("hold") => {
                self.text = page_in(question, "page", &self.elements)?;
                let (text, lines) = self.text.to_text_and_lines();
                Ok(json!({ "text": text, "lines": lines_to_json(&lines) }))
            }
            Some("write") => self.write(question, rng),
            Some("read") => {
                let page = Page::from_new_text(words("text").unwrap_or_default(), &self.elements, rng)?;
                // It can be from another site, with other colors.
                let (page, without) = self.without_css(page.for_design(&self.design));
                Ok(json!({ "blocks": page.to_json()["root"], "without_css": without }))
            }
            Some("steps") => steps(question, &self.elements, rng),
            Some("merge") => {
                let [base, mine, theirs] =
                    ["base", "mine", "theirs"].map(|name| page_in(question, name, &self.elements));
                let merged = merged(&base?, &mine?, &theirs?, rng)?;
                let mut answer = json!({ "page": merged.page.to_json() });
                say_merged(&mut answer, &merged);
                Ok(answer)
            }
            Some("put_back") => {
                let from = page_in(question, "from", &self.elements)?;
                let ids = question["blocks"].as_array().into_iter().flatten();
                let ids = ids
                    .filter_map(Json::as_str)
                    .map(str::parse)
                    .collect::<Result<Vec<_>>>()?;
                let merged = merge::put_back(&self.page, &from, &ids, rng)?;
                self.become_mine(merged.page.clone(), question);
                let mut now = self.now();
                say_merged(&mut now, &merged);
                Ok(now)
            }
            Some("sample") => self.sample(question, rng),
            Some("elements") => {
                let language = words("language").unwrap_or("en");
                // What is put on the page is in the language of the page, whoever does it.
                let mut all = self.elements.catalog(language, &self.language);
                for one in all["elements"].as_array_mut().into_iter().flatten() {
                    let from_plugin = one["type"].as_str().filter(|_| one["from"].is_string());
                    let text = from_plugin.map(|ty| self.elements.example_as_text(ty, &self.language, rng));
                    if let Some(Ok(text)) = text {
                        one["as_text"] = text.into();
                    }
                }
                all["sections"] = match words("part").and_then(Part::find) {
                    Some(part) => ready_parts(part, language, &self.language, &self.site),
                    None => ready_sections(language, &self.language),
                };
                Ok(all)
            }
            _ => Err(Error::Invalid("nobody knows this question".into())),
        }
    }

    fn now(&self) -> Json {
        let (undo, redo) = self.history.has();
        let reminders = self.page.reminders();
        json!({
            "page": self.page.to_json(),
            "reminders": reminders.iter().map(Reminder::to_json).collect::<Json>(),
            "undo": undo,
            "redo": redo,
            "is_text_old": self.page != self.text,
            "wants": self.page.lists().iter().filter(|list| !self.given.lists.contains_key(&list.key()))
                .map(EntryList::to_json).collect::<Json>(),
            // Pictures that somebody has written the id of, and that nobody has said anything about yet.
            "unseen": self.page.picture_ids().filter(|id| self.pictures.get(*id).is_none()).map(|id| id.to_string())
                .collect::<BTreeSet<_>>(),
        })
    }

    fn sample(&self, question: &Json, rng: &impl Rng) -> Result<Json> {
        let page = match question["text"].as_str() {
            // Only what is made already is put on a page this way, and its texts say what to write there.
            Some(text) => {
                let page = Page::from_new_text(text, &self.elements, rng)?;
                if question["is_ready"] == true {
                    page
                } else {
                    page.as_examples()
                }
            }
            None => Page::from_new_json(&json!({ "root": question["blocks"] }), &self.elements, rng)?,
        };
        // A list shows what is in it, or something made up while nobody knows. So does what fills itself in: something that is
        // dragged would be nothing to look at when this entry has none of it, or when it's of a row.
        let mut given = self.given.clone();
        if let Some(example) = &self.given.example {
            // First what is in the lists on the page.
            let listed = self.given.lists.values().flat_map(|listed| listed.entries.first());
            let own = given.entry.take().unwrap_or_default();
            let entry = listed.fold(own, Values::or).or(example);
            given.row = Some(entry.any_row());
            given.entry = Some(entry);
        }
        for list in page.lists() {
            let listed = given.lists.entry(list.key()).or_default();
            if let Some(example) = self.given.example.as_ref().filter(|_| listed.entries.is_empty()) {
                listed.entries = vec![example.clone(); list.number.min(6) as usize];
            }
        }
        let examples = FromPlugins::or_examples();
        let shown = page.render(&Look {
            language: &self.language,
            stop: None,
            icons: &self.icons,
            styles: self.design.styles(),
            site: &self.site,
            from_plugins: &examples,
            given: &given,
            ..Look::plain(&self.pictures)
        });
        Ok(json!({ "html": shown.html, "css": shown.css, "blocks": page.to_json()["root"] }))
    }

    /// Give elements the look of the first element in a text, as far as each of them can have it. What was chosen for
    /// their own look goes, and what people call them stays.
    fn wear(&mut self, question: &Json, rng: &impl Rng) -> Result<Json> {
        let text = question["text"].as_str().unwrap_or_default();
        let from = Page::from_new_text(text, &self.elements, rng)?.for_design(&self.design);
        let ids = question["blocks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Json::as_str);
        let ids = ids.map(str::parse).collect::<Result<Vec<BlockId>>>()?;
        let edits: Vec<Edit> = match from.root().first() {
            Some(like) => ids
                .into_iter()
                .filter_map(|block| {
                    let style = self.page.get(block)?.style_like(like);
                    (!style.is_empty()).then_some(Edit::SetStyle { block, style })
                })
                .collect(),
            None => Vec::new(),
        };
        let edited = self.page.edited(&edits, rng)?;
        self.become_mine(edited.page, question);
        Ok(self.now())
    }

    /// What is from somewhere else, without the CSS in it when whoever works here may write none, and whether there was any.
    fn without_css(&self, page: Page) -> (Page, bool) {
        match page.without_new_css(&self.page).filter(|_| self.no_css) {
            Some(without) => (without, true),
            None => (page, false),
        }
    }

    fn become_mine(&mut self, page: Page, question: &Json) {
        let about = question["about"].as_array().into_iter().flatten();
        let about = about.filter_map(Json::as_str).map(str::to_owned).collect();
        self.history.add(&self.page, &page, question["key"].as_str(), about);
        self.page = page;
    }

    fn turned(&mut self, turned: Turned) -> Json {
        let more = match turned {
            Turned::Nothing => ("clashed", Json::Bool(false)),
            Turned::Clashed => ("clashed", Json::Bool(true)),
            Turned::Page(page, about) => {
                // The site's design can have lost something since, and then the site would refuse the page.
                let page = match page.not_in_design(&self.page, &self.design) {
                    Some(_) => page.for_design(&self.design),
                    None => *page,
                };
                self.page = page;
                ("about", json!(about))
            }
        };
        let mut now = self.now();
        now[more.0] = more.1;
        now
    }

    /// What somebody has written since the text was made, or since they wrote something that could be read. Others can
    /// have changed the page meanwhile, and that stays.
    fn write(&mut self, question: &Json, rng: &impl Rng) -> Result<Json> {
        let (edits, lines) = self
            .text
            .read_beside(question["text"].as_str().unwrap_or_default(), rng)?;
        let text = self.text.edited(&edits, rng)?.page;
        // The site would refuse it, and nothing after it would be saved.
        if let Some((id, says)) = text.not_in_design(&self.text, &self.design) {
            let line = lines.iter().find(|lines| lines.id == id).map_or(1, |lines| lines.first);
            return Err(Error::Invalid(format!("line {line}: {says}")));
        }
        if self.no_css && text.without_new_css(&self.text).is_some() {
            return Err(Error::Invalid(MAY_NOT_WRITE_CSS.into()));
        }
        let merged = (self.page != self.text)
            .then(|| merge::apply(&self.page, &edits, (&self.text, &text), rng))
            .transpose()?;
        let page = merged
            .as_ref()
            .map_or_else(|| text.clone(), |merged| merged.page.clone());
        let over = self.written_over(&edits);
        self.text = text;
        self.become_mine(page, question);
        let mut now = self.now();
        now["lines"] = lines_to_json(&lines);
        now["held"] = self.text.to_text(false).into();
        now["over"] = over;
        if let Some(merged) = &merged {
            say_merged(&mut now, merged);
            // What was left out can be read here, and only here.
            if !merged.left_out.is_empty() {
                now["mine"] = self.text.to_json();
            }
        }
        Ok(now)
    }

    /// The elements that `edits` change, as the text said that they were, when they're something else on the page by now.
    fn written_over(&self, edits: &[Edit]) -> Json {
        let mut all = Vec::new();
        for edit in edits {
            match edit {
                Edit::ReplaceText { block, .. }
                | Edit::SetMarks { block, .. }
                | Edit::Set { block, .. }
                | Edit::SetStyle { block, .. } => all.extend(self.text.get(*block)),
                Edit::Remove { block } => {
                    if let Some(element) = self.text.get(*block) {
                        each(element, &mut |element| all.push(element));
                    }
                }
                _ => {}
            }
        }
        let alone = |element: &Element| {
            let mut json = element.to_json();
            if let Some(json) = json.as_object_mut() {
                json.remove("slots");
            }
            json
        };
        let is_old = |was: &Json| {
            let id = was["id"].as_str().and_then(|id| id.parse().ok());
            id.and_then(|id| self.page.get(id))
                .is_some_and(|now| alone(now) != *was)
        };
        all.into_iter().map(alone).filter(is_old).collect()
    }

    /// What plugins give elements that are on the page.
    fn give_from_plugins(&mut self, given: &Json) {
        for (key, given) in given.as_object().into_iter().flatten() {
            let Some(wanted) = self.waiting.remove(key) else {
                continue;
            };
            let checked = self.elements.check_given(&wanted.ty, wanted.version, given);
            if let Some(given) = checked.ok().filter(|_| !given.is_null()) {
                self.from_plugins.put_as_last(&wanted, given);
                // What is on the page is the same, and it looks otherwise.
                self.shown = None;
            }
            self.answered.insert(wanted.key);
        }
    }

    fn show(&mut self, all: bool) -> Json {
        let look = Look {
            ids: true,
            language: &self.language,
            stop: None,
            icons: &self.icons,
            styles: self.design.styles(),
            site: &self.site,
            given: &self.given,
            from_plugins: &self.from_plugins,
            ..Look::plain(&self.pictures)
        };
        let shown = self.page.render(&look);
        // What is new in a list isn't new on the page, so all of it is shown.
        let was = self.shown.take().filter(|_| !all && !self.is_given);
        self.is_given = false;
        let patch = was.as_ref().and_then(|(was, _)| self.page.patch_from(was, &look));
        let mut answer = match &patch {
            Some(patch) => patch.to_json(),
            None => json!({ "html": shown.html }),
        };
        // What is new on the screen, and what kind of element it is: that says what can be put in it.
        let mut types = Map::new();
        // Nobody writes in a text that comes from the entry.
        let mut filled = Vec::new();
        for element in self.page.root() {
            each(element, &mut |element| {
                types.insert(element.id().to_string(), element.ty().into());
                if element.is_filled() {
                    filled.push(element.id().to_string());
                }
            });
        }
        answer["types"] = types.into();
        answer["filled"] = filled.into();
        if was.is_none_or(|(_, css)| css != shown.css) {
            answer["css"] = shown.css.as_str().into();
        }
        answer["is_built"] = self.page.is_built().into();
        answer["has_title"] = self.page.has_title().into();
        answer["first_heading"] = self.page.first_heading().into();
        let new = shown.wanted.into_iter().filter(|one| !self.answered.contains(&one.key));
        self.waiting = new.map(|one| (one.key.clone(), one)).collect();
        let asks = self.waiting.iter();
        answer["wanted"] = asks
            .map(|(key, one)| json!({ "key": key, "asks": one.to_json() }))
            .collect();
        self.shown = Some((self.page.clone(), shown.css));
        answer
    }
}

fn each<'a>(element: &'a Element, act: &mut impl FnMut(&'a Element)) {
    act(element);
    element.children().for_each(|child| each(child, act));
}

fn lines_to_json(lines: &[Lines]) -> Json {
    let one = |lines: &Lines| json!([lines.id.as_str(), lines.first, lines.last]);
    lines.iter().map(one).collect()
}

/// An error, with the line it's about when it is about a text. In the language of whoever works here, when that is known.
fn explained(error: &Error, speaks: &str) -> Json {
    let message = match error {
        Error::Invalid(message) => message.clone(),
        other => other.to_string(),
    };
    let place = place_in(&message);
    let (says, language) = mistake_in(speaks, place.map_or(message.as_str(), |(_, _, says)| says));
    let mut answer = json!({ "error": says, "language": language });
    if let Some((line, character, _)) = place {
        answer["line"] = line.into();
        if let Some(character) = character {
            answer["character"] = character.into();
        }
    }
    answer
}

/// The line that a message is about, the character in it when it's about CSS, and what it says.
fn place_in(message: &str) -> Option<(usize, Option<usize>, &str)> {
    let from = message.split_once("in the CSS, line ").map(|(_, rest)| rest);
    let (place, says) = from.or_else(|| message.strip_prefix("line "))?.split_once(": ")?;
    let (line, character) = match place.split_once(", character ") {
        Some((line, character)) => (line, Some(character.parse().ok()?)),
        None => (place, None),
    };
    Some((line.parse().ok()?, character, says))
}

fn page_in(question: &Json, name: &str, elements: &Elements) -> Result<Page> {
    Page::from_json(&question[name], elements)
}

/// Our own elements and those of plugins. The site has read each of them before.
fn with_packs(packs: &Json) -> Elements {
    let packs = packs.as_array().into_iter().flatten().filter_map(Folder::from_json);
    let ours = Elements::built_in();
    ours.with(&packs.collect::<Vec<_>>()).unwrap_or(ours)
}

fn read(edit: &Json) -> Result<Edit> {
    let object = edit.as_object();
    let object = object.ok_or_else(|| Error::Invalid("an edit is an object".into()))?;
    Edit::from_json(object)?.ok_or_else(|| Error::Invalid("this isn't an edit of a page".into()))
}

/// What to send to a site that has one page, to make it another.
fn steps(question: &Json, elements: &Elements, rng: &impl Rng) -> Result<Json> {
    let (from, to) = (page_in(question, "from", elements)?, page_in(question, "to", elements)?);
    let mut edits = from.edits_to(&to)?;
    let most = question["most"].as_u64().and_then(|most| usize::try_from(most).ok());
    edits.truncate(most.unwrap_or(MOST_EDITS));
    let page = from.edited(&edits, rng)?.page;
    let edits: Json = edits.iter().map(Edit::to_json).collect();
    Ok(json!({ "edits": edits, "page": page.to_json() }))
}

fn merged(base: &Page, mine: &Page, theirs: &Page, rng: &impl Rng) -> Result<Merged> {
    if theirs == base {
        return merge::apply(mine, &[], (mine, mine), rng);
    }
    merge::apply(theirs, &base.edits_to(mine)?, (base, mine), rng)
}

/// Put what wasn't done as it was meant in an answer.
fn say_merged(answer: &mut Json, merged: &Merged) {
    for (name, ids) in [("left_out", &merged.left_out), ("elsewhere", &merged.elsewhere)] {
        answer[name] = ids.iter().map(BlockId::as_str).collect();
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
