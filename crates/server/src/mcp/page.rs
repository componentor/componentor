//! The same tools for an AI in the browser, which works in the open page of somebody who is signed in (record 0005, decision
//! 39a, WebMCP). The page asks here which tools there are, and calls them here, over the session of that person.
//!
//! What differs from the [server](super) for connected tools:
//!
//! - **A page has the tools that belong on it,** and that this person may use there.
//! - **What isn't in a draft is asked about first,** by the page itself. The server says what to ask, and does nothing before the
//!   page says that the person agreed. It can't know that they did, so this is no safeguard against a page that lies: whoever
//!   can change our page can press the buttons too.
//! - **A long answer comes in parts,** and a picture isn't sent.
//! - **A change to the page that is open** isn't made here. The server says what it comes to, and the page makes it, so that it
//!   goes together with what isn't saved yet and can be undone there.

use componentor_accounts::rate_limits::{self, TooMany, Who};
use componentor_core::access::{Access, Action, PictureSubject, Subject};
use componentor_core::content::{PostStatus, post_type};
use componentor_core::operations::{Changes, Content, EntryEdit, Host as _, Library, Menus};
use componentor_core::{Error, Id};
use componentor_store_laravel::LaravelStore;
use fluent_bundle::FluentArgs;
use serde_json::{Value as Json, json};

use super::tools::{Arguments, Does, Tool};
use super::using::Using;
use super::{Server, TOOLS, building, tools};
use crate::api::{self, ServerHost};
use crate::connections::addresses::Site;
use crate::connections::limits;
use crate::languages::Language;
use crate::limits::Counted;
use crate::media::Uploads;
use crate::outside::Outside;
use crate::people::Person;

/// About how many characters an answer has, as browsers advise. A longer one comes in parts.
const LONGEST: usize = 1_500;

/// Where in the dashboard a page is, for which tools it has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// The lists of content, and what is around them.
    Content,
    /// Where somebody writes or builds one entry.
    Entry,
    Media,
    Menus,
    Types,
}

impl Screen {
    pub const ALL: [Self; 5] = [Self::Content, Self::Entry, Self::Media, Self::Menus, Self::Types];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Content => "content",
            Self::Entry => "entry",
            Self::Media => "media",
            Self::Menus => "menus",
            Self::Types => "types",
        }
    }

    /// The one that a template is for. No other page has tools: not those about people, connections, updates and how somebody
    /// gets in.
    #[must_use]
    pub fn of_page(template: &str) -> Option<Self> {
        Some(match template {
            "home" | "content.list" | "content.history" => Self::Content,
            "build" | "content.edit" => Self::Entry,
            "media.library" | "media.picture" | "media.trash" => Self::Media,
            "menus.list" | "menus.one" | "menus.history" => Self::Menus,
            "types.list" | "types.one" | "types.history" => Self::Types,
            _ => return None,
        })
    }
}

/// Where a tool belongs. Three are for connected tools only: two give out an address that works without signing in.
const fn screens(does: Does) -> &'static [Screen] {
    use Screen::{Content, Entry, Media, Menus, Types};
    match does {
        Does::Site => &[Content, Entry, Media, Menus, Types],
        Does::Find => &[Content, Entry, Menus],
        Does::Get | Does::Edit | Does::Write | Does::Check | Does::Elements | Does::Design => &[Content, Entry],
        Does::Create => &[Content],
        Does::CreateType => &[Content, Types],
        Does::GetType | Does::ChangeType => &[Types],
        Does::FindForField => &[Content, Entry],
        Does::Trash | Does::Publish => &[Content, Entry, Menus],
        Does::History | Does::Undo => &[Content, Entry, Media, Menus, Types],
        Does::FindPictures | Does::GetPicture | Does::Upload => &[Content, Entry, Media],
        Does::ChangePicture | Does::TrashPicture => &[Media],
        Does::GetIcons | Does::SaveIconSet => &[Content, Entry, Menus],
        Does::AddFont => &[Content, Entry],
        Does::GetMenus | Does::SaveMenu | Does::PlaceMenu => &[Menus],
        // Settings are for people, in the dashboard.
        Does::Preview | Does::UploadAddress | Does::FrontPage | Does::SiteCss | Does::SearchEngines => &[],
    }
}

