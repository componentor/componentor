//! One content type: its form as it will look, with what a field can be beside it, and the settings of the chosen one.

use componentor_core::access::Action;
use componentor_core::content::{language, term};
use componentor_core::operations::types::{Effect, Gone, TypeDetails};
use componentor_core::schema::form::{FIELDS, Lack};
use componentor_core::schema::{Field, FieldType};
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Map, Value as Json};

use super::super::content::{Desk, Shown, caller, control, list_of, no, texts};
use super::super::visit::Visit;
use super::chosen::Chosen;
use super::on_site::OnSite;
use super::{PAGE, kinds, list, page_of};
use crate::api::ServerHost;

/// What the script says.
const TEXTS: [&str; 17] = [
    "menu-move",
    "redone-step",
    "try-again",
    "type-choice-remove",
    "type-lands-after",
    "type-lands-deep",
    "type-lands-first",
    "type-lands-in",
    "type-lands-outside",
    "type-moved",
    "type-new-kind",
    "type-not-saved",
    "type-removed",
    "type-removed-live",
    "type-someone-removed",
    "undo",
    "undone-step",
];

/// A field or a kind of row, as it stands in the form.
#[derive(Debug, Serialize)]
pub struct Card {
    pub id: String,
    pub path: String,
    /// What it's called, or that it has no name yet.
    pub name: String,
    has_name: bool,
    /// What it is, in words, with its icon. A kind of row in a mixed list has no icon.
    kind: String,
    icon: &'static str,
    /// As people fill it in. Not for what holds other cards.
    shown: Option<Shown>,
    help: String,
    required: bool,
    /// What it holds: `field`, `kind`, or nothing.
    pub takes: &'static str,
    /// What the button says that adds a row, for a list.
    add_label: String,
    cards: Vec<Self>,
    /// How many levels of fields are in it.
    depth: usize,
    /// What it still needs, and when it's shown.
    lack: Option<String>,
    when: Option<String>,
    pub is_live: bool,
    is_first: bool,
    is_last: bool,
    /// Where it is, for whoever can't see it.
    at: String,
}

/// What the address says.
#[derive(Debug, Default)]
#[laravel::query]
struct Asked {
    /// The id of the field whose settings are beside the form.
    field: Option<String>,
}

/// Something that goes when the draft is published.
#[derive(Debug, Serialize)]
struct Loss {
    what: String,
    says: String,
}

pub async fn show(
    Params(name): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    visit.follow().await?;
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let me = caller(person);
    let details = match desk.types().get(&me, &name).await {
        Ok(details) => details,
        Err(error) => return no(&visit, error, PAGE).await,
    };
    let mut losses = Vec::new();
    for effect in desk.types().effects(&me, &name).await? {
        losses.push(loss(&visit, &effect)?);
    }
    let kinds = kinds::all(&visit, term::is_there(desk.storage()).await?)?;
    let cards = cards(&visit, &details, &kinds)?;
    let languages = language::list(desk.storage()).await?.len();
    let asked = visit.request.query::<Asked>().await?.field;
    let chosen = match &asked {
        Some(id) => Chosen::of(&visit, &desk, &details, &kinds, id, languages > 1).await?,
        None => None,
    };
    let mut lacks = Vec::new();
    for (id, lack) in details.form.lacks() {
        let (_, row) = details.form.get(&id)?;
        lacks.push((id, label_in(&visit, row)?, lack_text(&visit, lack)?));
    }
    let may = |action| details.is_own && details.allowed.contains(&action);
    let mut others = Vec::new();
    for field in &details.others {
        others.extend(control(&visit, field, "")?);
    }
    let on_site = OnSite::of(&desk, person, &details).await?;
    let data = data! {
        list => PAGE, page => page_of(&name), base => page_of(&name),
        ty => details.name, name => name_of(&visit, &details)?, label => details.label,
        hierarchical => details.hierarchical, only_inside => details.only_inside, on_site, built_in => details.is_built_in, version => details.version,
        is_new => details.is_new, has_changes => details.has_changes,
        state => list::state(details.is_new, details.has_changes),
        entries => (!details.is_new).then(|| list_of(&name)),
        cards, kinds, others, asked, chosen, lacks, losses, removed => details.removed,
        may_change => may(Action::ChangeType), may_publish => may(Action::PublishType),
        may_discard => may(Action::DiscardType) && !details.is_new, may_delete => may(Action::DeleteType) && !details.is_built_in,
        texts => Json::Object(texts(&visit, TEXTS)?).to_string(),
        // The fields are drawn as where an entry is written, and nobody uploads anything here.
        may_upload => true,
    };
    visit.page("types.one", data).await
}

