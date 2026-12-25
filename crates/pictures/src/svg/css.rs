//! The styles in a drawing. They are split into tokens by the rules of CSS, so `\75rl(` is `url(` here as it is in a
//! browser. Which value counts for an element is decided here, as a browser does it, and `value` writes it anew. So a
//! copy has no style sheets, and no text of a style ever gets into it.

use std::collections::{BTreeSet, HashMap};

use roxmltree::Node;

use super::LeftOut;
use super::link::Link;
use super::lists;
use super::value::{self, Set, Source};
use super::work::{Stop, Work, at_most};
use crate::refused::Found;

/// The most tokens in one style or sheet. Each takes memory.
const MOST_TOKENS: usize = 100_000;
/// Reading one takes as long as this many steps.
const A_TOKEN: u64 = 3;
/// The most bytes that are kept of one token. Fonts inside a drawing are longer, and only their beginning says what they
/// are. No name is.
const LONGEST_TOKEN: usize = 10_000;
/// How many parts a selector has. Each can be tried at every place around an element.
const DEEPEST_SELECTOR: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    Word(String),
    /// Such as `@import`.
    At(String),
    /// Such as `#fff`, and the name of an id in a selector.
    Hash(String),
    Text(String),
    /// With its unit.
    Number(String),
    /// A name and the parenthesis after it.
    Function(String),
    Url(String),
    Space,
    Sign(char),
}

/// Add a letter, if the token isn't too long. One that is gets a letter at its end that is never written.
fn add(token: &mut String, letter: char) {
    if token.len() < LONGEST_TOKEN {
        token.push(letter);
    } else if !token.ends_with('\0') {
        token.push('\0');
    }
}

struct Reader<'a> {
    rest: std::str::Chars<'a>,
}