/// What the page asks the person about before it's done, as the texts are called. It's what isn't in a draft.
const fn asks(does: Does) -> Option<&'static str> {
    Some(match does {
        Does::Publish => "publish",
        Does::Trash | Does::TrashPicture => "trash",
        Does::Undo => "undo",
        Does::CreateType => "type",
        Does::PlaceMenu => "place",
        _ => return None,
    })
}

/// What this person may do through a tool, right now.
struct May {
    entries: Vec<Action>,
    pictures: Vec<Action>,
    menus: Vec<Action>,
    icons: Vec<Action>,
    design: Vec<Action>,
    types: bool,
}

impl May {
    /// With `entry`, what they may do with that one. Otherwise with any type of content.
    async fn of(using: &Using<'_>, host: &ServerHost, entry: Option<Id>) -> laravel::Result<Self> {
        let storage = Counted::new();
        let access = Access::load(&storage, &using.caller).await?;
        let entries = match entry {
            Some(entry) => match Content::new(&storage, host).get(&using.caller, entry).await {
                Ok(entry) => entry.allowed,
                Err(Error::NotFound | Error::Refused(_)) => Vec::new(),
                Err(error) => return Err(error.into()),
            },
            None => {
                let types = post_type::list(&LaravelStore::new()).await?;
                let types = types.iter().filter(|ty| !ty.hidden);
                let mut all: Vec<Action> = types
                    .flat_map(|ty| access.allowed(&Subject::of_type(&ty.name)))
                    .collect();
                all.sort_unstable();
                all.dedup();
                all
            }
        };
        Ok(Self {
            entries,
            pictures: access.allowed_with(PictureSubject::default()),
            menus: access.allowed_with_menus(),
            icons: access.allowed_with_icons(),
            design: access.allowed_with_design(),
            types: access.check(Action::CreateType, &Subject::of_type("")).is_ok(),
        })
    }

    fn uses(&self, does: Does, screen: Screen) -> bool {
        let entry = |action| self.entries.contains(&action);
        let menu = |action| self.menus.contains(&action);
        let picture = |action| self.pictures.contains(&action);
        match does {
            Does::Site if screen == Screen::Types => self.types,
            // Whoever writes nothing here sees the site as visitors do.
            Does::Site | Does::Find | Does::Get => entry(Action::Read) || entry(Action::Edit),
            Does::Create => entry(Action::Create),
            Does::Edit | Does::Write | Does::Check => entry(Action::Edit),
            Does::Elements | Does::Design => entry(Action::Edit) && self.design.contains(&Action::UseDesign),
            Does::Trash if screen == Screen::Menus => menu(Action::TrashMenu),
            Does::Trash => entry(Action::Trash),
            Does::Publish if screen == Screen::Menus => menu(Action::PublishMenu),
            Does::Publish => entry(Action::Publish),
            Does::History | Does::Undo => match screen {
                Screen::Content | Screen::Entry => entry(Action::History),
                Screen::Media => picture(Action::UsePicture),
                Screen::Menus => menu(Action::ChangeMenu),
                Screen::Types => self.types,
            },
            Does::CreateType | Does::GetType | Does::ChangeType => self.types,
            Does::FindForField => entry(Action::Edit) || entry(Action::Create),
            Does::FindPictures | Does::GetPicture => picture(Action::UsePicture),
            Does::Upload => picture(Action::UploadPicture),
            Does::ChangePicture => picture(Action::ChangePicture),
            Does::TrashPicture => picture(Action::TrashPicture),
            Does::GetMenus => menu(Action::UseMenu),
            Does::SaveMenu => menu(Action::ChangeMenu),
            Does::PlaceMenu => menu(Action::PublishMenu),
            Does::GetIcons => self.icons.contains(&Action::UseIcon),
            Does::SaveIconSet => self.icons.contains(&Action::AddIcon),
            Does::AddFont => self.design.contains(&Action::AddFont),
            Does::Preview | Does::UploadAddress | Does::FrontPage | Does::SiteCss | Does::SearchEngines => false,
        }
    }
}

