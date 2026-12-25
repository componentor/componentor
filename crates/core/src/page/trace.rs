//! Which words of a text someone wrote or took away, and how they made it look, also after others have gone on
//! writing in it (record 0006, decision 17).

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use serde_json::{Value as Json, json};

use super::compare::{Word, push, words};
use super::text::{Mark, MarkKind, Text};

/// Where a piece of a text comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum From {
    /// It's not from the traced ones.
    Others,
    /// They added it.
    Added,
    /// They took it away.
    Removed,
    /// They added it, and others now take all of it away but a space or a sign.
    Leaving,
    /// Others just put it there or gave it its look, and it can still turn out to be something they moved.
    New,
}

/// The marks on a piece of a text, in order.
type Look = Arc<[MarkKind]>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Piece {
    from: From,
    text: String,
    look: Look,
    /// How it would look without the traced changes, when that is different.
    was: Option<Look>,
}

impl Piece {
    fn new(from: From, text: String, look: Look) -> Self {
        Self {
            from,
            text,
            look,
            was: None,
        }
    }

    /// How it looked before the traced ones changed it.
    fn original(&self) -> &Look {
        self.was.as_ref().unwrap_or(&self.look)
    }

    /// It looks like `now` from here on, because of the traced ones or of someone else.
    fn change_look(&mut self, now: &Look, traced: bool) {
        if self.look == *now {
            return;
        }
        let before = std::mem::replace(&mut self.look, Arc::clone(now));
        if self.from != From::Others {
            return;
        }
        let was = self.was.take();
        if !traced && was.is_none() {
            self.from = From::New;
        }
        self.was = if traced {
            Some(was.unwrap_or(before))
        } else {
            // Someone else makes it bold, and the link that was put there is still not theirs.
            was.map(|was| {
                let stays = was.iter().filter(|kind| now.contains(kind) || !before.contains(kind));
                let new = now.iter().filter(|kind| !before.contains(kind));
                let is_new = |kind: &MarkKind| new.clone().any(|new| new.name() == kind.name());
                let mut kinds: Vec<_> = stays.filter(|kind| !is_new(kind)).chain(new.clone()).cloned().collect();
                kinds.sort();
                kinds.into()
            })
        }
        .filter(|was| was != now);
    }
}

/// A link that is in a text now and wasn't, or the other way round, with the words it's on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkChange {
    /// The words.
    pub text: String,
    /// Where it went.
    pub was: Option<String>,
    /// Where it goes.
    pub now: Option<String>,
}

impl LinkChange {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({ "text": self.text, "was": self.was, "now": self.now })
    }
}

/// A text, with what the traced changes did to it.
#[derive(Debug, Clone)]
pub(crate) struct Trace {
    pieces: Vec<Piece>,
}

/// `text` in pieces that look the same all through.
fn pieces_of(text: &Text) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut edges: Vec<usize> = text.marks().iter().flat_map(|mark| [mark.from, mark.to]).collect();
    edges.sort_unstable();
    edges.dedup();
    let mut edges = edges.into_iter().peekable();
    let mut marks = text.marks().iter().peekable();
    // Marks of one kind never overlap, so there are never more than there are kinds.
    let mut on: Vec<&Mark> = Vec::new();
    for (index, character) in text.as_str().chars().enumerate() {
        let is_edge = edges.next_if_eq(&index).is_some();
        if is_edge || index == 0 {
            on.retain(|mark| mark.to > index);
            while let Some(mark) = marks.next_if(|mark| mark.from <= index) {
                on.push(mark);
            }
            let mut look: Vec<MarkKind> = on.iter().map(|mark| mark.kind.clone()).collect();
            look.sort();
            pieces.push(Piece::new(From::Others, String::new(), look.into()));
        }
        if let Some(piece) = pieces.last_mut() {
            piece.text.push(character);
        }
    }
    pieces
}

/// The first `length` bytes of the pieces in `waiting`, which has the first one last.
fn take(waiting: &mut Vec<Piece>, length: usize) -> Option<Piece> {
    let mut piece = waiting.pop()?;
    if piece.text.len() > length {
        let rest = piece.text.split_off(length);
        waiting.push(Piece {
            text: rest,
            ..piece.clone()
        });
    }
    Some(piece)
}