impl Reader<'_> {
    fn peek(&self) -> Option<char> {
        self.rest.clone().next()
    }

    fn second(&self) -> Option<char> {
        self.rest.clone().nth(1)
    }

    /// The letter that `\` stands for.
    fn escaped(&mut self) -> char {
        let mut code = String::new();
        while let Some(digit) = self.peek().filter(char::is_ascii_hexdigit) {
            if code.len() == 6 {
                break;
            }
            code.push(digit);
            self.rest.next();
        }
        if code.is_empty() {
            return self.rest.next().unwrap_or('\u{fffd}');
        }
        // One space after the number belongs to it.
        if self.peek().is_some_and(is_space) {
            self.rest.next();
        }
        let code = u32::from_str_radix(&code, 16).unwrap_or(0);
        char::from_u32(code).filter(|char| *char != '\0').unwrap_or('\u{fffd}')
    }

    fn word(&mut self) -> String {
        let mut word = String::new();
        while let Some(char) = self.peek() {
            if char == '\\' {
                self.rest.next();
                add(&mut word, self.escaped());
            } else if is_name(char) {
                add(&mut word, char);
                self.rest.next();
            } else {
                break;
            }
        }
        word
    }

    fn text(&mut self, quote: char) -> String {
        let mut text = String::new();
        while let Some(char) = self.rest.next() {
            match char {
                // A line break inside a text is a mistake that ends it.
                _ if is_break(char) => break,
                _ if char == quote => break,
                '\\' if self.peek().is_some_and(is_break) => {
                    self.rest.next();
                }
                '\\' => add(&mut text, self.escaped()),
                _ => add(&mut text, char),
            }
        }
        text
    }

    fn spaces(&mut self) {
        while self.peek().is_some_and(is_space) {
            self.rest.next();
        }
    }

    /// What is in `url(…)`, with or without quotes.
    fn url(&mut self) -> String {
        self.spaces();
        let mut url = String::new();
        if let Some(quote) = self.peek().filter(|char| matches!(char, '"' | '\'')) {
            self.rest.next();
            url = self.text(quote);
        }
        while let Some(char) = self.rest.next() {
            match char {
                ')' => break,
                '\\' => add(&mut url, self.escaped()),
                _ => add(&mut url, char),
            }
        }
        url
    }

    fn number(&mut self) -> String {
        let mut number = String::new();
        let mut last = ' ';
        while let Some(char) = self.peek() {
            let sign = matches!(char, '+' | '-')
                && (number.is_empty() || (matches!(last, 'e' | 'E') && self.second().is_some_and(is_digit)));
            let dot = char == '.' && !number.contains(['.', 'e', 'E']) && self.second().is_some_and(is_digit);
            let power = matches!(char, 'e' | 'E')
                && !number.contains(['e', 'E'])
                && self
                    .second()
                    .is_some_and(|next| is_digit(next) || matches!(next, '+' | '-'));
            if !(char.is_ascii_digit() || sign || dot || power) {
                break;
            }
            add(&mut number, char);
            last = char;
            self.rest.next();
        }
        if self.peek() == Some('%') {
            self.rest.next();
            add(&mut number, '%');
        } else if self.peek().is_some_and(|char| char.is_ascii_alphabetic()) {
            self.word().chars().for_each(|char| add(&mut number, char));
        }
        number
    }

    fn next(&mut self) -> Option<Token> {
        let char = self.peek()?;
        let second = self.second();
        let third = self.rest.clone().nth(2);
        let digit_follows = second.is_some_and(is_digit) || (second == Some('.') && third.is_some_and(is_digit));
        Some(match char {
            _ if is_space(char) => {
                self.spaces();
                Token::Space
            }
            '/' if second == Some('*') => {
                self.rest.nth(1);
                while let Some(char) = self.rest.next() {
                    if char == '*' && self.peek() == Some('/') {
                        self.rest.next();
                        break;
                    }
                }
                Token::Space
            }
            '"' | '\'' => {
                self.rest.next();
                Token::Text(self.text(char))
            }
            '0'..='9' => Token::Number(self.number()),
            '+' | '-' if digit_follows => Token::Number(self.number()),
            '.' if second.is_some_and(is_digit) => Token::Number(self.number()),
            '#' if second.is_some_and(|next| is_name(next) || next == '\\') => {
                self.rest.next();
                Token::Hash(self.word())
            }
            '@' => {
                self.rest.next();
                Token::At(self.word().to_ascii_lowercase())
            }
            _ if is_name(char) || char == '\\' => {
                let word = self.word();
                if self.peek() != Some('(') {
                    return Some(Token::Word(word));
                }
                self.rest.next();
                let name = word.to_ascii_lowercase();
                if name == "url" {
                    Token::Url(self.url())
                } else {
                    Token::Function(name)
                }
            }
            _ => {
                self.rest.next();
                Token::Sign(char)
            }
        })
    }
}

pub fn is_name(char: char) -> bool {
    char.is_ascii_alphanumeric() || matches!(char, '-' | '_') || !char.is_ascii()
}

pub fn is_digit(char: char) -> bool {
    char.is_ascii_digit()
}

/// What CSS calls a space. Others, such as the one that keeps two words on a line, are letters of a name to it.
fn is_space(char: char) -> bool {
    char == ' ' || char == '\t' || is_break(char)
}

fn is_break(char: char) -> bool {
    matches!(char, '\n' | '\r' | '\u{c}')
}

pub fn tokens(text: &str, work: &mut Work) -> Result<Vec<Token>, Stop> {
    let mut reader = Reader { rest: text.chars() };
    let mut tokens = Vec::new();
    while let Some(token) = reader.next() {
        work.spend(A_TOKEN)?;
        at_most(tokens.len(), MOST_TOKENS)?;
        tokens.push(token);
    }
    Ok(tokens)
}

