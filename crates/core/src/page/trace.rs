//! Which words of a text someone wrote or took away, and how they made it look, also after others have gone on
//! writing in it (record 0006, decision 17).

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

use serde_json::{Value as Json, json};

use super::compare::{Word, push, words_within};
use super::effort::Effort;
use super::linked::Linked;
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

/// Cutting a text in so many places is no work to speak of.
const FEW: usize = 8;

/// The marks on a piece of a text, in order.
type Look = Arc<[MarkKind]>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Piece {
    from: From,
    text: String,
    look: Look,
    /// How it would look without the traced changes, when that is different.
    was: Option<Look>,
    /// Whether others chose the link on words that the traced ones added.
    is_link_theirs: bool,
}

impl Piece {
    fn new(from: From, text: String, look: Look) -> Self {
        Self {
            from,
            text,
            look,
            was: None,
            is_link_theirs: false,
        }
    }

    /// How it looked before the traced ones changed it.
    fn original(&self) -> &Look {
        self.was.as_ref().unwrap_or(&self.look)
    }

    /// Whether `other` can be one piece with it.
    fn is_like(&self, other: &Self) -> bool {
        (self.from, self.is_link_theirs) == (other.from, other.is_link_theirs)
            && (&self.look, &self.was) == (&other.look, &other.was)
    }