/// What a type is called: ours for posts and pages.
pub fn name_of(visit: &Visit, details: &TypeDetails) -> laravel::Result<String> {
    match details.name.as_str() {
        "post" => visit.text("menu-posts"),
        "page" => visit.text("menu-pages"),
        _ => Ok(details.label.clone()),
    }
}

/// The label of something in a form, or that it has none.
pub fn label_in(visit: &Visit, row: &Map<String, Json>) -> laravel::Result<String> {
    let label = row.get("label").and_then(Json::as_str).unwrap_or_default().trim();
    if label.is_empty() {
        return visit.text("type-no-name");
    }
    Ok(label.to_owned())
}

fn lack_text(visit: &Visit, lack: Lack) -> laravel::Result<String> {
    visit.text(&format!("type-lacks-{}", lack.as_str()))
}

fn loss(visit: &Visit, effect: &Effect) -> laravel::Result<Loss> {
    let mut args = FluentArgs::from_iter([("count", effect.entries)]);
    args.set("more", if effect.or_more { "yes" } else { "no" });
    let says = match (&effect.gone, &effect.moved_to) {
        (Gone::Field, None) => "type-loses-field",
        (Gone::Field, Some(_)) => "type-loses-moved",
        (Gone::Choice(..), _) => "type-loses-choice",
    };
    Ok(Loss {
        what: match &effect.gone {
            Gone::Field => effect.label.clone(),
            Gone::Choice(_, choice) => format!("{}: {choice}", effect.label),
        },
        says: visit.text_with(says, &args)?,
    })
}

/// What the cards of a type are made with.
struct Making<'a> {
    visit: &'a Visit,
    details: &'a TypeDetails,
    kinds: &'a [kinds::Group],
    lacks: Vec<(String, Lack)>,
    paths: std::collections::BTreeMap<String, String>,
}

fn cards(visit: &Visit, details: &TypeDetails, kinds: &[kinds::Group]) -> laravel::Result<Vec<Card>> {
    let making = Making {
        visit,
        details,
        kinds,
        lacks: details.form.lacks(),
        paths: details.form.paths(),
    };
    let rows = details.form.to_stored();
    making.fields(&rows, &details.form.fields()?, None)
}

