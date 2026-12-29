//! What two people wrote in the same text at the same time, put together (record 0005, step 4).
//!
//! Both began with the same text. What each of them did to it is worked out word by word, and both are done when they are
//! in different places. In the same place, what the one who comes last has written stands right after what they had there
//! before, so that everybody's words follow each other and no word is broken. When both have changed the same words, or
//! somebody goes on after words that aren't there any more, or adds to a text that is another one by now, there's no
//! answer, and somebody has to choose.
//!
//! `text.js` in the dashboard does the same, to undo. The tests of both read `together.json`.

use super::text::{Mark, MarkKind, Text};

/// Above this many pairs of words, everything between the first and the last that differ counts as changed.
const MAX_PAIRS: usize = 4_000_000;

/// How a character looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Shown<'a> {
    link: Option<&'a str>,
    bold: bool,
    italic: bool,
}

type Letters<'a> = Vec<(char, Shown<'a>)>;

/// A text in words. Everything that isn't in a word is a piece by itself.
struct Pieces<'a> {
    letters: Letters<'a>,
    /// Where each piece begins, and the end.
    starts: Vec<usize>,
}

/// The pieces `from` up to `to` of the text that both began with became `start` up to `end` of the other.
#[derive(Debug, Clone, Copy)]
struct Hunk {
    from: usize,
    to: usize,
    start: usize,
    end: usize,
}

/// Whether a character is part of a word: a letter, a digit, an accent that is written after its letter, or an apostrophe.
fn is_in_word(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, '\u{300}'..='\u{36f}' | '\'' | '’')
}

impl<'a> Pieces<'a> {
    fn of(text: &'a Text) -> Self {
        let mut letters: Letters<'a> = text.as_str().chars().map(|letter| (letter, Shown::default())).collect();
        for mark in text.marks() {
            for (_, shown) in letters.iter_mut().take(mark.to).skip(mark.from) {
                match &mark.kind {
                    MarkKind::Link(href) => shown.link = Some(href),
                    MarkKind::Bold => shown.bold = true,
                    MarkKind::Italic => shown.italic = true,
                }
            }
        }
        let is_start = |at: &usize| *at == 0 || !is_in_word(letters[*at].0) || !is_in_word(letters[*at - 1].0);
        let mut starts: Vec<usize> = (0..letters.len()).filter(is_start).collect();
        starts.push(letters.len());
        Self { letters, starts }
    }

    const fn count(&self) -> usize {
        self.starts.len() - 1
    }