/// The tools of a page, as its scripts take them.
pub async fn offered(host: &ServerHost, person: &Person, screen: Screen, entry: Option<Id>) -> laravel::Result<Json> {
    let using = Using::in_the_browser_of(person.id);
    let may = May::of(&using, host, entry).await?;
    let elements = host.elements();
    let tools = TOOLS
        .iter()
        .filter(|tool| screens(tool.does).contains(&screen) && may.uses(tool.does, screen));
    let tools = tools.map(|tool| {
        let mut json = tool.describe(&elements);
        let reads = json["annotations"]["readOnlyHint"] == true;
        if reads {
            json["inputSchema"]["properties"]["part"] = json!({
                "type": "integer", "minimum": 1, "description": "Which part of a long answer. Otherwise the first.",
            });
        }
        if let Some(entry) = entry
            && let Some(about) = json["inputSchema"]["properties"]["id"]["description"].as_str()
        {
            json["inputSchema"]["properties"]["id"]["description"] = format!("{about} {entry} is open here.").into();
        }
        json["annotations"] = json!({
            "readOnlyHint": reads,
            "consequentialHint": asks(tool.does).is_some(),
            // People wrote what is in nearly all of them. What elements there are is ours.
            "untrustedContentHint": tool.does != Does::Elements,
        });
        // The page makes these itself when they are about what is open in it.
        json["changes_page"] = matches!(tool.does, Does::Edit | Does::Write).into();
        json
    });
    Ok(tools.collect())
}

/// What a page sends along with a call.
#[derive(Debug)]
pub struct Call {
    pub arguments: Json,
    /// Whether the person agreed to what the page asked them.
    pub is_agreed: bool,
    /// Whether it's about the entry that is open, so that the page makes the change.
    pub is_open: bool,
}

/// What came of it.
#[derive(Debug)]
pub enum Came {
    Unknown,
    TooMany(TooMany),
    Is(Json),
}

/// Call a tool from a page.
pub async fn call(person: &Person, language: Language, name: &str, call: Call) -> laravel::Result<Came> {
    let tool = TOOLS
        .iter()
        .find(|tool| tool.name == name && !screens(tool.does).is_empty());
    let (Some(tool), Some(site)) = (tool, Site::current()) else {
        return Ok(Came::Unknown);
    };
    let using = Using::in_the_browser_of(person.id);
    if let Err(too_many) = rate_limits::attempt(limits::CALL, Who::Person(person.id)).await? {
        return Ok(Came::TooMany(too_many));
    }
    let _turns = match crate::limits::enter(&using.caller).await? {
        Ok(turns) => turns,
        Err(too_many) => return Ok(Came::TooMany(too_many)),
    };
    let server = Server {
        host: laravel::resolve::<ServerHost>().await?.into(),
        uploads: laravel::resolve::<Uploads>().await?.into(),
        outside: laravel::resolve::<Outside>().await?.into(),
    };
    let mut arguments = call.arguments;
    let part = arguments.as_object_mut().and_then(|all| all.remove("part"));
    let part = part
        .and_then(|part| part.as_u64())
        .and_then(|part| usize::try_from(part).ok());
    if call.is_open && matches!(tool.does, Does::Edit | Does::Write) && arguments["try"] != true {
        return Ok(Came::Is(match plan(&server, &using, tool, &arguments).await {
            Ok(plan) => json!({ "plan": plan }),
            Err(error) => failed(tool, error).await?,
        }));
    }
    if !call.is_agreed
        && let Some(what) = asks(tool.does)
        && arguments["restore"] != true
        && let Some(question) = question(&server, &using, language, tool, what, &arguments).await?
    {
        return Ok(Came::Is(json!({ "asks": question })));
    }
    let said = tools::said(&server, &site, &using, tool, Some(&arguments)).await?;
    let mut json = said.json;
    if said.image.is_some() {
        json["image"] = "it isn't sent here. Go by its description, or ask the person".into();
    }
    if !said.is_failed {
        json = if tool.reads() {
            in_parts(json, part.unwrap_or(1))
        } else {
            shorter(json)
        };
    }
    Ok(Came::Is(json!({ "answer": json, "failed": said.is_failed })))
}

async fn failed(tool: &Tool, error: laravel::Error) -> laravel::Result<Json> {
    let error = match error.downcast_ref::<Error>() {
        Some(error) => error.clone(),
        None => return Err(error),
    };
    api::log(tool.name, &error).await;
    Ok(json!({ "answer": { "error": api::describe(&error).1 }, "failed": true }))
}

