//! What the tools for the design do: the CSS of the site, and its own fonts (record 0005, decisions 40 and 42).

use componentor_accounts::rate_limits::{self, Who};
use componentor_core::Error;
use componentor_core::access::Caller;
use componentor_core::design::Design;
use componentor_core::operations::Designs;
use serde_json::{Value as Json, json};

use super::pictures::{Desk, LARGEST_IN_CALL, decode};
use super::tools::{Arguments, Said};
use crate::api::ServerHost;
use crate::connections::limits;
use crate::fonts::{self, ACCEPT, About, Brought};
use crate::languages::Language;
use crate::limits::Counted;
use crate::media::{self, Wrong};

/// Goes along with a new font.
const FONT_NOTE: &str = "Use `token` as `fontFamily` in a style, or `name` in CSS. A person makes it the font of all headings \
                         or texts, in the design where they build pages.";

pub(super) async fn change_css(
    host: &ServerHost,
    storage: &Counted,
    caller: &Caller,
    arguments: &Arguments,
) -> laravel::Result<Json> {
    let version = arguments.all().get("version").and_then(Json::as_u64);
    let seen = version.ok_or_else(|| Error::Invalid("`version` must be the number from get_design".into()))?;
    let css = arguments.text("css")?.unwrap_or_default();
    let view = Designs::new(storage, host)
        .change(caller, seen, &json!({ "css": css }))
        .await?;
    Ok(json!({ "version": view.version, "css": view.design.css() }))
}

impl Desk<'_> {
    /// Bring the font in the call, or the one at an address on the web.
    pub async fn add_font(&self, arguments: &Arguments) -> laravel::Result<Said> {
        match self.font(arguments).await {
            Ok(brought) => Ok(Said::from(about(&brought))),
            Err(Wrong::Core(error)) => Err(error.into()),
            Err(Wrong::NotFetched | Wrong::Broken) => Err(Error::Invalid(
                "there's no font at this address that anyone can get. Look for the address of the file itself, or send it \
                 as `file`"
                    .into(),
            )
            .into()),
            Err(wrong) => Ok(Said::failed(wrong.describe(Language::English)?.1)),
        }
    }

    async fn font(&self, arguments: &Arguments) -> Result<Brought, Wrong> {
        let (storage, host, caller) = (self.storage, &*self.host, &self.using.caller);
        let name = arguments.text("name")?.map(str::to_owned);
        let sent = (arguments.text("file")?, arguments.text("web_address")?);
        // Whether they may comes before anyone is asked, and before it counts.
        fonts::may_bring(storage, host, caller).await?;
        let (file, bytes) = match sent {
            (Some(file), None) if file.len() / 4 * 3 > LARGEST_IN_CALL => {
                let says = "`file` can have 2 MiB at most. Send its `web_address`, or let the person add it where they build pages";
                return Err(Error::Invalid(says.into()).into());
            }
            (Some(file), None) => (String::new(), decode(file)?),
            (None, Some(address)) => {
                let who = Who::Person(self.using.person);
                if let Err(too_many) = rate_limits::attempt(limits::FETCH_PICTURE, who).await? {
                    let wait = too_many.wait.as_secs();
                    return Err(Error::TooMuch { wait }.into());
                }
                let fetched = media::fetch(&self.outside, address, ACCEPT).await?;
                (fetched.name, fonts::collect(fetched.file).await?)
            }
            _ => return Err(Error::Invalid("send one of `file` and `web_address`".into()).into()),
        };
        fonts::bring(storage, host, caller, About { file, name, like: None }, bytes).await
    }
}

fn about(brought: &Brought) -> Json {
    let design: &Design = &brought.view.design;
    let family = design.fonts().get(&brought.font);
    json!({
        "token": format!("font.{}", brought.font),
        "name": family.map(|family| family.name.as_str()),
        "files": family.map_or(0, |family| family.files.len()),
        "note": FONT_NOTE,
    })
}