    /// It looks like `now` from here on, because of the traced ones or of someone else.
    fn change_look(&mut self, now: &Look, traced: bool) {
        if self.look == *now {
            return;
        }
        let before = std::mem::replace(&mut self.look, Arc::clone(now));
        if self.from != From::Others {
            if link_in(&before) != link_in(now) {
                self.is_link_theirs = !traced && link_in(now).is_some();
            }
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
///
/// It's for showing who wrote what, and never for storing a text: that is always one from the history.
#[derive(Debug, Clone)]
pub(crate) struct Trace {
    pieces: Vec<Piece>,
    now: Text,
    /// Whether it's known who wrote each word. It isn't any more when a change wasn't followed word by word, because the
    /// text was too long for that or there was no work left. Then nothing is said about any word of it.
    is_known: bool,
    /// What it was before the first traced change that is still in it.
    start: Text,
    /// Whether others have changed it since then.
    is_shared: bool,
    linked: Linked,
    /// The words that were there before the traced ones, and those that others wrote since.
    others: BTreeSet<String>,
    /// Those of them that the traced ones took out at some time.
    taken: BTreeSet<String>,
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

impl Piece {
    const fn is_added(&self) -> bool {
        matches!(self.from, From::Added | From::Leaving)
    }
}

/// The words of `text` with where they are, in bytes.
fn places(text: &str) -> impl Iterator<Item = (Range<usize>, &str)> {
    let mut at = 0;
    let words = text.split_inclusive(|character: char| !character.is_alphanumeric());
    words.filter_map(move |part| {
        let start = at;
        at += part.len();
        let word = part.trim_end_matches(|character: char| !character.is_alphanumeric());
        (!word.is_empty()).then(|| (start..start + word.len(), word))
    })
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

/// `look` with the link that `other` has.
fn with_link_of(look: &Look, other: &Look) -> Look {
    let is_link = |kind: &&MarkKind| matches!(kind, MarkKind::Link(_));
    let rest = look.iter().filter(|kind| !is_link(kind));
    let mut kinds: Vec<_> = rest.chain(other.iter().filter(is_link)).cloned().collect();
    kinds.sort();
    kinds.into()
}

impl Trace {
    /// A text that nothing traced has touched.
    pub fn new(text: &Text) -> Self {
        Self {
            pieces: pieces_of(text),
            now: text.clone(),
            is_known: true,
            start: text.clone(),
            is_shared: false,
            linked: Linked::new(text),
            others: words_of(text.as_str()).map(str::to_owned).collect(),
            taken: BTreeSet::new(),
        }
    }

    /// The links that are other ones in `now` than in `was`, for comparing two versions. Where the words aren't followed one
    /// by one, all of them are one replacement: nobody asks who wrote them.
    pub fn links_between(was: &Text, now: &Text, effort: &Effort) -> Vec<LinkChange> {
        let mut trace = Self::new(was);
        trace.follow(now, true, false, effort);
        trace.changed_links()
    }

    /// What it would say without the traced changes.
    fn before(&self) -> impl Iterator<Item = (&str, &Look)> {
        let there = self.pieces.iter().filter(|piece| piece.from != From::Added);
        there.map(|piece| (piece.text.as_str(), piece.original()))
    }

    /// Whether others have changed the text since the first traced change that is still in it.
    pub const fn is_shared(&self) -> bool {
        self.is_shared
    }

    /// The text without the traced changes: what everybody else made of it. `None` when nobody knows. Perhaps it never was
    /// so, and then nobody is told that it was.
    #[cfg(test)]
    fn original(&self) -> Option<Text> {
        if !self.is_known {
            return None;
        }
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
        self.is_known && joined(self.before()) == joined(there.map(|piece| (piece.text.as_str(), &piece.look)))
    }

    /// The text is `now`, because of a change that is `traced`, or because of someone else's.
    pub fn change(&mut self, now: &Text, traced: bool, effort: &Effort) {
        effort.reads_anyway(self.now.as_str().len() + now.as_str().len());
        // Nothing that the traced ones did is in it, so whatever others do to it is theirs.
        if !traced && self.is_clean() {
            *self = Self::new(now);
            return;
        }
        self.is_shared |= !traced;
        self.linked.change(&self.now, now, traced);
        // As it was before all of them. When a traced change takes away what others wrote since, that is one.
        let is_back = *now == self.start && !(traced && self.is_shared);
        self.is_known = self.is_known && self.follow(now, traced, true, effort);
        if is_back || self.is_clean() {
            *self = Self::new(now);
        } else if !self.is_known {
            self.pieces = pieces_of(now);
        }
        self.now = now.clone();
    }

    /// Follow each word to `now`. False when that isn't possible, because the text is too long or no work is left. When it's
    /// `strict`, it ends there, and what is known of the text is of no use any more.
    fn follow(&mut self, now: &Text, traced: bool, strict: bool, effort: &Effort) -> bool {
        let text = self.now.as_str();
        let (mut changes, is_exact) = words_within(text, now.as_str(), effort);
        // The texts are cut in as many places as this, and what is left of them is copied each time.
        let cuts = changes.len() + self.pieces.len() + 2 * now.marks().len();
        // What was taken away stays here, and a long history can have more and more of it.
        let gone = self.pieces.iter().filter(|piece| piece.from == From::Removed);
        let gone: usize = gone.map(|piece| piece.text.len()).sum();
        let is_followed =
            (cuts <= FEW || effort.read(text.len() + now.as_str().len(), cuts)) && (gone == 0 || effort.read(gone, 1));
        if strict && !(is_exact && is_followed) {
            return false;
        }
        if !is_followed {
            changes = vec![Word::Removed(text.to_owned()), Word::Added(now.as_str().to_owned())];
        }
        for change in &changes {
            match change {
                Word::Added(text) if !traced => self.others.extend(words_of(text).map(str::to_owned)),
                Word::Removed(text) if traced => {
                    let words = words_of(text).filter(|word| self.others.contains(*word));
                    self.taken.extend(words.map(str::to_owned));
                }
                _ => {}
            }
        }
        if !traced {
            match self.is_written_back(now.as_str(), &changes, effort) {
                None => return false,
                Some(true) => {
                    self.pieces = pieces_of(now);
                    return true;
                }
                Some(false) => {}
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
            Some(last) if goes_on && last.is_like(&piece) => {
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
            return self.put_back_again(effort);
        }
        let length = self.pieces.iter().map(|piece| piece.text.len()).sum();
        let moved = dropped.iter().filter(|gone| has_word(&gone.text)).count();
        // Each is looked for in all pieces and in what they say.
        if !(effort.read(length, moved) && effort.spend(self.pieces.len().saturating_mul(moved))) {
            return false;
        }
        self.find_moved(dropped);
        true
    }

    /// Whether someone else has made of the text what it was without the traced changes, and perhaps changed more in
    /// the same go. `changes` is what they did if they went on from what it says now.
    /// `None` when that can't be compared word by word.
    fn is_written_back(&self, now: &str, changes: &[Word], effort: &Effort) -> Option<bool> {
        let size = |changes: &[Word]| -> usize {
            let sizes = changes.iter().map(|word| match word {
                Word::Same(_) => 0,
                Word::Added(text) | Word::Removed(text) => text.len(),
            });
            sizes.sum()
        };
        // Changed looks have to be followed one by one.
        if self.pieces.iter().any(|piece| piece.was.is_some()) {
            return Some(false);
        }
        let before: String = self.before().map(|(text, _)| text).collect();
        let (since, is_exact) = words_within(&before, now, effort);
        if !is_exact {
            return None;
        }
        if size(&since) > size(changes) {
            return Some(false);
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
        Some(self.pieces.iter().all(|piece| {
            if piece.from == From::Added {
                return !words_of(&piece.text).any(|word| new.contains(word));
            }
            let here = at..at + piece.text.len();
            at = here.end;
            if piece.from != From::Removed {
                return true;
            }
            // They are in order.
            let next = kept.partition_point(|kept| kept.start <= here.start);
            next.checked_sub(1).is_some_and(|last| here.end <= kept[last].end)
        }))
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

    /// Words that the traced ones took away and put there again are as they were. False when some weren't compared word by
    /// word.
    fn put_back_again(&mut self, effort: &Effort) -> bool {
        let mut is_exact = true;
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
            let (gone_text, new_text) = (text(&gone), text(&new));
            let (words, is_compared) = words_within(&gone_text, &new_text, effort);
            let is_followed =
                is_compared && (words.len() <= FEW || effort.read(gone_text.len() + new_text.len(), words.len()));
            is_exact &= is_followed;
            // Only a space in both says nothing about the words around it.
            let is_back = |word: &Word| matches!(word, Word::Same(text) if !text.trim().is_empty());
            let is_all_back = words.iter().all(|word| matches!(word, Word::Same(_)));
            if !is_all_back && !(is_followed && words.iter().any(is_back)) {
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
                            take(&mut gone, length).zip(take(&mut new, length)).map(|(was, now)| {
                                let was = if now.is_link_theirs {
                                    with_link_of(&was.look, &now.look)
                                } else {
                                    was.look
                                };
                                Piece {
                                    from: From::Others,
                                    was: Some(was).filter(|was| *was != now.look),
                                    is_link_theirs: false,
                                    ..now
                                }
                            })
                        }
                    };
                    let Some(piece) = piece else { break };
                    left -= piece.text.len();
                    self.push(piece);
                }
            }
        }
        is_exact
    }

    fn push(&mut self, piece: Piece) {
        match self.pieces.last_mut() {
            _ if piece.text.is_empty() => {}
            Some(last) if last.is_like(&piece) => {
                last.text.push_str(&piece.text);
            }
            _ => self.pieces.push(piece),
        }
    }

    /// The text word by word. What isn't there any more is in it as removed. When nobody knows who wrote what, it says
    /// so of no word.
    ///
    /// A word that the traced ones took out and put in again, there or somewhere else, isn't said to be theirs, with the
    /// signs around it, and one that only a part is known of isn't either.
    pub fn words(&self) -> Vec<Word> {
        let now = self.now.as_str();
        let mut kept = self.kept().into_iter().peekable();
        let mut found = Vec::new();
        let mut at = 0;
        for piece in &self.pieces {
            if piece.from == From::Removed {
                push(&mut found, Word::Removed, &piece.text);
                continue;
            }
            let end = at + piece.text.len();
            while at < end {
                while kept.next_if(|place| place.end <= at).is_some() {}
                let (to, is_kept) = match kept.peek().filter(|place| place.start < end) {
                    Some(place) if place.start <= at => (place.end.min(end), true),
                    Some(place) => (place.start, false),
                    None => (end, false),
                };
                let is_theirs = piece.is_added() && !is_kept;
                push(
                    &mut found,
                    if is_theirs { Word::Added } else { Word::Same },
                    &now[at..to],
                );
                at = to;
            }
        }
        found
    }

    /// Where the text looks added and nothing is said about it, in order.
    fn kept(&self) -> Vec<Range<usize>> {
        let mut at = 0;
        let mut others = Vec::new();
        for piece in self.pieces.iter().filter(|piece| piece.from != From::Removed) {
            let here = at..at + piece.text.len();
            at = here.end;
            if !piece.is_added() {
                others.push(here);
            }
        }
        let mut kept = Vec::new();
        let (mut last, mut is_last_theirs, mut is_last_kept) = (0, false, false);
        for (place, word) in places(self.now.as_str()) {
            let first = others.partition_point(|other| other.end <= place.start);
            let there = others[first..].iter().take_while(|other| other.start < place.end);
            let known: usize = there
                .map(|other| other.end.min(place.end) - other.start.max(place.start))
                .sum();
            let is_theirs = known == 0 && !self.taken.contains(word);
            let is_kept = known < place.len() && !is_theirs;
            if (is_kept || is_last_kept) && !is_theirs && !is_last_theirs {
                kept.push(last..place.start);
            }
            if is_kept {
                kept.push(place.clone());
            }
            (last, is_last_theirs, is_last_kept) = (place.end, is_theirs, is_kept);
        }
        if is_last_kept {
            kept.push(last..at);
        }
        kept
    }

    /// The links that the traced changes put there, took away or sent somewhere else. One that is in the text is always
    /// named when nobody but the traced ones can have made it, whoever wrote its words, and never when others did.
    pub fn links(&self) -> Vec<LinkChange> {
        let theirs = self.linked.of_the_traced(&self.now);
        if !self.is_known {
            return theirs;
        }
        let addresses =
            |links: &[LinkChange]| -> BTreeSet<String> { links.iter().filter_map(|link| link.now.clone()).collect() };
        let mut found = self.changed_links();
        let known = addresses(&theirs);
        found.retain(|link| link.now.as_ref().is_none_or(|to| known.contains(to)));
        let named = addresses(&found);
        let is_unseen = |link: &LinkChange| link.now.as_ref().is_some_and(|to| !named.contains(to));
        let unseen: Vec<_> = theirs.into_iter().filter(is_unseen).collect();
        found.extend(unseen);
        found
    }

    /// The links that are different on the words that are known. Other words in a link that goes where it went are no change
    /// of it.
    fn changed_links(&self) -> Vec<LinkChange> {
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
            let links_of = |from: From| {
                of(from)
                    .filter(|piece| !piece.is_link_theirs)
                    .filter_map(|piece| link_in(&piece.look))
                    .collect::<BTreeSet<&str>>()
            };
            let (added, removed) = (links_of(From::Added), links_of(From::Removed));
            let is_known = |link: &str| around.contains(&Some(link));
            let gone: Vec<&Piece> = of(From::Removed)
                .filter(|piece| link_in(&piece.look).is_some_and(|link| !added.contains(link) && !is_known(link)))
                .collect();
            let new: Vec<&Piece> = of(From::Added)
                .filter(|piece| !piece.is_link_theirs)
                .filter(|piece| link_in(&piece.look).is_some_and(|link| !removed.contains(link) && !is_known(link)))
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
        trace.change(&plain("We close at 14 on Saturdays"), true, &Effort::default());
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
        trace.change(
            &plain("Now we close at 14 on Saturdays, blåbær"),
            false,
            &Effort::default(),
        );
        assert_eq!(trace.words(), marked("Now we close at ", " on Saturdays, blåbær"));
        // They write over the word itself.
        trace.change(
            &plain("Now we close at 13 on Saturdays, blåbær"),
            false,
            &Effort::default(),
        );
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
            trace.change(&plain(now), step % 3 == 0, &Effort::default());
            assert_eq!(trace.now.as_str(), now);
        }
    }

    #[test]
    fn what_someone_put_in_is_known_until_nothing_of_it_is_left() {
        // Back as it was, in two steps.
        let mut trace = Trace::new(&plain("Close at 16"));
        trace.change(&plain("Close at 14"), true, &Effort::default());
        trace.change(&plain("Close at 16"), true, &Effort::default());
        assert!(trace.is_clean());
        assert_eq!(trace.words(), [Same("Close at 16".into())]);
        // Back as it was before someone else wrote in it isn't back.
        trace.change(&plain("Close at 14"), true, &Effort::default());
        trace.change(&plain("We close at 14"), false, &Effort::default());
        trace.change(&plain("Close at 16"), true, &Effort::default());
        assert!(!trace.is_clean());
        assert_eq!(trace.original().unwrap(), plain("We close at 16"));
        trace.change(&plain("We close at 16"), true, &Effort::default());
        assert!(trace.is_clean());
    }

    #[test]
    fn what_someone_only_moves_is_not_theirs() {
        let mut trace = Trace::new(&Text::plain("one two".into()));
        trace.change(&Text::plain("new one two".into()), true, &Effort::default());
        trace.change(&Text::plain("one two new".into()), false, &Effort::default());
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
            trace.change(&linked(before, &[(on, to)], ""), true, &Effort::default());
            trace.change(&linked(after, &[(on, to)], ""), false, &Effort::default());
            assert_eq!(links(&trace), [(on.into(), None, Some(to.into()))], "{before} {after}");
            assert_eq!(trace.original().unwrap(), plain(after));
        }
        // Words, with a space between them that was there.
        let mut trace = Trace::new(&plain("one two three"));
        trace.change(&plain("one new-words two three"), true, &Effort::default());
        trace.change(&plain("one other two-four new-words"), false, &Effort::default());
        let words = trace.words();
        assert!(words.contains(&Added("new-words".into())), "{words:?}");
        assert_eq!(trace.original().unwrap(), plain("one other two-four "));
        // What someone else wrote stays theirs, also when it says a part of the same.
        let mut trace = Trace::new(&plain("we close late"));
        trace.change(&plain("we close late, close early"), true, &Effort::default());
        trace.change(&plain("we close late"), false, &Effort::default());
        assert!(trace.is_clean(), "{trace:?}");
    }

    #[test]
    fn whoever_writes_over_a_word_has_the_space_after_it_too() {
        let mut trace = Trace::new(&plain("one two three"));
        trace.change(&plain("one two new three"), true, &Effort::default());
        trace.change(&plain("one other new three"), false, &Effort::default());
        trace.change(&plain("one two three"), false, &Effort::default());
        assert!(trace.is_clean(), "{trace:?}");
        // What was taken away is there again, also between words that begin like it.
        let mut trace = Trace::new(&plain("p-1 p-2 p-3"));
        trace.change(&plain("p-2 p-3"), true, &Effort::default());
        trace.change(&plain("p-2 p-5 p-3"), false, &Effort::default());
        trace.change(&plain("p-1 p-2 p-3"), false, &Effort::default());
        assert!(trace.is_clean(), "{trace:?}");
    }

    #[test]
    fn words_that_are_put_back_around_a_new_one_are_there_once() {
        let mut trace = Trace::new(&plain("p-1 p-2 p-3"));
        trace.change(&plain("p-1 new p-2 p-3"), true, &Effort::default());
        trace.change(&plain("new p-3"), true, &Effort::default());
        trace.change(&plain("p-1 new p-2 p-3"), false, &Effort::default());
        assert_eq!(trace.original().unwrap(), plain("p-1 p-2 p-3"));
    }

    #[test]
    fn what_is_put_back_is_as_it_was() {
        let mut trace = Trace::new(&Text::plain("one two".into()));
        trace.change(&Text::default(), true, &Effort::default());
        trace.change(&Text::plain("one two three".into()), true, &Effort::default());
        assert_eq!(
            trace.words(),
            [Word::Same("one two".into()), Word::Added(" three".into())]
        );
        // So it's someone else who takes it away now, and not the tool that once did.
        trace.change(&Text::default(), false, &Effort::default());
        assert!(trace.is_clean(), "{trace:?}");
    }

    #[test]
    fn a_look_is_traced_like_words() {
        const GOOD: &str = "https://good.example";
        const BAD: &str = "https://bad.example";
        let start = linked("See our shop today", &[("our shop", GOOD)], "");
        let mut trace = Trace::new(&start);
        trace.change(
            &linked("See our shop now", &[("our shop", BAD)], ""),
            true,
            &Effort::default(),
        );
        let change = |text: &str, was: Option<&str>, now: Option<&str>| {
            (text.to_owned(), was.map(str::to_owned), now.map(str::to_owned))
        };
        assert_eq!(links(&trace), [change("our shop", Some(GOOD), Some(BAD))]);
        // Someone else takes the new word away again and makes some of it bold. The link is still what it was made.
        trace.change(
            &linked("See our shop today", &[("our shop", BAD)], "shop"),
            false,
            &Effort::default(),
        );
        assert!(!trace.is_clean());
        assert_eq!(links(&trace), [change("our shop", Some(GOOD), Some(BAD))]);
        assert_eq!(
            trace.original().unwrap(),
            linked("See our shop today", &[("our shop", GOOD)], "shop")
        );
        // Then they choose another link themselves.
        let theirs = linked("See our shop today", &[("our shop", "/shop")], "shop");
        trace.change(&theirs, false, &Effort::default());
        assert!(trace.is_clean() && links(&trace).is_empty());

        // Other words in the same link are no change of it.
        let mut trace = Trace::new(&start);
        trace.change(
            &linked("See our new store today", &[("our new store", GOOD)], ""),
            true,
            &Effort::default(),
        );
        assert!(!trace.is_clean() && links(&trace).is_empty(), "{:?}", links(&trace));
        // New words with a link of their own are, and so is a link that is gone with its words.
        let mut trace = Trace::new(&start);
        trace.change(
            &linked("See this today", &[("this", BAD)], ""),
            true,
            &Effort::default(),
        );
        assert_eq!(links(&trace), [change("this", Some(GOOD), Some(BAD))]);
        trace.change(&plain("See today"), true, &Effort::default());
        assert_eq!(links(&trace), [change("our shop", Some(GOOD), None)]);
    }

    /// When nobody knows who wrote the words, a link that only a tool can have made is still named.
    #[test]
    fn a_tools_link_is_named_with_no_work_left() {
        let (to, theirs) = ("https://t.example", "https://p.example");
        let nothing = left(0);
        let start = linked("one our shop two", &[("two", theirs)], "");
        let mut trace = Trace::new(&start);
        let both = [("our shop", to), ("two", theirs)];
        trace.change(&linked("one our shop two", &both, ""), true, &nothing);
        trace.change(&linked("ONE our shop two THREE", &both, ""), false, &nothing);
        assert!(!trace.is_known && trace.words() == [Same("ONE our shop two THREE".into())]);
        assert_eq!(links(&trace), [("our shop".into(), None, Some(to.into()))]);
        // Somebody writes in the link, and it still goes where the tool sent it.
        let both = [("our own shop", to), ("two", theirs)];
        trace.change(&linked("ONE our own shop two THREE", &both, ""), false, &nothing);
        assert_eq!(links(&trace), [("our own shop".into(), None, Some(to.into()))]);
        // They put one more to there, and that one is theirs.
        let both = [("ONE", to), ("our own shop", to), ("two", theirs)];
        trace.change(&linked("ONE our own shop two THREE", &both, ""), false, &nothing);
        assert_eq!(links(&trace), [("our own shop".into(), None, Some(to.into()))]);
        // As it was before, nothing of the tool is left.
        trace.change(&start, false, &nothing);
        assert!(trace.is_clean() && trace.is_known);
    }

    /// What a tool only puts somewhere else is a person's there too, with its signs. What it writes next to it isn't.
    #[test]
    fn what_a_tool_only_moves_is_not_the_tools() {
        let mut trace = Trace::new(&plain("one two three x,y"));
        trace.change(&plain("one x,y two three"), true, &Effort::default());
        assert!(
            trace.words().iter().all(|word| !matches!(word, Added(_))),
            "{:?}",
            trace.words()
        );
        assert!(!trace.is_clean());
        // A sign of its own is.
        let mut trace = Trace::new(&plain("one two three"));
        trace.change(&plain("one two, three"), true, &Effort::default());
        assert_eq!(
            trace.words(),
            [Same("one two".into()), Added(",".into()), Same(" three".into())]
        );
    }

    /// How many histories to try. More of them with `HISTORIES=100 cargo test --release`, which is so many times as many.
    fn seeds(usual: u64) -> u64 {
        std::env::var("HISTORIES").map_or(1, |times| times.parse().unwrap()) * usual
    }

    /// Whatever people and tools do, and however much work is left: nothing that a person wrote is said to be a tool's.
    /// What a person took away is new when a tool puts it there again (record 0006, "As built").
    #[test]
    fn nothing_that_a_person_wrote_is_a_tools() {
        let (mut known, mut unknown, mut marked) = (0, 0, 0);
        for seed in 0..seeds(3_000) {
            let dice = super::super::tests::Dice::new(seed);
            let effort = left([0, 40, 300, 1_500, 6_000, Effort::most()][dice.below(6)]);
            let mut next = 0;
            let mut words: Vec<String> = (0..8).map(|word| format!("p{word}00")).collect();
            let mut earlier: Vec<Text> = vec![plain(&words.join(" "))];
            let mut trace = Trace::new(&earlier[0]);
            let mut again = BTreeSet::new();
            for step in 0..8 {
                let traced = step == 0 || dice.below(2) == 0;
                let who = if traced { 't' } else { 'p' };
                let now = if dice.below(5) == 0 {
                    // Back to what it was before.
                    dice.one(&earlier).clone()
                } else {
                    for _ in 0..=dice.below(3) {
                        let at = dice.below(words.len() + 1);
                        match dice.below(4) {
                            0 if at < words.len() => drop(words.remove(at)),
                            1 if at < words.len() => {
                                let word = words.remove(at);
                                words.insert(dice.below(words.len() + 1), word);
                            }
                            2 if at < words.len() => {
                                next += 1;
                                words[at] = format!("{who}{next}x");
                            }
                            _ => {
                                next += 1;
                                words.insert(at, format!("{who}{next}x"));
                            }
                        }
                    }
                    let said = words.join([" ", " ", ", "][dice.below(3)]);
                    let mut marks = Vec::new();
                    if said.len() > 3 {
                        let mut mark = |kind| {
                            let from = dice.below(said.len() - 1);
                            let to = (from + 1 + dice.below(said.len() - from)).min(said.len());
                            marks.push(Mark { from, to, kind });
                        };
                        if dice.below(3) == 0 {
                            mark(MarkKind::Bold);
                        }
                        if dice.below(4) == 0 {
                            mark(MarkKind::Link(format!("https://{who}{}.example", dice.below(2))));
                        }
                    }
                    Text::new(said, marks).unwrap()
                };
                words = words_of(now.as_str()).map(str::to_owned).collect();
                for word in words_of(now.as_str()).filter(|word| words_of(trace.now.as_str()).all(|one| one != *word)) {
                    if traced {
                        again.insert(word.to_owned());
                    } else {
                        again.remove(word);
                    }
                }
                trace.change(&now, traced, &effort);
                assert_eq!(trace.now, now);
                if trace.is_known {
                    known += 1
                } else {
                    unknown += 1
                }
                let mut at = 0;
                for word in trace.words() {
                    let (Same(text) | Added(text)) = &word else { continue };
                    let here = at..at + text.len();
                    at = here.end;
                    if !matches!(word, Added(_)) {
                        continue;
                    }
                    for (place, word) in places(now.as_str()) {
                        if place.start < here.end && here.start < place.end {
                            marked += 1;
                            assert!(
                                word.starts_with('t') || again.contains(word),
                                "seed {seed} step {step}: {word} in {trace:?}"
                            );
                        }
                    }
                }
                earlier.push(now);
            }
        }
        assert!(
            known > 1_000 && unknown > 1_000 && marked > 1_000,
            "{known} {unknown} {marked}"
        );
    }

    /// Many links and many places where the look changes, which each cut the text once more.
    #[test]
    fn the_look_of_a_text_takes_only_so_much_work() {
        let text = "a ".repeat(4_000);
        let look = |odd: usize| {
            let mark = |at: usize| Mark {
                from: at * 4 + odd,
                to: at * 4 + odd + 1,
                kind: MarkKind::Link(format!("/{at}")),
            };
            Text::new(text.clone(), (0..1_990).map(mark).collect()).unwrap()
        };
        let effort = Effort::default();
        let mut trace = Trace::new(&look(0));
        for step in 0..100 {
            trace.change(&look(step % 4), step % 3 == 0, &effort);
            assert_eq!(trace.now.as_str(), text);
            let _ = trace.links();
        }
        assert!(effort.spent() <= Effort::most());
    }

    /// An effort with this much left.
    fn left(steps: usize) -> Effort {
        let effort = Effort::default();
        assert!(effort.spend(Effort::most() - steps));
        effort
    }

    fn added(trace: &Trace) -> Vec<String> {
        let words = trace.words().into_iter().filter_map(|word| match word {
            Added(text) => Some(text),
            _ => None,
        });
        words
            .flat_map(|text| words_of(&text).map(str::to_owned).collect::<Vec<_>>())
            .collect()
    }

    /// Histories in which everybody has words of their own, words move, and the look changes, also in the middle of a word.
    /// With little or no work left, no word of a person is said to be a tool's that isn't with all the work there is.
    #[test]
    fn review_no_word_of_a_person_is_a_tools_with_little_work_left() {
        let mut wrong = Vec::new();
        for seed in 0..seeds(6_000) {
            let dice = super::super::tests::Dice::new(seed);
            let has_looks = seed % 2 == 1;
            let little = left([0, 0, 50, 300, 1_500][dice.below(5)]);
            let all = Effort::default();
            let mut next = 0;
            let mut words: Vec<String> = (0..8).map(|word| format!("p{word}00")).collect();
            let start = plain(&words.join(" "));
            let (mut trace, mut known) = (Trace::new(&start), Trace::new(&start));
            for step in 0..7 {
                let traced = step == 0 || dice.below(2) == 0;
                for _ in 0..dice.below(4) {
                    let at = dice.below(words.len() + 1);
                    match dice.below(3) {
                        0 if at < words.len() => drop(words.remove(at)),
                        1 if at < words.len() => {
                            let word = words.remove(at);
                            words.insert(dice.below(words.len() + 1), word);
                        }
                        _ => {
                            next += 1;
                            words.insert(at, format!("{}{next}x", if traced { 't' } else { 'p' }));
                        }
                    }
                }
                let said = words.join(" ");
                let mut marks = Vec::new();
                if has_looks && said.len() > 3 && dice.below(2) == 0 {
                    let from = dice.below(said.len() - 1);
                    let to = from + 1 + dice.below(said.len() - from);
                    marks.push(Mark {
                        from,
                        to: to.min(said.len()),
                        kind: MarkKind::Bold,
                    });
                }
                let now = Text::new(said, marks).unwrap();
                trace.change(&now, traced, &little);
                known.change(&now, traced, &all);
                assert_eq!(trace.now, now);
                let (some, right) = (added(&trace), added(&known));
                let is_wrong = |word: &&String| word.starts_with('p') && !right.contains(word);
                if let Some(word) = some.iter().find(is_wrong) {
                    wrong.push(format!(
                        "looks {has_looks} seed {seed} step {step}: {word} in {trace:?}"
                    ));
                    break;
                }
            }
        }
        let plain = wrong.iter().filter(|one| one.starts_with("looks false")).count();
        assert!(
            wrong.is_empty(),
            "{} wrong, {plain} of them without looks; {}",
            wrong.len(),
            wrong.iter().min_by_key(|one| one.len()).unwrap()
        );
    }

    /// A person changes a tool's text and changes it back. Taking the tool's change back then stores this text.
    #[test]
    fn review_what_was_there_before_a_tool_is_not_there_twice() {
        for steps in [Effort::most(), 0] {
            let effort = left(steps);
            let mut trace = Trace::new(&plain("we bake rye bread every day"));
            for (now, traced) in [
                ("we bake good bread every day", true),
                ("Now we bake good bread each day", false),
                ("we bake good bread every day", false),
            ] {
                trace.change(&plain(now), traced, &effort);
            }
            // Or nobody knows, and then nothing is said of it.
            if let Some(original) = trace.original() {
                assert_eq!(original.as_str(), "we bake rye bread every day", "{steps} steps left");
            }
        }
    }

    /// A tool and a person link to the same address.
    #[test]
    fn review_a_persons_link_is_not_a_tools() {
        let to = "https://t.example";
        for steps in [Effort::most(), 0] {
            let effort = left(steps);
            let mut trace = Trace::new(&plain("one shop two"));
            trace.change(&linked("one shop two", &[("shop", to)], ""), true, &effort);
            trace.change(
                &linked("one shop two three", &[("shop", to), ("three", to)], ""),
                false,
                &effort,
            );
            assert_eq!(
                links(&trace),
                [("shop".into(), None, Some(to.into()))],
                "{steps} steps left"
            );
        }
    }
}