/// What a change of the page that is open comes to: all of it, as the page is then.
async fn plan(server: &Server, using: &Using<'_>, tool: &Tool, arguments: &Json) -> laravel::Result<Json> {
    let arguments = Arguments::read(tool, Some(arguments))?;
    let storage = Counted::new();
    let content = Content::new(&storage, &*server.host);
    let caller = &using.caller;
    let edited = if tool.does == Does::Write {
        let text = arguments.text("text")?.unwrap_or_default();
        building::change(&content, caller, &arguments, Changes::Text(text), true).await?
    } else {
        let edits = EntryEdit::list_from_json(arguments.all().get("edits").unwrap_or(&Json::Null))?;
        building::change(&content, caller, &arguments, Changes::Edits(&edits), true).await?
    };
    let mut json = edited.to_json();
    json["before"] = edited.before.to_string().into();
    Ok(json)
}

/// Nothing, for what isn't there or isn't for them to see.
fn not_there<T>(error: Error) -> componentor_core::Result<Option<T>> {
    match error {
        Error::NotFound | Error::Refused(_) => Ok(None),
        error => Err(error),
    }
}

/// What to ask the person, in their language. None when it would be refused anyway: then the tool is told why, and nobody is
/// asked for nothing.
async fn question(
    server: &Server,
    using: &Using<'_>,
    language: Language,
    tool: &Tool,
    what: &str,
    arguments: &Json,
) -> laravel::Result<Option<Json>> {
    let Ok(arguments) = Arguments::read(tool, Some(arguments)) else {
        return Ok(None);
    };
    let storage = Counted::new();
    let caller = &using.caller;
    let menus = Menus::new(&storage, &*server.host);
    let mut kind = "";
    let name = match tool.does {
        Does::CreateType => arguments.text("label")?.unwrap_or_default().to_owned(),
        Does::PlaceMenu => {
            let place = arguments.text("location")?.unwrap_or_default();
            let text = language.text(&format!("menu-place-{place}"), &FluentArgs::new());
            text.unwrap_or_else(|_| place.to_owned())
        }
        Does::TrashPicture => {
            kind = "picture";
            let library = Library::new(&storage, &*server.host);
            let found = library
                .get(caller, arguments.picture()?)
                .await
                .map(Some)
                .or_else(not_there)?;
            match found {
                Some(found) => found.view.picture.name,
                None => return Ok(None),
            }
        }
        does => {
            let Ok(id) = arguments.entry() else { return Ok(None) };
            let wanted = match does {
                Does::Publish => Action::Publish,
                Does::Trash => Action::Trash,
                _ => Action::Edit,
            };
            let entry = Content::new(&storage, &*server.host).get(caller, id).await.map(Some);
            if let Some(entry) = entry.or_else(not_there)? {
                if !entry.allowed.contains(&wanted) {
                    return Ok(None);
                }
                if does == Does::Trash && entry.post.status == PostStatus::Publish {
                    kind = "live";
                }
                entry.title
            } else if let Some(menu) = menus.get(caller, id).await.map(Some).or_else(not_there)? {
                kind = "menu";
                menu.view.menu.name
            } else if does == Does::Undo {
                let library = Library::new(&storage, &*server.host);
                match library.get(caller, id).await.map(Some).or_else(not_there)? {
                    Some(found) => found.view.picture.name,
                    None => return Ok(None),
                }
            } else {
                return Ok(None);
            }
        }
    };
    let name = if name.trim().is_empty() {
        language
            .text("no-title", &FluentArgs::new())
            .map_err(laravel::Error::msg)?
    } else {
        name
    };
    let args = FluentArgs::from_iter([("name", name)]);
    let text = |name: &str| language.text(name, &args).map_err(laravel::Error::msg);
    let help = match (what, kind) {
        ("trash", "live") => "ai-asks-trash-live",
        ("trash", "picture") => "ai-asks-trash-picture",
        ("trash", _) => "ai-asks-trash-help",
        ("publish", _) => "ai-asks-publish-help",
        ("undo", _) => "ai-asks-undo-help",
        ("type", _) => "ai-asks-type-help",
        _ => "ai-asks-place-help",
    };
    Ok(Some(json!({
        "title": text(&format!("ai-asks-{what}"))?,
        "text": text(help)?,
        "yes": text(&format!("ai-asks-{what}-yes"))?,
        "no": text("ai-asks-no")?,
    })))
}