/// Pieces that say and look the same, whatever they were cut into.
fn joined<'a>(pieces: impl Iterator<Item = (&'a str, &'a Look)>) -> Vec<(String, &'a Look)> {
    let mut found: Vec<(String, &Look)> = Vec::new();
    for (text, look) in pieces.filter(|(text, _)| !text.is_empty()) {
        match found.last_mut() {
            Some((last, same)) if *same == look => last.push_str(text),
            _ => found.push((text.to_owned(), look)),
        }
    }
    found
}

/// Forget that `text` was taken away, if it's at the beginning or the end of `gone`. Whether it was.
fn put_back(gone: Option<&mut Piece>, text: &str) -> bool {
    let Some(gone) = gone.filter(|piece| piece.from == From::Removed) else {
        return false;
    };
    let rest = gone.text.strip_prefix(text).or_else(|| gone.text.strip_suffix(text));
    let Some(rest) = rest.map(str::to_owned) else {
        return false;
    };
    // The space after a word goes with it.
    gone.text = if has_word(&rest) || !has_word(text) {
        rest
    } else {
        String::new()
    };
    true
}

fn has_word(text: &str) -> bool {
    text.contains(char::is_alphanumeric)
}

fn words_of(text: &str) -> impl Iterator<Item = &str> {
    let words = text.split(|character: char| !character.is_alphanumeric());
    words.filter(|word| !word.is_empty())
}

/// Tell which of the `pieces` that were added lose their last word to `changes` by someone else. Whoever writes over
/// a word decides about the space around it too.
fn find_leaving(pieces: &mut [Piece], changes: &[Word]) {
    let mut changes = changes.iter().filter_map(|word| match word {
        Word::Same(text) => Some((text.as_str(), true)),
        Word::Removed(text) => Some((text.as_str(), false)),
        Word::Added(_) => None,
    });
    let (mut text, mut stays) = ("", true);
    for piece in pieces.iter_mut().filter(|piece| piece.from != From::Removed) {
        let (mut left, mut keeps_word) = (piece.text.len(), false);
        while left > 0 {
            if text.is_empty() {
                let Some(next) = changes.next() else { return };
                (text, stays) = next;
            }
            let Some((here, rest)) = text.split_at_checked(left.min(text.len())) else {
                return;
            };
            keeps_word |= stays && has_word(here);
            left -= here.len();
            text = rest;
        }
        if piece.from == From::Added && has_word(&piece.text) && !keeps_word {
            piece.from = From::Leaving;
        }
    }
}

fn link_in(look: &Look) -> Option<&str> {
    look.iter().find_map(|kind| match kind {
        MarkKind::Link(href) => Some(href.as_str()),
        _ => None,
    })
}

impl Trace {
    /// A text that nothing traced has touched.
    pub fn new(text: &Text) -> Self {
        Self {
            pieces: pieces_of(text),
        }
    }

    /// What the text says.
    fn text(&self) -> String {
        let there = self.pieces.iter().filter(|piece| piece.from != From::Removed);
        there.map(|piece| piece.text.as_str()).collect()
    }

    /// What it would say without the traced changes.
    fn before(&self) -> impl Iterator<Item = (&str, &Look)> {
        let there = self.pieces.iter().filter(|piece| piece.from != From::Added);
        there.map(|piece| (piece.text.as_str(), piece.original()))
    }

    /// The text without the traced changes: what everybody else made of it. `None` when it's too long to be one.
    pub fn original(&self) -> Option<Text> {
        let (mut text, mut marks, mut at) = (String::new(), Vec::new(), 0);
        for (piece, look) in joined(self.before()) {
            let to = at + piece.chars().count();
            marks.extend(look.iter().map(|kind| Mark {
                from: at,
                to,
                kind: kind.clone(),
            }));
            text.push_str(&piece);
            at = to;
        }
        Text::new(text, marks).ok()
    }

    /// Whether nothing of the traced changes is left: it says and looks as if they had never been made.
    pub fn is_clean(&self) -> bool {
        let there = self.pieces.iter().filter(|piece| piece.from != From::Removed);
        joined(self.before()) == joined(there.map(|piece| (piece.text.as_str(), &piece.look)))
    }