/// Something in a style that would fetch or run anything. Looked for everywhere, also in what is left out.
pub fn danger(text: &str, work: &mut Work) -> Result<Option<Found>, Stop> {
    // Most values are a number or a color.
    if !text.contains(['(', '@', '\\', ':']) {
        return Ok(None);
    }
    let tokens = tokens(text, work)?;
    let mut takes_address = false;
    for (at, token) in tokens.iter().enumerate() {
        let found = match token {
            Token::At(name) if name == "import" => Some(Found::External),
            Token::Url(url) => Link::new(url).danger(),
            // These take an address as a plain text.
            Token::Function(name) => {
                takes_address = matches!(
                    name.trim_start_matches("-webkit-"),
                    "src" | "image" | "image-set" | "cross-fade"
                ) || (takes_address && name == "type");
                (name == "expression").then_some(Found::Script)
            }
            Token::Text(url) if takes_address => match Link::new(url) {
                // The kind of a picture, such as `type("image/png")`.
                Link::Outside if url.starts_with("image/") => None,
                link => link.danger(),
            },
            // Old browsers ran code from these.
            Token::Word(name)
                if matches!(name.to_ascii_lowercase().as_str(), "behavior" | "-moz-binding")
                    && matches!(tokens.get(at + 1), Some(Token::Sign(':') | Token::Space)) =>
            {
                Some(Found::Script)
            }
            Token::Sign(';' | '}') => {
                takes_address = false;
                None
            }
            _ => None,
        };
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(None)
}

/// The same for the value of an attribute. The rest of its rule isn't there, but nothing in it needs that.
pub fn danger_in_attribute(name: &str, value: &str, work: &mut Work) -> Result<Option<Found>, Stop> {
    // Other attributes are never read as a style: `url(…)` in a text for people fetches nothing.
    if name == "style" || value::is_property(name) || lists::OTHER_STYLES.contains(&name) {
        danger(value, work)
    } else {
        Ok(None)
    }
}

/// `var(--name, #fff)` is what a page has set for the name, or else `#fff`. A picture has no page around it, so here
/// it's the second. None when there is no second.
pub fn without_variables(tokens: &[Token], depth: u8) -> Option<Vec<Token>> {
    let mut found = Vec::new();
    let mut rest = tokens;
    while let [first, after @ ..] = rest {
        rest = after;
        if !matches!(first, Token::Function(name) if name == "var") {
            found.push(first.clone());
            continue;
        }
        let mut open = 0_u32;
        let end = after.iter().position(|token| match token {
            Token::Function(_) | Token::Sign('(') => {
                open += 1;
                false
            }
            Token::Sign(')') if open > 0 => {
                open -= 1;
                false
            }
            other => *other == Token::Sign(')'),
        })?;
        let comma = after[..end].iter().position(|token| *token == Token::Sign(','))?;
        let instead = trim(&after[comma + 1..end]);
        found.extend(without_variables(instead, depth.checked_sub(1)?)?);
        rest = &after[end + 1..];
    }
    Some(found)
}

/// What is said about one property, with how much it counts against others.
#[derive(Debug, Clone, PartialEq)]
struct Declaration {
    set: Set,
    important: bool,
}

/// `fill:red;stroke:blue`, of which only what is on the lists is kept.
fn declarations(tokens: &[Token], source: Source, left_out: &mut BTreeSet<LeftOut>) -> Vec<Declaration> {
    let mut found: Vec<Declaration> = Vec::new();
    for declaration in split(tokens, ';') {
        let declaration = trim(declaration);
        let [Token::Word(property), rest @ ..] = declaration else {
            if !declaration.is_empty() {
                left_out.insert(LeftOut::Styles);
            }
            continue;
        };
        let [Token::Sign(':'), value @ ..] = trim(rest) else {
            left_out.insert(LeftOut::Styles);
            continue;
        };
        let property = property.to_ascii_lowercase();
        if property.starts_with("animation") || property.starts_with("transition") {
            left_out.insert(LeftOut::Motion);
            continue;
        }
        let mut value = trim(value);
        let mut important = false;
        if let [before @ .., Token::Sign('!'), Token::Word(word)]
        | [before @ .., Token::Sign('!'), Token::Space, Token::Word(word)] = value
            && word.eq_ignore_ascii_case("important")
        {
            value = trim(before);
            important = true;
        }
        let Some(sets) = value::property(&property, value, source) else {
            if value::is_property(&property) || property.starts_with("--") {
                left_out.insert(LeftOut::Styles);
            }
            continue;
        };
        for set in sets {
            // Only the last one counts, unless an earlier one is more important.
            let before = found.iter().position(|other| other.set.name == set.name);
            match before {
                Some(at) if found[at].important && !important => {}
                Some(at) => found[at] = Declaration { set, important },
                None => found.push(Declaration { set, important }),
            }
        }
    }
    found
}

/// A rule of a style sheet.
#[derive(Debug)]
struct Rule {
    selectors: Vec<Selector>,
    declarations: Vec<Declaration>,
}

/// Every style sheet of a drawing, one after the other.
#[derive(Debug, Default)]
pub struct Sheets {
    rules: Vec<Rule>,
    /// The rules that can be for an element with this id, this class or this name, each with the number of its selector.
    /// So not every rule has to be compared with every element.
    ids: HashMap<String, Vec<(usize, usize)>>,
    classes: HashMap<String, Vec<(usize, usize)>>,
    elements: HashMap<String, Vec<(usize, usize)>>,
    any: Vec<(usize, usize)>,
}

/// How much a value counts. What is written in the element itself comes after every rule, and the attributes before.
type Rank = (bool, u8, [usize; 3], usize);

impl Sheets {
    pub fn read(&mut self, text: &str, left_out: &mut BTreeSet<LeftOut>, work: &mut Work) -> Result<(), Stop> {
        for rule in sheet(text, left_out, work)? {
            let number = self.rules.len();
            for (at, selector) in rule.selectors.iter().enumerate() {
                let last = &selector.last;
                let places = if let Some(id) = &last.id {
                    self.ids.entry(id.clone()).or_default()
                } else if let Some(class) = last.classes.first() {
                    self.classes.entry(class.clone()).or_default()
                } else if let Some(element) = &last.element {
                    self.elements.entry(element.clone()).or_default()
                } else {
                    &mut self.any
                };
                places.push((number, at));
            }
            self.rules.push(rule);
        }
        Ok(())
    }

    /// What counts for an element in the end, for each property that anything is said about.
    pub fn of(&self, node: Node, left_out: &mut BTreeSet<LeftOut>, work: &mut Work) -> Result<Vec<Set>, Stop> {
        let mut found: Vec<(Rank, Set)> = Vec::new();
        let mut add = |rank: Rank, set: Set, work: &mut Work| {
            work.spend(1 + found.len() as u64 / 8)?;
            match found.iter_mut().find(|(_, other)| other.name == set.name) {
                Some(other) if other.0 > rank => {}
                Some(other) => *other = (rank, set),
                None => found.push((rank, set)),
            }
            Ok(())
        };
        for attribute in node.attributes().filter(|attribute| attribute.namespace().is_none()) {
            let name = attribute.name();
            if !value::is_property(name) {
                continue;
            }
            let text = attribute.value();
            let tokens = tokens(text, work)?;
            match value::property(name, trim(&tokens), Source::Attribute) {
                Some(sets) => {
                    for set in sets {
                        add((false, 0, [0; 3], 0), set, work)?;
                    }
                }
                None if text.trim().is_empty() => {}
                None => {
                    left_out.insert(LeftOut::Styles);
                }
            }
        }
        if !self.rules.is_empty() {
            let of =
                |map: &HashMap<String, Vec<(usize, usize)>>, name: &str| map.get(name).cloned().unwrap_or_default();
            let mut places = self.any.clone();
            places.extend(of(&self.elements, node.tag_name().name()));
            places.extend(node.attribute("id").map(|id| of(&self.ids, id)).unwrap_or_default());
            for class in classes(node) {
                work.spend(1)?;
                places.extend(of(&self.classes, class));
            }
            for (rule, selector) in places {
                let selector = &self.rules[rule].selectors[selector];
                if !selector.matches(node, work)? {
                    continue;
                }
                for declaration in &self.rules[rule].declarations {
                    let rank = (declaration.important, 1, selector.weight, rule);
                    add(rank, declaration.set.clone(), work)?;
                }
            }
        }
        if let Some(text) = node.attribute("style") {
            for declaration in declarations(&tokens(text, work)?, Source::Own, left_out) {
                add((declaration.important, 2, [0; 3], 0), declaration.set, work)?;
            }
        }
        Ok(found.into_iter().map(|(_, set)| set).collect())
    }
}

fn classes<'a>(node: Node<'a, '_>) -> impl Iterator<Item = &'a str> {
    node.attribute("class").unwrap_or_default().split_ascii_whitespace()
}

/// What an element must have for a part of a selector: `path.a.b#c`.
#[derive(Debug, Default, Clone, PartialEq)]
struct Part {
    element: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
}

/// How a part of a selector is related to the one after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// Somewhere around it.
    Around,
    Parent,
    /// Right before it.
    Before,
    /// Somewhere before it.
    Earlier,
}