/// One part of a long answer. A page as text is cut between its lines, and anything else where it's least in the way.
fn in_parts(mut json: Json, wanted: usize) -> Json {
    let whole = json.to_string();
    if whole.chars().count() <= LONGEST {
        return json;
    }
    let page = json["text"].as_str().map(str::to_owned);
    let text = page.as_deref().unwrap_or(&whole);
    let parts = cut(text);
    let Some(part) = parts.get(wanted.max(1) - 1) else {
        let says = format!("there is no such part. The answer has {} now", parts.len());
        return json!({ "error": { "code": "invalid", "message": says } });
    };
    let mut answer = json!({ "part": wanted.max(1), "of": parts.len(), "text": part });
    if page.is_some() {
        for name in ["id", "version", "title", "section"] {
            if !json[name].is_null() {
                answer[name] = json[name].take();
            }
        }
    }
    if wanted < parts.len() {
        answer["more"] = "ask again with `part`, one higher".into();
    }
    answer
}

/// `text` in parts that are short enough.
fn cut(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some((end, _)) = rest.char_indices().nth(LONGEST) {
        let part = &rest[..end];
        let good = |sign: char| part.rfind(sign).filter(|at| *at > end / 2);
        let at = good('\n').or_else(|| good(',')).or_else(|| good(' '));
        let at = at.map_or(end, |at| at + 1);
        parts.push(&rest[..at]);
        rest = &rest[at..];
    }
    if !rest.is_empty() {
        parts.push(rest);
    }
    parts
}

/// What came of a change, without what makes it long. All of it can be read afterwards.
fn shorter(mut json: Json) -> Json {
    let mut left_out = Vec::new();
    while json.to_string().chars().count() > LONGEST {
        let size = |json: &Json| json.to_string().len();
        let inside = ["", "/entry", "/picture"]
            .into_iter()
            .filter_map(|at| Some((at, json.pointer(at)?.as_object()?)));
        let largest = inside
            .flat_map(|(at, all)| all.iter().map(move |(name, value)| (at, name.clone(), value)))
            .filter(|(at, name, _)| !(at.is_empty() && ["entry", "picture"].contains(&name.as_str())))
            .max_by_key(|(.., value)| size(value));
        let Some((at, name, value)) = largest else { break };
        if size(value) < 100 {
            break;
        }
        if let Some(all) = json.pointer_mut(at).and_then(Json::as_object_mut) {
            all.remove(&name);
        }
        left_out.push(name);
    }
    if !left_out.is_empty() {
        json["left_out"] = json!({ "names": left_out, "why": "it's long. Read it again when you need it" });
    }
    json
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{LONGEST, cut, in_parts, shorter};

    #[test]
    fn a_long_answer_comes_in_parts_that_are_all_of_it() {
        let text: String = (0..900)
            .map(|at| format!("<paragraph>Brød {at}</paragraph>\n"))
            .collect();
        let parts = cut(&text);
        assert_eq!(parts.concat(), text);
        assert!(
            parts
                .iter()
                .all(|part| part.chars().count() <= LONGEST && part.ends_with('\n'))
        );
        let first = in_parts(json!({ "id": "x", "text": text, "fields": {} }), 1);
        assert_eq!(
            (&first["id"], &first["part"], &first["of"]),
            (&json!("x"), &json!(1), &json!(parts.len()))
        );
        let last = in_parts(json!({ "text": text }), parts.len());
        assert!(last["more"].is_null() && last["text"] == *parts.last().unwrap());
        assert!(
            in_parts(json!({ "text": text }), 999)["error"]["message"]
                .as_str()
                .unwrap()
                .contains("no such part")
        );
        let whole = "å".repeat(4_000);
        assert_eq!(cut(&whole).concat(), whole);
        let short = json!({ "text": "Hi", "id": "x" });
        assert_eq!(in_parts(short.clone(), 1), short);
    }

    #[test]
    fn what_came_of_a_change_is_short() {
        let outline: Vec<_> = (0..200).map(|at| json!({ "id": at, "text": "Bread" })).collect();
        let long = json!({ "entry": { "id": "x", "version": "3", "outline": outline }, "inserted": ["abc"] });
        let short = shorter(long);
        assert_eq!(
            (&short["entry"]["version"], &short["inserted"][0]),
            (&json!("3"), &json!("abc"))
        );
        assert_eq!(short["left_out"]["names"], json!(["outline"]));
        assert!(short.to_string().len() < 400);
    }
}