    /// The text is `now`, because of a change that is `traced`, or because of someone else's.
    pub fn change(&mut self, now: &Text, traced: bool) {
        let changes = words(&self.text(), now.as_str());
        if !traced {
            if !self.is_clean() && self.is_written_back(now.as_str(), &changes) {
                self.pieces = pieces_of(now);
                return;
            }
            find_leaving(&mut self.pieces, &changes);
        }
        let mut before: Vec<Piece> = std::mem::take(&mut self.pieces).into_iter().rev().collect();
        let mut after: Vec<Piece> = pieces_of(now).into_iter().rev().collect();
        let mut dropped: Vec<Piece> = Vec::new();
        // Whether the last of those is right before what comes now. Only a part of it can have been taken for something
        // else, such as the beginning of `p-2` for that of `p-3`.
        let mut goes_on = false;
        let mut drop_too = |piece: Piece, goes_on: bool| match dropped.last_mut() {
            Some(last) if goes_on && (last.from, &last.look, &last.was) == (piece.from, &piece.look, &piece.was) => {
                last.text.push_str(&piece.text);
            }
            _ => dropped.push(piece),
        };
        for word in changes {
            let (text, stays) = match &word {
                Word::Added(text) => {
                    let from = if traced { From::Added } else { From::New };
                    if !traced {
                        // What was taken away is there again when someone else writes it once more.
                        let _ = put_back(self.pieces.last_mut(), text) || put_back(before.last_mut(), text);
                    }
                    let mut left = text.len();
                    while left > 0
                        && let Some(piece) = take(&mut after, left)
                    {
                        left -= piece.text.len();
                        self.push(Piece { from, ..piece });
                    }
                    continue;
                }
                Word::Same(text) => (text, true),
                Word::Removed(text) => (text, false),
            };
            let mut left = text.len();
            while left > 0 {
                while let Some(gone) = before.pop_if(|piece| piece.from == From::Removed) {
                    self.push(gone);
                }
                let Some(mut piece) = take(&mut before, left) else {
                    break;
                };
                if stays {
                    let Some(here) = take(&mut after, piece.text.len()) else {
                        break;
                    };
                    // It can be cut where only the old look or only the new one changes.
                    if piece.text.len() > here.text.len() {
                        let rest = piece.text.split_off(here.text.len());
                        before.push(Piece {
                            text: rest,
                            ..piece.clone()
                        });
                    }
                    left -= piece.text.len();
                    if piece.from == From::Leaving {
                        piece.from = From::New;
                    }
                    let is_dropped = !traced && piece.was.is_some() && piece.look != here.look;
                    if is_dropped {
                        drop_too(piece.clone(), goes_on);
                    }
                    goes_on = is_dropped;
                    piece.change_look(&here.look, traced);
                    self.push(piece);
                    continue;
                }
                left -= piece.text.len();
                if piece.from == From::Leaving {
                    piece.from = From::Added;
                }
                let is_dropped = !traced && (piece.from == From::Added || piece.was.is_some());
                if is_dropped {
                    drop_too(piece, goes_on);
                    goes_on = true;
                    continue;
                }
                goes_on = false;
                if traced && piece.from == From::Others {
                    let look = Arc::clone(piece.original());
                    self.push(Piece::new(From::Removed, piece.text, look));
                }
            }
        }
        // What was taken away at the end.
        for gone in before.into_iter().rev() {
            self.push(gone);
        }
        if traced {
            self.put_back_again();
        } else {
            self.find_moved(dropped);
        }
        if self.is_clean() {
            self.pieces = pieces_of(now);
        }
    }

    /// Whether someone else has made of the text what it was without the traced changes, and perhaps changed more in
    /// the same go. `changes` is what they did if they went on from what it says now.
    fn is_written_back(&self, now: &str, changes: &[Word]) -> bool {
        let size = |changes: &[Word]| -> usize {
            let sizes = changes.iter().map(|word| match word {
                Word::Same(_) => 0,
                Word::Added(text) | Word::Removed(text) => text.len(),
            });
            sizes.sum()
        };
        // Changed looks have to be followed one by one.
        if self.pieces.iter().any(|piece| piece.was.is_some()) {
            return false;
        }
        let before: String = self.before().map(|(text, _)| text).collect();
        let since = words(&before, now);
        if size(&since) > size(changes) {
            return false;
        }
        // Everything that was taken away is there again, and no word that was added still is.
        let new = since.iter().filter_map(|word| match word {
            Word::Added(text) => Some(words_of(text)),
            _ => None,
        });
        let new: BTreeSet<&str> = new.flatten().collect();
        let mut kept = Vec::new();
        let mut at = 0;
        for word in &since {
            match word {
                Word::Same(text) => {
                    kept.push(at..at + text.len());
                    at += text.len();
                }
                Word::Removed(text) => at += text.len(),
                Word::Added(_) => {}
            }
        }
        let mut at = 0;
        self.pieces.iter().all(|piece| {
            if piece.from == From::Added {
                return !words_of(&piece.text).any(|word| new.contains(word));
            }
            let here = at..at + piece.text.len();
            at = here.end;
            piece.from != From::Removed || kept.iter().any(|kept| kept.start <= here.start && here.end <= kept.end)
        })
    }

