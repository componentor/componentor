//! Plugins that may say no before something is written. One that can't answer is a no as well, so that nothing gets past it
//! by breaking it (Decisions 8 and 9).

use componentor_core::content::template;
use componentor_core::operations::{Objection, Planned, Proposal};
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::Hook;
use componentor_plugin_sdk::hooks::{Asked, Verdict};
use futures_util::future::join_all;
use serde_json::Value;

use super::Handler;
use crate::changes::uuid;

/// A reason that is longer is cut.
const LONGEST: usize = 500;

/// Who objects to it. All of them are asked at once, so it takes as long as the slowest.
pub(crate) async fn objections(proposal: &Proposal<'_>) -> laravel::Result<Vec<Objection>> {
    let set = crate::plugins::here().await?;
    let hook = match proposal.planned {
        Planned::Publish => Hook::PrePublishPost,
        Planned::Trash => Hook::PreTrashPost,
    };
    let handlers = set.at(hook);
    // Templates are the look of the site. A plugin that says no to everything would keep people from repairing it.
    let entries = proposal.entries.iter();
    let entries: Vec<_> = entries.filter(|(post, _)| post.post_type != template::TYPE).collect();
    if handlers.is_empty() || entries.is_empty() {
        return Ok(Vec::new());
    }
    let asked = entries.iter().map(|(post, page)| Asked {
        entry: super::entry(post, None),
        title: post.title.clone(),
        text: page.to_plain_text(),
    });
    let input = serde_json::to_value(asked.collect::<Vec<_>>())?;
    let person = uuid(proposal.person);
    let ask = async |Handler { plugin, function, .. }: &Handler| {
        let read = |answer: Value| {
            let verdicts: Vec<Verdict> = serde_json::from_value(answer).map_err(|error| error.to_string())?;
            match verdicts.len() == entries.len() {
                true => Ok(verdicts),
                false => Err("it must answer with one verdict for each".to_owned()),
            }
        };
        let answer = plugin
            .call_and_read(Some(person), Purpose::Saving, function, &input, read)
            .await;
        let objection = |why, about| Objection {
            from: plugin.entry.slug.clone(),
            why,
            about,
        };
        match answer {
            Ok(verdicts) => {
                let all = verdicts.into_iter().zip(&entries);
                all.filter_map(|(verdict, (post, _))| match verdict {
                    Verdict::Yes => None,
                    Verdict::No(why) => Some(objection(Some(short(&why)), proposal.other.then(|| post.title.clone()))),
                })
                .collect()
            }
            Err(why) => {
                tracing::warn!(plugin = plugin.entry.slug, hook = hook.name(), %why, "a check didn't answer");
                vec![objection(None, None)]
            }
        }
    };
    Ok(join_all(handlers.iter().map(ask)).await.into_iter().flatten().collect())
}

/// On one line, not too long, and without what turns a text around.
pub(in crate::plugins) fn short(why: &str) -> String {
    let words: Vec<_> = why.split_whitespace().collect();
    let turns = |sign: char| matches!(sign, '\u{61c}' | '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let shown = |sign: &char| !sign.is_control() && !turns(*sign);
    words.join(" ").chars().filter(shown).take(LONGEST).collect()
}
