//! CSS as what it's made of: words, signs, and what is in brackets.

use cssparser::{Parser, Token};

/// More levels of brackets than anybody writes, and few enough for every stack.
const MOST_DEEP: usize = 40;

/// What is wrong, at this byte.
#[derive(Debug)]
pub(super) struct Wrong {
    pub at: usize,
    pub says: String,
}

pub(super) type Result<T> = std::result::Result<T, Wrong>;

pub(super) fn wrong<T>(at: usize, says: impl Into<String>) -> Result<T> {
    Err(Wrong { at, says: says.into() })
}

/// One part of a text of CSS.
#[derive(Debug, Clone)]
pub(super) struct Piece<'i> {
    /// Where it begins.
    pub at: usize,
    /// It, as it was written. Of something in brackets, the bracket that opens it.
    pub source: &'i str,
    pub is: Is<'i>,
}

#[derive(Debug, Clone)]
pub(super) enum Is<'i> {
    /// One space or more.
    Space,
    /// Anything that has nothing in it.
    One(Token<'i>),
    /// What is in brackets, with what opens it. That is also the name of a function.
    Block(Token<'i>, Vec<Piece<'i>>),
}

impl<'i> Piece<'i> {
    pub const fn is_space(&self) -> bool {
        matches!(self.is, Is::Space)
    }

    pub fn word(&self) -> Option<&str> {
        match &self.is {
            Is::One(Token::Ident(word)) => Some(word),
            _ => None,
        }
    }

    pub fn is_sign(&self, sign: char) -> bool {
        match (&self.is, sign) {
            (Is::One(Token::Colon), ':') | (Is::One(Token::Semicolon), ';') | (Is::One(Token::Comma), ',') => true,
            (Is::One(Token::Delim(own)), sign) => *own == sign,
            _ => false,
        }
    }

    /// What is in `{}`.
    pub fn braces(&self) -> Option<&[Self]> {
        match &self.is {
            Is::Block(Token::CurlyBracketBlock, inside) => Some(inside),
            _ => None,
        }
    }

    /// The name of a function in lowercase, with what is in it.
    pub fn function(&self) -> Option<(String, &[Self])> {
        match &self.is {
            Is::Block(Token::Function(name), inside) => Some((name.to_ascii_lowercase(), inside)),
            _ => None,
        }
    }
}

/// Everything in `text`, which ends with a line end.
pub(super) fn read(text: &str) -> Result<Vec<Piece<'_>>> {
    let mut parser = Parser::new(text);
    parser.set_nested_block_limit(u8::try_from(MOST_DEEP).unwrap_or(u8::MAX));
    pieces(&mut parser, text, 0)
}

fn pieces<'i>(parser: &mut Parser<'i>, text: &'i str, depth: usize) -> Result<Vec<Piece<'i>>> {
    let mut found: Vec<Piece<'i>> = Vec::new();
    loop {
        let at = parser.position().byte_index();
        let Ok(token) = parser.next_including_whitespace_and_comments().cloned() else {
            return Ok(found);
        };
        let source = &text[at..parser.position().byte_index()];
        let is = match token {
            Token::WhiteSpace(_) => Is::Space,
            Token::Comment(_) => {
                if source.len() < 4 || !source.ends_with("*/") {
                    return wrong(at, "this comment has no end. It ends with `*/`");
                }
                continue;
            }
            Token::CDO | Token::CDC => return wrong(at, format!("`{source}` can't be in CSS")),
            Token::BadString(_) => {
                return wrong(at, "this text has no end. It ends with the same quote on the same line");
            }
            Token::BadUrl(_) => {
                return wrong(
                    at,
                    "this address can't be read. Put quotes around it, as in `url(\"…\")`",
                );
            }
            Token::CloseCurlyBracket | Token::CloseParenthesis | Token::CloseSquareBracket => {
                return wrong(at, format!("this `{source}` closes nothing"));
            }
            Token::UnquotedUrl(_) if !source.ends_with(')') => return wrong(at, "this `(` is never closed"),
            Token::Function(_) | Token::ParenthesisBlock | Token::SquareBracketBlock | Token::CurlyBracketBlock => {
                if depth == MOST_DEEP {
                    return wrong(
                        at,
                        format!("there can be at most {MOST_DEEP} brackets inside each other"),
                    );
                }
                let close = match token {
                    Token::CurlyBracketBlock => '}',
                    Token::SquareBracketBlock => ']',
                    _ => ')',
                };
                let inside = parser.parse_nested_block(|parser| {
                    let inside = pieces(parser, text, depth + 1);
                    let is_closed = text[parser.position().byte_index()..].starts_with(close);
                    Ok::<_, cssparser::ParseError<()>>((inside, is_closed))
                });
                let Ok((inside, is_closed)) = inside else {
                    return wrong(at, "this can't be read");
                };
                let inside = inside?;
                if !is_closed {
                    let open = source.chars().last().unwrap_or('{');
                    return wrong(at, format!("this `{open}` is never closed"));
                }
                Is::Block(token, inside)
            }
            Token::Delim('\\') => return wrong(at, "this `\\` stands before nothing"),
            token => Is::One(token),
        };
        if matches!(is, Is::Space) && found.last().is_some_and(Piece::is_space) {
            continue;
        }
        // No CSS has these after each other, and in HTML they begin the end of a style.
        let is_after = |sign: char| found.last().is_some_and(|last| last.is_sign(sign));
        if source.starts_with(['/', '!']) && is_after('<') {
            return wrong(at, format!("`<{source}` can't be in CSS"));
        }
        found.push(Piece { at, source, is });
    }
}

/// Without the space around it.
pub(super) fn trim<'a, 'i>(mut pieces: &'a [Piece<'i>]) -> &'a [Piece<'i>] {
    while let Some((first, rest)) = pieces.split_first().filter(|(first, _)| first.is_space()) {
        let _ = first;
        pieces = rest;
    }
    while let Some((last, rest)) = pieces.split_last().filter(|(last, _)| last.is_space()) {
        let _ = last;
        pieces = rest;
    }
    pieces
}
