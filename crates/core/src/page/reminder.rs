//! What an element on a page lacks: words for people who listen to it, or words of whoever makes the page.

use serde_json::{Value as Json, json};

use super::BlockId;

/// Something that is missing, and that only whoever writes the page can say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lacks {
    /// What a button or a link is called. One of these settings says it.
    Name(Vec<String>),
    /// What a picture shows.
    Description,
    /// Words of one's own: this is an example that came with something that was made already.
    Words(String),
}

/// An element that lacks something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reminder {
    /// The element.
    pub element: BlockId,
    /// Its type.
    pub ty: String,
    /// What it lacks.
    pub lacks: Lacks,
}

impl Reminder {
    /// It as JSON, with a sentence for whoever can do something about it.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let Self { element, ty, lacks } = self;
        let mut text = None;
        let (lacks, says) = match lacks {
            Lacks::Name(settings) => (
                "name",
                format!(
                    "the `{ty}` {element} has no name, so people who listen to the page don't hear where it goes. Set `{}`",
                    settings.join("` or `")
                ),
            ),
            Lacks::Description => (
                "description",
                format!(
                    "nobody has said what the `{ty}` {element} shows, for people who can't see it. Set `description`, or \
                     `decorative` when it's only decoration"
                ),
            ),
            Lacks::Words(example) => {
                text = Some(example.as_str());
                (
                    "words",
                    format!(
                        "the `{ty}` {element} still says what is only an example. Write what is true for this site"
                    ),
                )
            }
        };
        let mut json = json!({ "element": element.as_str(), "lacks": lacks, "says": says });
        if let Some(text) = text {
            json["text"] = text.into();
        }
        json
    }
}