    /// What someone else moves is not theirs for that. So of what they put there, whatever says and looks the same as
    /// something they took away in the same change, is still what the traced ones made of it.
    fn find_moved(&mut self, dropped: Vec<Piece>) {
        for gone in dropped {
            let said = gone.text.trim();
            if !has_word(said) {
                continue;
            }
            let Some((run, at)) = self.find_new(said, &gone.look) else {
                continue;
            };
            let mut rest: Vec<Piece> = self.pieces.splice(run.clone(), []).rev().collect();
            let mut parts = Vec::new();
            for (length, is_it) in [(at, false), (said.len(), true), (usize::MAX, false)] {
                let mut left = length;
                while left > 0
                    && let Some(piece) = take(&mut rest, left)
                {
                    left -= piece.text.len();
                    if !is_it {
                        parts.push(piece);
                    }
                }
                if is_it {
                    parts.push(Piece {
                        text: said.to_owned(),
                        ..gone.clone()
                    });
                }
            }
            self.pieces.splice(run.start..run.start, parts);
        }
        for piece in std::mem::take(&mut self.pieces) {
            let from = if piece.from == From::New {
                From::Others
            } else {
                piece.from
            };
            self.push(Piece { from, ..piece });
        }
    }

    /// Where `said` is among what others just put there: the pieces, and how far into them. A space or a sign between
    /// can be one that was there before.
    fn find_new(&self, said: &str, look: &Look) -> Option<(Range<usize>, usize)> {
        let can_be = |piece: &Piece| {
            let is_between = piece.from == From::Others && piece.was.is_none() && !has_word(&piece.text);
            piece.look == *look && (piece.from == From::New || is_between)
        };
        let mut start = 0;
        while start < self.pieces.len() {
            let length = self.pieces[start..].iter().take_while(|piece| can_be(piece)).count();
            let run = start..start + length;
            let text: String = self.pieces[run.clone()]
                .iter()
                .map(|piece| piece.text.as_str())
                .collect();
            let is_word = |at: usize| {
                let (before, after) = (&text[..at], &text[at + said.len()..]);
                !before.ends_with(char::is_alphanumeric) && !after.starts_with(char::is_alphanumeric)
            };
            if let Some((at, _)) = text.match_indices(said).find(|(at, _)| is_word(*at)) {
                return Some((run, at));
            }
            start = run.end + 1;
        }
        None
    }

    /// Words that the traced ones took away and put there again are as they were.
    fn put_back_again(&mut self) {
        let mut waiting = std::mem::take(&mut self.pieces).into_iter().peekable();
        while let Some(piece) = waiting.next() {
            if piece.from == From::Others {
                self.push(piece);
                continue;
            }
            let mut run = vec![piece];
            while let Some(piece) = waiting.next_if(|piece| piece.from != From::Others) {
                run.push(piece);
            }
            let (gone, new): (Vec<_>, Vec<_>) = run.iter().cloned().partition(|piece| piece.from == From::Removed);
            let text = |pieces: &[Piece]| pieces.iter().map(|piece| piece.text.as_str()).collect::<String>();
            let words = words(&text(&gone), &text(&new));
            // Only a space in both says nothing about the words around it.
            let is_back = |word: &Word| matches!(word, Word::Same(text) if !text.trim().is_empty());
            let is_all_back = words.iter().all(|word| matches!(word, Word::Same(_)));
            if !is_all_back && !words.iter().any(is_back) {
                run.into_iter().for_each(|piece| self.push(piece));
                continue;
            }
            let mut gone: Vec<Piece> = gone.into_iter().rev().collect();
            let mut new: Vec<Piece> = new.into_iter().rev().collect();
            for word in words {
                let (Word::Same(text) | Word::Removed(text) | Word::Added(text)) = &word;
                let mut left = text.len();
                while left > 0 {
                    let next = |pieces: &[Piece]| pieces.last().map_or(left, |piece| piece.text.len()).min(left);
                    let piece = match &word {
                        Word::Removed(_) => take(&mut gone, left),
                        Word::Added(_) => take(&mut new, left),
                        Word::Same(_) => {
                            let length = next(&gone).min(next(&new));
                            take(&mut gone, length)
                                .zip(take(&mut new, length))
                                .map(|(was, now)| Piece {
                                    from: From::Others,
                                    was: Some(was.look).filter(|was| *was != now.look),
                                    ..now
                                })
                        }
                    };
                    let Some(piece) = piece else { break };
                    left -= piece.text.len();
                    self.push(piece);
                }
            }
        }
    }