/// Which elements a rule is for.
#[derive(Debug, Default, PartialEq)]
struct Selector {
    /// What the element itself must have.
    last: Part,
    /// What must be around it or before it, from the inside out.
    others: Vec<(Way, Part)>,
    /// How many ids, classes and names it has. The rule with more of them counts.
    weight: [usize; 3],
}

impl Part {
    fn matches(&self, node: Node, work: &mut Work) -> Result<bool, Stop> {
        let others = self.id.as_ref().map_or(0, String::len) + self.element.as_ref().map_or(0, String::len);
        work.spend(1 + others as u64 / 32)?;
        if self
            .element
            .as_deref()
            .is_some_and(|name| name != node.tag_name().name())
            || self.id.as_deref().is_some_and(|id| Some(id) != node.attribute("id"))
        {
            return Ok(false);
        }
        for class in &self.classes {
            // Comparing long names takes longer.
            work.spend(1 + node.attribute("class").map_or(0, str::len) as u64 / 32)?;
            if !classes(node).any(|its| its == class) {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl Selector {
    fn matches(&self, node: Node, work: &mut Work) -> Result<bool, Stop> {
        Ok(self.last.matches(node, work)? && matches_others(&self.others, node, work)?)
    }
}

fn matches_others(others: &[(Way, Part)], node: Node, work: &mut Work) -> Result<bool, Stop> {
    let [(way, part), rest @ ..] = others else {
        return Ok(true);
    };
    let next = |node: &Node<'_, '_>| match way {
        Way::Around | Way::Parent => node.parent_element().map(|node| node.id()),
        Way::Before | Way::Earlier => node.prev_sibling_element().map(|node| node.id()),
    };
    let mut at = next(&node);
    while let Some(id) = at {
        let Some(other) = node.document().get_node(id) else {
            break;
        };
        if part.matches(other, work)? && matches_others(rest, other, work)? {
            return Ok(true);
        }
        if matches!(way, Way::Parent | Way::Before) {
            break;
        }
        at = next(&other);
    }
    Ok(false)
}

fn sheet(text: &str, left_out: &mut BTreeSet<LeftOut>, work: &mut Work) -> Result<Vec<Rule>, Stop> {
    let tokens = tokens(text, work)?;
    let mut rest = trim(&tokens);
    let mut rules = Vec::new();
    while let Some(first) = rest.first() {
        let at_rule = matches!(first, Token::At(_));
        let end = rest
            .iter()
            .position(|token| *token == Token::Sign('{') || (at_rule && *token == Token::Sign(';')));
        let Some(end) = end else {
            left_out.insert(LeftOut::Styles);
            break;
        };
        let (before, after) = (&rest[..end], &rest[end + 1..]);
        let mut inside: &[Token] = &[];
        if rest[end] == Token::Sign('{') {
            let close = closing(after);
            inside = &after[..close];
            rest = trim(after.get(close + 1..).unwrap_or(&[]));
        } else {
            rest = trim(after);
        }
        if let Token::At(name) = first {
            match name.as_str() {
                "charset" | "namespace" => {}
                "font-face" => {
                    left_out.insert(LeftOut::Fonts);
                }
                _ if name.ends_with("keyframes") => {
                    left_out.insert(LeftOut::Motion);
                }
                _ => {
                    left_out.insert(LeftOut::Styles);
                }
            }
            continue;
        }
        let selectors: Vec<_> = split(before, ',').filter_map(|part| selector(trim(part))).collect();
        if selectors.len() != split(before, ',').count() {
            left_out.insert(LeftOut::Styles);
        }
        let declarations = declarations(inside, Source::Sheet, left_out);
        if !selectors.is_empty() && !declarations.is_empty() {
            rules.push(Rule {
                selectors,
                declarations,
            });
        }
    }
    Ok(rules)
}

/// Where the `}` is that ends what these begin with.
fn closing(tokens: &[Token]) -> usize {
    let mut open = 0_u32;
    for (at, token) in tokens.iter().enumerate() {
        match token {
            Token::Sign('{') => open += 1,
            Token::Sign('}') if open == 0 => return at,
            Token::Sign('}') => open -= 1,
            _ => {}
        }
    }
    tokens.len()
}
/// Elements, classes and ids, and which are inside or next to which. The rest, such as what the pointer is over, never
/// happens in a picture.
fn selector(tokens: &[Token]) -> Option<Selector> {
    let mut selector = Selector::default();
    let mut part = Part::default();
    // Whether the next word begins a new part.
    let mut fresh = true;
    let mut rest = tokens;
    while let [first, after @ ..] = rest {
        rest = after;
        match (first, after.first()) {
            (Token::Word(name), _) if fresh => {
                part.element = Some(name.clone());
                selector.weight[2] += 1;
            }
            (Token::Sign('*'), _) if fresh => {}
            (Token::Hash(name), _) if part.id.is_none() => {
                part.id = Some(name.clone());
                selector.weight[0] += 1;
            }
            (Token::Sign('.'), Some(Token::Word(name))) => {
                part.classes.push(name.clone());
                selector.weight[1] += 1;
                rest = &after[1..];
            }
            (Token::Space | Token::Sign('>' | '+' | '~'), Some(_)) if !fresh => {
                let mut way = Way::Around;
                let mut next = tokens.len() - rest.len() - 1;
                while let Some(sign @ (Token::Space | Token::Sign('>' | '+' | '~'))) = tokens.get(next) {
                    let other = match sign {
                        Token::Sign('>') => Way::Parent,
                        Token::Sign('+') => Way::Before,
                        Token::Sign('~') => Way::Earlier,
                        _ => way,
                    };
                    if way != Way::Around && *sign != Token::Space {
                        return None;
                    }
                    way = other;
                    next += 1;
                }
                rest = &tokens[next..];
                selector.others.push((way, std::mem::take(&mut part)));
                fresh = true;
                continue;
            }
            _ => return None,
        }
        fresh = false;
    }
    if fresh || selector.others.len() > DEEPEST_SELECTOR {
        return None;
    }
    selector.last = part;
    selector.others.reverse();
    Some(selector)
}

pub fn split(tokens: &[Token], sign: char) -> impl Iterator<Item = &[Token]> {
    tokens.split(move |token| *token == Token::Sign(sign))
}

pub fn trim(mut tokens: &[Token]) -> &[Token] {
    while let [Token::Space, rest @ ..] | [rest @ .., Token::Space] = tokens {
        tokens = rest;
    }
    tokens
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use std::time::Duration;

    use roxmltree::{Document, Node};

    use super::Sheets;
    use crate::clock::Clock;
    use crate::refused::Found;
    use crate::svg::LeftOut;
    use crate::svg::work::Work;

    fn work() -> Work {
        Work::new(Clock::new(Duration::MAX))
    }

    fn danger(text: &str) -> Option<Found> {
        super::danger(text, &mut work()).unwrap()
    }

    #[test]
    fn whatever_fetches_or_runs_is_found_however_it_is_written() {
        for text in [
            "@import 'a.css'",
            "@\\69mport 'a.css'",
            "fill:url(https://example.com/a)",
            "fill:URL( 'https://example.com/a' )",
            "fill:\\75\\72\\6c(https://example.com/a)",
            "fill:u/**/rl(x);stroke:url(//example.com)",
            "fill:url(a.svg#b)",
            "fill:var(--a,url(https://example.com/a))",
            "background:image-set('https://example.com/a' 1x)",
            "background:-webkit-image-set(\"a.png\" 1x)",
            "@font-face{src:url(a.woff)}",
            "@media print{a{b:url(a.png)}}",
            ".a:hover{cursor:url(a.cur),auto}",
        ] {
            assert_eq!(danger(text), Some(Found::External), "{text}");
        }
        assert_eq!(danger("fill:url( java\\\nscript:a)"), Some(Found::CodeLink));
        assert_eq!(danger("fill:url('javascript:a')"), Some(Found::CodeLink));
        assert_eq!(danger("width:expression(alert(1))"), Some(Found::Script));
        assert_eq!(danger("behavior:url(#a)"), Some(Found::Script));
        for text in [
            "fill:url(#a)",
            "fill:#fff",
            "/* url(https://example.com) */ fill:red",
            "font-family:'https://example.com'",
            "@font-face{src:url(data:font/woff2;base64,AAAA)}",
        ] {
            assert_eq!(danger(text), None, "{text}");
        }
    }

    fn found(sheet: &str, drawing: &str) -> Vec<String> {
        let mut sheets = Sheets::default();
        let mut left_out = BTreeSet::new();
        sheets.read(sheet, &mut left_out, &mut work()).unwrap();
        let document = Document::parse(drawing).unwrap();
        let last = document.descendants().rfind(Node::is_element).unwrap();
        let sets = sheets.of(last, &mut left_out, &mut work()).unwrap();
        sets.iter().map(|set| format!("{}:{}", set.name, set.text())).collect()
    }

    #[test]
    fn the_value_that_counts_is_that_of_a_browser() {
        for (sheet, drawing, expected) in [
            (
                "",
                "<a style='fill:none;-x:none; stroke : red !important;stroke:blue'/>",
                "fill:none stroke:red",
            ),
            // An attribute counts least, then the rules, then the element's own style.
            ("*{fill:red}", "<a fill='blue'/>", "fill:red"),
            ("#x{fill:red}", "<a id='x' style='fill:blue'/>", "fill:blue"),
            ("a{fill:red!important}", "<a style='fill:blue'/>", "fill:red"),
            ("a{fill:red!important}", "<a style='fill:blue!important'/>", "fill:blue"),
            // More ids before more classes before more names, and then the last one.
            (".b{fill:red}a{fill:blue}", "<a class='b'/>", "fill:red"),
            (".b{fill:red}.b{fill:blue}", "<a class='b'/>", "fill:blue"),
            ("#x{fill:red}.b.c{fill:blue}", "<a id='x' class='b c'/>", "fill:red"),
            // What a browser doesn't understand is as if it weren't there.
            (".b{fill:nothing}a{fill:blue}", "<a class='b'/>", "fill:blue"),
            // What is around it or before it.
            ("g a{fill:red}", "<g><b><a/></b></g>", "fill:red"),
            ("g > a{fill:red}", "<g><b><a/></b></g>", ""),
            ("g>b>a{fill:red}", "<g><b><a/></b></g>", "fill:red"),
            ("g b a{fill:red}", "<g><c><b/><a/></c></g>", ""),
            ("b+a{fill:red}", "<g><b/><a/></g>", "fill:red"),
            ("b+a{fill:red}", "<g><b/><c/><a/></g>", ""),
            ("b ~ a{fill:red}", "<g><b/><c/><a/></g>", "fill:red"),
            (".b,.c{fill:red}", "<a class='x c'/>", "fill:red"),
            (".b:hover{fill:red}@media print{a{fill:red}}", "<a class='b'/>", ""),
        ] {
            assert_eq!(found(sheet, drawing).join(" "), expected, "{sheet} {drawing}");
        }
    }

    #[test]
    fn what_a_sheet_loses_is_said() {
        for (sheet, expected) in [
            ("@charset 'utf-8';.a{fill:red}", &[][..]),
            ("@font-face{font-family:F;src:url(data:font/woff,A)}", &[LeftOut::Fonts]),
            ("@media print{.a{fill:red}}", &[LeftOut::Styles]),
            ("@keyframes a{to{fill:red}}.a{animation:a 1s}", &[LeftOut::Motion]),
            (".a{color:var(--b)}", &[]),
            (":root{--b:red}.a{color:var(--b)}", &[LeftOut::Styles]),
        ] {
            let mut left_out = BTreeSet::new();
            Sheets::default().read(sheet, &mut left_out, &mut work()).unwrap();
            assert_eq!(left_out.into_iter().collect::<Vec<_>>(), expected, "{sheet}");
        }
    }
}