    fn between(&self, from: usize, to: usize) -> &[(char, Shown<'a>)] {
        &self.letters[self.starts[from]..self.starts[to]]
    }

    fn is_word(&self, at: usize) -> bool {
        is_in_word(self.letters[self.starts[at]].0)
    }
}

fn says(one: &[(char, Shown<'_>)], other: &[(char, Shown<'_>)]) -> bool {
    one.len() == other.len() && one.iter().zip(other).all(|(one, other)| one.0 == other.0)
}

/// What differs between two texts.
fn hunks(was: &Pieces<'_>, now: &Pieces<'_>) -> Vec<Hunk> {
    let same = |i: usize, j: usize| says(was.between(i, i + 1), now.between(j, j + 1));
    let most = was.count().min(now.count());
    let first = (0..most).take_while(|at| same(*at, *at)).count();
    let last = (0..most - first)
        .take_while(|back| same(was.count() - 1 - back, now.count() - 1 - back))
        .count();
    let (rows, columns) = (was.count() - first - last, now.count() - first - last);
    let mut found: Vec<Hunk> = Vec::new();
    let mut differs = |from: usize, to: usize, start: usize, end: usize| {
        if from == to && start == end {
            return;
        }
        if let Some(before) = found.last_mut() {
            // Two changes with nothing but a space or a comma between them are one.
            if (before.to..from).all(|at| !was.is_word(at)) {
                (before.to, before.end) = (to, end);
                return;
            }
        }
        found.push(Hunk { from, to, start, end });
    };
    if rows == 0 || columns == 0 || rows.saturating_mul(columns) > MAX_PAIRS {
        differs(first, first + rows, first, first + columns);
        return found;
    }
    // How many pieces both have from here to the end.
    let width = columns + 1;
    let mut common = vec![0_u32; (rows + 1) * width];
    for i in (0..rows).rev() {
        for j in (0..columns).rev() {
            common[i * width + j] = if same(first + i, first + j) {
                common[(i + 1) * width + j + 1] + 1
            } else {
                common[(i + 1) * width + j].max(common[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j, mut from, mut start) = (0, 0, 0, 0);
    while i < rows && j < columns {
        if same(first + i, first + j) {
            differs(first + from, first + i, first + start, first + j);
            (i, j) = (i + 1, j + 1);
            (from, start) = (i, j);
        } else if common[(i + 1) * width + j] >= common[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    differs(first + from, first + rows, first + start, first + columns);
    found
}

/// The one of the two that isn't as it was, or nothing when both changed it to something else.
fn changed<T: PartialEq>(was: T, mine: T, theirs: T) -> Option<T> {
    if theirs == was || mine == theirs {
        Some(mine)
    } else if mine == was {
        Some(theirs)
    } else {
        None
    }
}

/// What two people wrote in the same place where nothing was before.
fn both<'a>(mine: &[(char, Shown<'a>)], theirs: &[(char, Shown<'a>)]) -> Letters<'a> {
    // The same words, or the beginning of them, such as what another window of the same person had saved. When both began with
    // a space, one is enough.
    for (part, all) in [(mine, theirs), (theirs, mine)] {
        let is_cut = all.get(part.len()).is_some_and(|next| is_in_word(next.0))
            && part.last().is_some_and(|last| is_in_word(last.0));
        if !is_cut && all.len() >= part.len() && says(part, &all[..part.len()]) {
            return all.to_vec();
        }
    }
    // A comma belongs to the word before it.
    let is_after = |all: &[(char, Shown<'_>)]| all.first().is_some_and(|first| first.0.is_whitespace());
    let (one, other) = if is_after(mine) && !is_after(theirs) {
        (theirs, mine)
    } else {
        (mine, theirs)
    };
    let mut all = one.to_vec();
    if let (Some(end), Some(start)) = (one.last(), other.first())
        && is_in_word(end.0)
        && is_in_word(start.0)
    {
        all.push((' ', Shown::default()));
    }
    all.extend(other);
    all
}

/// Whether `now` is `was` with more after it.
fn goes_on(was: &[(char, Shown<'_>)], now: &[(char, Shown<'_>)]) -> bool {
    now.len() >= was.len() && says(was, &now[..was.len()])
}

/// The texts `mine` and `theirs`, which both were `base`, as one. Nothing when both changed the same words.
pub(crate) fn together(base: &Text, mine: &Text, theirs: &Text) -> Option<Text> {
    if mine == theirs || theirs == base {
        return Some(mine.clone());
    }
    if mine == base {
        return Some(theirs.clone());
    }
    let (base, mine, theirs) = (Pieces::of(base), Pieces::of(mine), Pieces::of(theirs));
    let (my, their) = (hunks(&base, &mine), hunks(&base, &theirs));
    // Somebody wrote another text in the place of all of it. What somebody else added belongs to the text that is gone.
    let is_another = |changes: &[Hunk], text: &Pieces<'_>| {
        matches!(changes, [one] if (one.from, one.to) == (0, base.count()) && {
            let (was, now) = (base.between(0, one.to), text.between(one.start, one.end));
            !was.is_empty() && !now.is_empty() && !goes_on(was, now)
        })
    };
    if !my.is_empty() && !their.is_empty() && (is_another(&my, &mine) || is_another(&their, &theirs)) {
        return None;
    }
    let mut all: Letters<'_> = Vec::new();
    // Where we are in each of the three, and in the changes.
    let (mut at, mut here, mut there, mut i, mut j) = (0, 0, 0, 0, 0);
    // Who wrote what stands last. The words of two people that meet would become one word.
    let mut wrote = None;
    loop {
        let next = my.get(i).map_or(base.count(), |one| one.from);
        let next = next.min(their.get(j).map_or(base.count(), |one| one.from));
        // What nobody wrote in. How it looks can have changed.
        let was = base.between(at, next);
        let (here_now, there_now) = (
            mine.between(here, here + next - at),
            theirs.between(there, there + next - at),
        );
        for ((was, mine), theirs) in was.iter().zip(here_now).zip(there_now) {
            let shown = Shown {
                link: changed(was.1.link, mine.1.link, theirs.1.link)?,
                bold: changed(was.1.bold, mine.1.bold, theirs.1.bold)?,
                italic: changed(was.1.italic, mine.1.italic, theirs.1.italic)?,
            };
            all.push((was.0, shown));
            wrote = None;
        }
        (here, there, at) = (here + next - at, there + next - at, next);
        let (one, other) = (my.get(i), their.get(j));
        let is_place = |hunk: &Hunk| hunk.from == hunk.to;
        if let (Some(one), Some(other)) = (one, other) {
            let (is_one, is_other) = (mine.between(one.start, one.end), theirs.between(other.start, other.end));
            let is_same = (one.from, one.to) == (other.from, other.to);
            if is_same && (is_place(one) || is_one == is_other) {
                all.extend(if is_place(one) {
                    both(is_one, is_other)
                } else {
                    is_one.to_vec()
                });
                wrote = None;
                (at, here, there, i, j) = (one.to, one.end, other.end, i + 1, j + 1);
                continue;
            }
            if one.from < other.to && other.from < one.to {
                return None;
            }
            // Words that go on after some that somebody else has taken away meanwhile. A word that got longer is still there.
            let was = base.between(other.from, other.to);
            if is_place(one) && !is_place(other) && one.from == other.to && !goes_on(was, is_other) {
                return None;
            }
        }
        // The one that is first. At the same place, that is the one that has only added something.
        let is_mine = match (one, other) {
            (None, None) => break,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (Some(one), Some(other)) => (one.from, one.to) < (other.from, other.to),
        };
        let (hunk, text, rest) = if is_mine {
            (my[i], &mine, (&theirs, there))
        } else {
            (their[j], &theirs, (&mine, here))
        };
        if hunk.from != at {
            return None;
        }
        let many = hunk.to - hunk.from;
        // Somebody made it bold, and somebody else wrote something else there.
        if rest.0.between(rest.1, rest.1 + many) != base.between(hunk.from, hunk.to) {
            return None;
        }
        let new = text.between(hunk.start, hunk.end);
        if let (Some((end, _)), Some((start, _))) = (all.last(), new.first())
            && wrote == Some(!is_mine)
            && is_in_word(*end)
            && is_in_word(*start)
        {
            return None;
        }
        all.extend(new);
        if !new.is_empty() {
            wrote = Some(is_mine);
        }
        at = hunk.to;
        if is_mine {
            (here, there, i) = (hunk.end, there + many, i + 1);
        } else {
            (there, here, j) = (hunk.end, here + many, j + 1);
        }
    }
    text_of(&all)
}

/// Letters as a text, when it follows the rules of one: together, two texts can be too long.
fn text_of(letters: &[(char, Shown<'_>)]) -> Option<Text> {
    let mut marks: Vec<Mark> = Vec::new();
    for (from, (_, shown)) in letters.iter().enumerate() {
        let link = shown.link.map(|href| MarkKind::Link(href.to_owned()));
        let kinds = [
            link,
            shown.bold.then_some(MarkKind::Bold),
            shown.italic.then_some(MarkKind::Italic),
        ];
        for kind in kinds.into_iter().flatten() {
            match marks.iter_mut().rev().find(|mark| mark.to == from && mark.kind == kind) {
                Some(mark) => mark.to = from + 1,
                None => marks.push(Mark {
                    from,
                    to: from + 1,
                    kind,
                }),
            }
        }
    }
    Text::new(letters.iter().map(|(letter, _)| letter).collect(), marks).ok()
}

#[cfg(test)]
mod tests {
    use serde_json::Value as Json;

    use super::together;
    use crate::page::Text;

    fn text(json: &Json) -> Text {
        match json {
            Json::String(text) => Text::plain(text.clone()),
            other => Text::from_props(other.as_object().unwrap()).unwrap(),
        }
    }

    #[test]
    fn two_people_write_in_the_same_text() {
        let list: Json = serde_json::from_str(include_str!("together.json")).unwrap();
        for one in list.as_array().unwrap() {
            let [base, mine, theirs] = ["base", "mine", "theirs"].map(|name| text(&one[name]));
            let made = together(&base, &mine, &theirs);
            let wanted = (!one["both"].is_null()).then(|| text(&one["both"]));
            assert_eq!(made, wanted, "{one}");
        }
    }

    /// Two people each write their own words at the end of the same text, a letter at a time, and their saves reach the
    /// site in any order. Each save is what one of them made of what they had sent before.
    #[test]
    fn words_stay_whole_and_in_order_whoever_is_first() {
        let words = [" kari writes some words here", " beatrice also types her own"];
        for seed in 0_u64..400 {
            let mut dice = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            let mut now = Text::plain("First one".into());
            let mut sent = [now.clone(), now.clone()];
            let mut typed = [0, 0];
            while typed[0] < words[0].len() || typed[1] < words[1].len() {
                dice ^= dice << 13;
                dice ^= dice >> 7;
                dice ^= dice << 17;
                let who = usize::from(dice & 1 == 1);
                let many = usize::try_from(dice >> 8 & 7).unwrap() + 1;
                typed[who] = (typed[who] + many).min(words[who].len());
                let mine = Text::plain(format!("First one{}", &words[who][..typed[who]]));
                now = together(&sent[who], &mine, &now).unwrap_or_else(|| panic!("{seed}: {now:?} and {mine:?}"));
                sent[who] = mine;
            }
            for words in words {
                assert!(now.as_str().contains(words.trim()), "{seed}: {now:?}");
            }
        }
    }
}