    fn push(&mut self, piece: Piece) {
        match self.pieces.last_mut() {
            _ if piece.text.is_empty() => {}
            Some(last) if (last.from, &last.look, &last.was) == (piece.from, &piece.look, &piece.was) => {
                last.text.push_str(&piece.text);
            }
            _ => self.pieces.push(piece),
        }
    }

    /// The text word by word. What isn't there any more is in it as removed.
    pub fn words(&self) -> Vec<Word> {
        let mut found = Vec::new();
        for piece in &self.pieces {
            let sort = match piece.from {
                From::Others | From::New => Word::Same,
                From::Added | From::Leaving => Word::Added,
                From::Removed => Word::Removed,
            };
            push(&mut found, sort, &piece.text);
        }
        found
    }

    /// The links that the traced changes put there, took away or sent somewhere else. Other words in a link that
    /// goes where it went are no change of it.
    pub fn links(&self) -> Vec<LinkChange> {
        let mut found: Vec<LinkChange> = Vec::new();
        let mut add = |text: &str, was: Option<&str>, now: Option<&str>| match found.last_mut() {
            Some(last) if (last.was.as_deref(), last.now.as_deref()) == (was, now) => last.text.push_str(text),
            _ => found.push(LinkChange {
                text: text.to_owned(),
                was: was.map(str::to_owned),
                now: now.map(str::to_owned),
            }),
        };
        let mut index = 0;
        // A link that is on both sides of the words, before and now.
        let stays = |index: Option<usize>| {
            let piece = index.and_then(|index| self.pieces.get(index))?;
            let link = link_in(&piece.look)?;
            (piece.from == From::Others && link_in(piece.original()) == Some(link)).then_some(link)
        };
        while let Some(piece) = self.pieces.get(index) {
            if piece.from == From::Others {
                let (was, now) = (link_in(piece.original()), link_in(&piece.look));
                if was != now {
                    add(&piece.text, was, now);
                }
                index += 1;
                continue;
            }
            // Words that took the place of others.
            let start = index;
            while self.pieces.get(index).is_some_and(|piece| piece.from != From::Others) {
                index += 1;
            }
            let around = [stays(start.checked_sub(1)), stays(Some(index))];
            let all = &self.pieces[start..index];
            let of = |from: From| all.iter().filter(move |piece| piece.from == from);
            let has = |from: From, link: &str| of(from).any(|piece| link_in(&piece.look) == Some(link));
            let is_known = |link: &str| around.contains(&Some(link));
            let gone: Vec<&Piece> = of(From::Removed)
                .filter(|piece| link_in(&piece.look).is_some_and(|link| !has(From::Added, link) && !is_known(link)))
                .collect();
            let new: Vec<&Piece> = of(From::Added)
                .filter(|piece| link_in(&piece.look).is_some_and(|link| !has(From::Removed, link) && !is_known(link)))
                .collect();
            if let ([gone], [new]) = (gone.as_slice(), new.as_slice()) {
                add(&new.text, link_in(&gone.look), link_in(&new.look));
                continue;
            }
            for piece in gone {
                add(&piece.text, link_in(&piece.look), None);
            }
            for piece in new {
                add(&piece.text, None, link_in(&piece.look));
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::super::compare::Word::{Added, Removed, Same};
    use super::*;

    fn plain(text: &str) -> Text {
        Text::new(text.into(), vec![]).unwrap()
    }

    /// `text` with a link on `words`, and perhaps something bold.
    fn linked(text: &str, links: &[(&str, &str)], bold: &str) -> Text {
        let mark = |words: &str, kind| {
            let from = text[..text.find(words).unwrap()].chars().count();
            let to = from + words.chars().count();
            Mark { from, to, kind }
        };
        let links = links
            .iter()
            .map(|(words, to)| mark(words, MarkKind::Link((*to).into())));
        let bold = (!bold.is_empty()).then(|| mark(bold, MarkKind::Bold));
        Text::new(text.into(), links.chain(bold).collect()).unwrap()
    }

    fn links(trace: &Trace) -> Vec<(String, Option<String>, Option<String>)> {
        let links = trace.links().into_iter();
        links.map(|link| (link.text, link.was, link.now)).collect()
    }

    #[test]
    fn only_the_traced_words_are_marked() {
        let mut trace = Trace::new(&plain("We close at 16 on Saturdays"));
        trace.change(&plain("We close at 14 on Saturdays"), true);
        let marked = |before: &str, after: &str| {
            vec![
                Same(before.into()),
                Removed("16".into()),
                Added("14".into()),
                Same(after.into()),
            ]
        };
        assert_eq!(trace.words(), marked("We close at ", " on Saturdays"));
        // Someone else goes on writing, before and after it.
        trace.change(&plain("Now we close at 14 on Saturdays, blåbær"), false);
        assert_eq!(trace.words(), marked("Now we close at ", " on Saturdays, blåbær"));
        // They write over the word itself.
        trace.change(&plain("Now we close at 13 on Saturdays, blåbær"), false);
        let words = trace.words();
        assert!(!words.iter().any(|word| matches!(word, Added(_))), "{words:?}");
    }

    #[test]
    fn a_trace_always_says_what_the_text_says() {
        let texts = [
            "",
            "a",
            "a b c",
            "c b a",
            "æ ø å æ",
            "a  b, c.",
            "c. ø",
            "a b c d e f g",
        ];
        let mut trace = Trace::new(&plain(""));
        for step in 0..texts.len().pow(3) {
            let now = texts[(step * 7 + step / 5) % texts.len()];
            trace.change(&plain(now), step % 3 == 0);
            assert_eq!(trace.text(), now);
        }
    }

    #[test]
    fn what_someone_put_in_is_known_until_nothing_of_it_is_left() {
        // Back as it was, in two steps.
        let mut trace = Trace::new(&plain("Close at 16"));
        trace.change(&plain("Close at 14"), true);
        trace.change(&plain("Close at 16"), true);
        assert!(trace.is_clean());
        assert_eq!(trace.words(), [Same("Close at 16".into())]);
        // Back as it was before someone else wrote in it isn't back.
        trace.change(&plain("Close at 14"), true);
        trace.change(&plain("We close at 14"), false);
        trace.change(&plain("Close at 16"), true);
        assert!(!trace.is_clean());
        assert_eq!(trace.original().unwrap(), plain("We close at 16"));
        trace.change(&plain("We close at 16"), true);
        assert!(trace.is_clean());
    }

    #[test]
    fn what_someone_only_moves_is_not_theirs() {
        let mut trace = Trace::new(&Text::plain("one two".into()));
        trace.change(&Text::plain("new one two".into()), true);
        trace.change(&Text::plain("one two new".into()), false);
        assert_eq!(
            trace.words(),
            [Word::Same("one two ".into()), Word::Added("new".into())]
        );
    }

    #[test]
    fn what_someone_moves_is_known_also_when_a_part_of_it_seems_to_have_stayed() {
        let to = "https://t.example";
        // `p-` can be taken for the beginning of another word, before or after it.
        for (before, after) in [
            ("p-1 p-2 p-3", "p-1 p6 p-2"),
            ("p-2 p-3", "p-4 p-2"),
            ("a our shop b c", "a b our shop"),
            ("our shop in town", "in our shop"),
        ] {
            let on = if before.contains("shop") { "our shop" } else { "p-2" };
            let mut trace = Trace::new(&plain(before));
            trace.change(&linked(before, &[(on, to)], ""), true);
            trace.change(&linked(after, &[(on, to)], ""), false);
            assert_eq!(links(&trace), [(on.into(), None, Some(to.into()))], "{before} {after}");
            assert_eq!(trace.original().unwrap(), plain(after));
        }
        // Words, with a space between them that was there.
        let mut trace = Trace::new(&plain("one two three"));
        trace.change(&plain("one new-words two three"), true);
        trace.change(&plain("one other two-four new-words"), false);
        let words = trace.words();
        assert!(words.contains(&Added("new-words".into())), "{words:?}");
        assert_eq!(trace.original().unwrap(), plain("one other two-four "));
        // What someone else wrote stays theirs, also when it says a part of the same.
        let mut trace = Trace::new(&plain("we close late"));
        trace.change(&plain("we close late, close early"), true);
        trace.change(&plain("we close late"), false);
        assert!(trace.is_clean(), "{trace:?}");
    }

    #[test]
    fn whoever_writes_over_a_word_has_the_space_after_it_too() {
        let mut trace = Trace::new(&plain("one two three"));
        trace.change(&plain("one two new three"), true);
        trace.change(&plain("one other new three"), false);
        trace.change(&plain("one two three"), false);
        assert!(trace.is_clean(), "{trace:?}");
        // What was taken away is there again, also between words that begin like it.
        let mut trace = Trace::new(&plain("p-1 p-2 p-3"));
        trace.change(&plain("p-2 p-3"), true);
        trace.change(&plain("p-2 p-5 p-3"), false);
        trace.change(&plain("p-1 p-2 p-3"), false);
        assert!(trace.is_clean(), "{trace:?}");
    }

    #[test]
    fn words_that_are_put_back_around_a_new_one_are_there_once() {
        let mut trace = Trace::new(&plain("p-1 p-2 p-3"));
        trace.change(&plain("p-1 new p-2 p-3"), true);
        trace.change(&plain("new p-3"), true);
        trace.change(&plain("p-1 new p-2 p-3"), false);
        assert_eq!(trace.original().unwrap(), plain("p-1 p-2 p-3"));
    }

    #[test]
    fn what_is_put_back_is_as_it_was() {
        let mut trace = Trace::new(&Text::plain("one two".into()));
        trace.change(&Text::default(), true);
        trace.change(&Text::plain("one two three".into()), true);
        assert_eq!(
            trace.words(),
            [Word::Same("one two".into()), Word::Added(" three".into())]
        );
        // So it's someone else who takes it away now, and not the tool that once did.
        trace.change(&Text::default(), false);
        assert!(trace.is_clean(), "{trace:?}");
    }

    #[test]
    fn a_look_is_traced_like_words() {
        const GOOD: &str = "https://good.example";
        const BAD: &str = "https://bad.example";
        let start = linked("See our shop today", &[("our shop", GOOD)], "");
        let mut trace = Trace::new(&start);
        trace.change(&linked("See our shop now", &[("our shop", BAD)], ""), true);
        let change = |text: &str, was: Option<&str>, now: Option<&str>| {
            (text.to_owned(), was.map(str::to_owned), now.map(str::to_owned))
        };
        assert_eq!(links(&trace), [change("our shop", Some(GOOD), Some(BAD))]);
        // Someone else takes the new word away again and makes some of it bold. The link is still what it was made.
        trace.change(&linked("See our shop today", &[("our shop", BAD)], "shop"), false);
        assert!(!trace.is_clean());
        assert_eq!(links(&trace), [change("our shop", Some(GOOD), Some(BAD))]);
        assert_eq!(
            trace.original().unwrap(),
            linked("See our shop today", &[("our shop", GOOD)], "shop")
        );
        // Then they choose another link themselves.
        let theirs = linked("See our shop today", &[("our shop", "/shop")], "shop");
        trace.change(&theirs, false);
        assert!(trace.is_clean() && links(&trace).is_empty());

        // Other words in the same link are no change of it.
        let mut trace = Trace::new(&start);
        trace.change(&linked("See our new store today", &[("our new store", GOOD)], ""), true);
        assert!(!trace.is_clean() && links(&trace).is_empty(), "{:?}", links(&trace));
        // New words with a link of their own are, and so is a link that is gone with its words.
        let mut trace = Trace::new(&start);
        trace.change(&linked("See this today", &[("this", BAD)], ""), true);
        assert_eq!(links(&trace), [change("this", Some(GOOD), Some(BAD))]);
        trace.change(&plain("See today"), true);
        assert_eq!(links(&trace), [change("our shop", Some(GOOD), None)]);
    }
}
