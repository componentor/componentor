//! The only way to tell everyone something (record 0007, Decision 10): someone with access to the server runs this.

use laravel::console::{Console, command};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;

use super::{Added, LONGEST_KEY, LONGEST_LINK, LONGEST_TEXT, LONGEST_TITLE, New, NewTerms, Problem, id_for};
use crate::emails;
use crate::staff::who_runs_it;
use crate::words::Unusable;

/// Show a notice at the top of every account page. It shows you the text and asks before anything is saved, unless you
/// give it a key with --once.
#[command("notice:add")]
pub async fn add(
    /// The heading, on one line.
    #[arg(long)]
    title: String,
    /// The text. It can have several lines, and no formatting.
    #[arg(long)]
    text: String,
    /// Where to read more: a path such as /terms, or an address with https://. For new terms, the new text.
    #[arg(long)]
    link: Option<String>,
    /// For new terms: the day they start to apply, such as 2027-03-01. At least 30 days ahead.
    #[arg(long, requires = "changes")]
    applies: Option<Date>,
    /// For new terms: where it says what has changed.
    #[arg(long, requires = "applies")]
    changes: Option<String>,
    /// Who you are, for the list.
    #[arg(long)]
    by: String,
    /// For a job that nobody can answer: a short name for this notice, such as counting-2026-12. It counts as your yes.
    /// However often the same command runs, the notice and its emails go out once.
    #[arg(long, value_name = "KEY")]
    once: Option<String>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(by) = who_runs_it(&by, console) else {
        return Ok(1);
    };
    let terms = match (applies, changes) {
        (Some(day), Some(changes_link)) => Some(NewTerms {
            changes_link,
            applies_at: day.to_zoned_datetime(TimeZone::UTC)?.timestamp(),
        }),
        _ => None,
    };
    let notice = match New::check(&title, &text, link.as_deref(), terms) {
        Ok(notice) => notice,
        Err(problem) => {
            console.error(explain(problem));
            return Ok(1);
        }
    };

    let once = match once.as_deref().map(id_for).transpose() {
        Ok(id) => id,
        Err(problem) => {
            console.error(explain(problem));
            return Ok(1);
        }
    };

    console.line(&notice.title);
    console.line("");
    console.line(&notice.text);
    console.line("");
    if let Some(link) = &notice.link {
        console.line(format!("Link: {link}"));
    }
    if let Some(terms) = &notice.terms {
        console.line(format!("What has changed: {}", terms.changes_link));
        let day = terms.applies_at.strftime("%B %-d, %Y");
        console.line(format!("New terms, which apply from {day} (UTC)."));
    }
    if let Some(id) = once {
        match super::went_out(&notice, id).await? {
            Ok(None) => {}
            Ok(Some(at)) => {
                console.info(already(at));
                return Ok(0);
            }
            Err(problem) => {
                console.error(explain(problem));
                return Ok(1);
            }
        }
        // Afterwards the key is used, and the emails could never go out.
        if !emails::arrive().await? {
            console.error(
                "Nothing was saved: nobody would get an email, because no supplier that delivers is set up here. Give \
                 this command the same settings as the running app.",
            );
            return Ok(1);
        }
    }
    let people = match super::readers().await? {
        1 => "1 person".to_owned(),
        count => format!("{count} people"),
    };
    console.line(format!("{people} will see it. It can't be changed or taken back."));
    if emails::arrive().await? {
        console.line("Everyone gets an email about it too, at their contact address.");
    } else {
        console.line("No email is sent about it, because no supplier that delivers is set up.");
    }
    if once.is_none() && !console.confirm("Show it to everyone?").default(false).await? {
        console.info("Nothing was saved.");
        return Ok(1);
    }

    match super::add(&notice, once, &by).await? {
        Ok(Added::Before(at)) => {
            console.info(already(at));
            Ok(0)
        }
        Ok(Added::Now(waiting)) => {
            console.success("It's at the top of every account page now.");
            if waiting > 0 {
                console.info(format!(
                    "{waiting} emails are on their way. The running app sends them."
                ));
            }
            Ok(0)
        }
        Err(problem) => {
            console.error(explain(problem));
            Ok(1)
        }
    }
}

/// List the notices that everyone got.
#[command("notice:list")]
pub async fn list(console: &mut Console) -> laravel::Result<()> {
    let notices = super::all().await?;
    if notices.is_empty() {
        console.info("There are none yet. Use notice:add.");
    }
    for notice in notices {
        let applies = notice.applies_at.map_or_else(String::new, |at| {
            format!(", new terms from {}", at.strftime("%Y-%m-%d"))
        });
        console.line(format!(
            "{} UTC  {}{applies}",
            notice.made_at.strftime("%Y-%m-%d %H:%M"),
            notice.title
        ));
    }
    Ok(())
}

fn already(at: Timestamp) -> String {
    let at = at.strftime("%Y-%m-%d %H:%M");
    format!("This notice went out already, at {at} UTC. Nothing more was saved or sent.")
}

fn explain(problem: Problem) -> String {
    match problem {
        Problem::Title(Unusable::Empty) => "The title is empty.".to_owned(),
        Problem::Title(Unusable::TooLong) => format!("The title can have at most {LONGEST_TITLE} characters."),
        Problem::Text(Unusable::Empty) => "The text is empty.".to_owned(),
        Problem::Text(Unusable::TooLong) => format!("The text can have at most {LONGEST_TEXT} characters."),
        Problem::Link => format!(
            "A link must be a path on this site, such as /terms, or start with https://. It can have at most {LONGEST_LINK} characters."
        ),
        Problem::Key => format!(
            "--once needs a short name of small letters (a to z), digits and hyphens, such as counting-2026-12. It can have at most {LONGEST_KEY} characters."
        ),
        Problem::KeyIsTaken => {
            "Another notice went out with this key. Nothing was saved. Use another key for a new notice.".to_owned()
        }
        Problem::NoLink => "New terms need --link with the address of the new text.".to_owned(),
        Problem::TooSoon => {
            "New terms must start to apply at least 30 whole days from now, because we promise that. Choose a later day."
                .to_owned()
        }
    }
}