impl Making<'_> {
    /// The rows of a list of fields, with what each says.
    fn fields(&self, rows: &Json, fields: &[Field], above: Option<&str>) -> laravel::Result<Vec<Card>> {
        let mut cards = Vec::new();
        let empty = Vec::new();
        for (row, field) in rows.as_array().unwrap_or(&empty).iter().zip(fields) {
            let Some(row) = row.as_object() else { continue };
            let mut card = self.card(row)?;
            card.shown = control(self.visit, field, "")?.map(|shown| shown.called(&card.name));
            if let Some((_, icon)) = kinds::of(row) {
                card.icon = icon;
            }
            card.kind = self.name_of_kind(row);
            card.when = when(self.visit, field, fields)?;
            card.required = field.required;
            card.help.clone_from(&field.help);
            let name = Some(card.name.as_str());
            match &field.ty {
                FieldType::Group(inside) | FieldType::Repeater { fields: inside, .. } => {
                    card.takes = "field";
                    card.cards = self.fields(row.get(FIELDS).unwrap_or(&Json::Null), inside, name)?;
                    card.depth = 1 + deepest(&card.cards);
                }
                FieldType::FlexibleContent { layouts, .. } => {
                    card.takes = "kind";
                    let rows = row.get("layouts").and_then(Json::as_array).unwrap_or(&empty);
                    let mut kinds = Vec::new();
                    for (row, layout) in rows.iter().zip(layouts) {
                        let Some(row) = row.as_object() else { continue };
                        let mut kind = self.card(row)?;
                        let inside = row.get(FIELDS).unwrap_or(&Json::Null);
                        kind.cards = self.fields(inside, &layout.fields, Some(&kind.name))?;
                        kind.takes = "field";
                        kind.depth = deepest(&kind.cards);
                        kinds.push(kind);
                    }
                    self.place(&mut kinds, name)?;
                    card.cards = kinds;
                    card.depth = 1 + deepest(&card.cards);
                }
                _ => {}
            }
            if matches!(field.ty, FieldType::Repeater { .. } | FieldType::FlexibleContent { .. }) {
                card.add_label = if field.add_label.is_empty() {
                    let args = FluentArgs::from_iter([("name", card.name.as_str())]);
                    self.visit.text_with("row-add", &args)?
                } else {
                    field.add_label.clone()
                };
            }
            cards.push(card);
        }
        self.place(&mut cards, above)?;
        Ok(cards)
    }

    fn card(&self, row: &Map<String, Json>) -> laravel::Result<Card> {
        let id = row
            .get(componentor_core::schema::ROW_ID)
            .and_then(Json::as_str)
            .unwrap_or_default();
        let lack = self.lacks.iter().find(|(lacking, _)| lacking == id);
        Ok(Card {
            path: self.paths.get(id).cloned().unwrap_or_default(),
            name: label_in(self.visit, row)?,
            has_name: row
                .get("label")
                .and_then(Json::as_str)
                .is_some_and(|label| !label.trim().is_empty()),
            kind: self.visit.text("type-kind-of-row")?,
            icon: "",
            shown: None,
            help: String::new(),
            required: false,
            takes: "",
            add_label: String::new(),
            cards: Vec::new(),
            depth: 0,
            lack: lack.map(|(_, lack)| lack_text(self.visit, *lack)).transpose()?,
            when: None,
            is_live: self.details.live.contains_key(id),
            is_first: false,
            is_last: false,
            at: String::new(),
            id: id.to_owned(),
        })
    }

    fn name_of_kind(&self, row: &Map<String, Json>) -> String {
        let id = kinds::of(row).map(|(id, _)| id);
        let mut all = self.kinds.iter().flat_map(|group| &group.kinds);
        all.find(|kind| Some(kind.id) == id)
            .map(|kind| kind.name.clone())
            .unwrap_or_default()
    }

    /// Say of each where it is.
    fn place(&self, cards: &mut [Card], above: Option<&str>) -> laravel::Result<()> {
        let count = cards.len();
        for (index, card) in cards.iter_mut().enumerate() {
            let mut args = FluentArgs::from_iter([("place", index + 1), ("of", count)]);
            (card.is_first, card.is_last) = (index == 0, index + 1 == count);
            card.at = match above {
                Some(above) => {
                    args.set("in", above);
                    self.visit.text_with("type-at-in", &args)?
                }
                None => self.visit.text_with("type-at", &args)?,
            };
        }
        Ok(())
    }
}

fn deepest(cards: &[Card]) -> usize {
    cards.iter().map(|card| card.depth).max().unwrap_or_default()
}

/// When a field is shown, such as "Only when Price is Free".
fn when(visit: &Visit, field: &Field, beside: &[Field]) -> laravel::Result<Option<String>> {
    let Some(when) = &field.show_when else { return Ok(None) };
    let Some(other) = beside.iter().find(|other| other.name == when.field) else {
        return Ok(None);
    };
    let mut answers = Vec::new();
    for value in &when.is {
        answers.push(answer(visit, other, value)?);
    }
    let mut args = FluentArgs::from_iter([("field", other.label.as_str())]);
    args.set("answers", answers.join(", "));
    Ok(Some(visit.text_with("type-when", &args)?))
}

/// What people see that an answer to a field is.
pub fn answer(visit: &Visit, field: &Field, value: &Json) -> laravel::Result<String> {
    if let Some(yes) = value.as_bool() {
        return visit.text(if yes { "value-yes" } else { "value-no" });
    }
    let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
    if let FieldType::Select { choices, .. } = &field.ty
        && let Some(choice) = choices.iter().find(|choice| choice.value == text)
    {
        return Ok(choice.label.clone());
    }
    Ok(text)
}
