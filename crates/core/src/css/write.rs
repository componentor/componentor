//! CSS, written from what was read.

use std::collections::BTreeSet;

use cssparser::{ToCss as _, Token, TokenSerializationType, serialize_identifier, serialize_name, serialize_string};

use super::address::{self, Address};
use super::tree::{Is, Piece, Result, wrong};
use crate::Id;

/// Functions where a text is an address too.
const TAKE_ADDRESSES: [&str; 5] = [
    "image-set",
    "-webkit-image-set",
    "image",
    "cross-fade",
    "-webkit-cross-fade",
];
/// Those that get what they say from somewhere else, so that nobody can check it here.
const FROM_ELSEWHERE: [&str; 5] = ["var", "attr", "env", "if", "inherit"];

/// How something is written.
#[derive(Clone, Copy, Default)]
pub(super) struct How<'a> {
    /// The names of its own animations, with what comes before them on the page.
    pub renamed: Option<(&'a BTreeSet<String>, &'a str)>,
    /// Whether a text is an address.
    pub texts_are_addresses: bool,
}

pub(super) struct Writer<'a> {
    pub css: String,
    pub pictures: BTreeSet<Id>,
    address_of: &'a dyn Fn(Id) -> Option<String>,
    last: TokenSerializationType,
}

impl<'a> Writer<'a> {
    pub fn new(address_of: &'a dyn Fn(Id) -> Option<String>) -> Self {
        Self {
            css: String::new(),
            pictures: BTreeSet::new(),
            address_of,
            last: TokenSerializationType::Nothing,
        }
    }

    /// Something of our own, that nothing gets mixed up with.
    pub fn sign(&mut self, text: &str) {
        self.css.push_str(text);
        self.last = TokenSerializationType::Nothing;
    }

    /// The end of what is in braces.
    pub fn close(&mut self) {
        if self.css.ends_with(';') {
            self.css.pop();
        }
        self.sign("}");
    }

    pub fn name(&mut self, name: &str) {
        // Writing to a text can't fail.
        let _ = serialize_identifier(name, &mut self.css);
        self.last = TokenSerializationType::Nothing;
    }

    pub fn pieces(&mut self, pieces: &[Piece<'_>], how: How<'_>) -> Result<()> {
        for (index, piece) in pieces.iter().enumerate() {
            match &piece.is {
                Is::Space => {
                    let is_comma = |piece: Option<&Piece<'_>>| piece.is_none_or(|piece| piece.is_sign(','));
                    let before = index.checked_sub(1).and_then(|index| pieces.get(index));
                    if !is_comma(before) && !is_comma(pieces.get(index + 1)) {
                        self.sign(" ");
                    }
                }
                Is::One(token) => self.token(token, piece, how)?,
                Is::Block(open, inside) => self.block(open, inside, piece, how)?,
            }
        }
        Ok(())
    }

    fn block(&mut self, open: &Token<'_>, inside: &[Piece<'_>], piece: &Piece<'_>, how: How<'_>) -> Result<()> {
        let mut how = how;
        let close = match open {
            Token::CurlyBracketBlock => "}",
            Token::SquareBracketBlock => "]",
            _ => ")",
        };
        if let Some((name, inside)) = piece.function() {
            match name.as_str() {
                "url" => {
                    let inside = super::tree::trim(inside);
                    return match inside {
                        [
                            Piece {
                                is: Is::One(Token::QuotedString(text)),
                                ..
                            },
                        ] => self.address(text, piece.at),
                        _ => wrong(piece.at, "`url()` takes one text in quotes, and nothing else"),
                    };
                }
                "src" => return wrong(piece.at, "`src()` can't be used here. Use `url()`"),
                own if TAKE_ADDRESSES.contains(&own) => how.texts_are_addresses = true,
                // The kind of a file, such as `image/avif`.
                "type" => how.texts_are_addresses = false,
                own if how.texts_are_addresses && FROM_ELSEWHERE.contains(&own) => {
                    return wrong(piece.at, format!("`{own}()` can't say which picture it is"));
                }
                _ => {}
            }
        }
        self.apart(open);
        match open {
            Token::Function(name) => {
                self.name(name);
                self.sign("(");
            }
            Token::CurlyBracketBlock => self.sign("{"),
            Token::SquareBracketBlock => self.sign("["),
            _ => self.sign("("),
        }
        self.pieces(super::tree::trim(inside), how)?;
        self.sign(close);
        Ok(())
    }

    /// Two that would become one, or something else, are kept apart as CSS does it.
    fn apart(&mut self, token: &Token<'_>) {
        let next = token.serialization_type();
        // A name of two hyphens and a `>` are the end of a comment in HTML.
        let is_end = matches!(token, Token::Delim('>')) && self.css.ends_with("--");
        if is_end || self.last.needs_separator_when_before(next) {
            self.css.push_str("/**/");
        }
        self.last = next;
    }

    fn token(&mut self, token: &Token<'_>, piece: &Piece<'_>, how: How<'_>) -> Result<()> {
        match token {
            Token::UnquotedUrl(text) => return self.address(text, piece.at),
            Token::QuotedString(text) if how.texts_are_addresses => return self.address(text, piece.at),
            _ => {}
        }
        self.apart(token);
        // Writing to a text can't fail.
        let _ = match token {
            Token::Ident(name) | Token::QuotedString(name)
                if how.renamed.is_some_and(|(names, _)| names.contains(&**name)) =>
            {
                let start = how.renamed.map_or("", |(_, start)| start);
                serialize_identifier(&format!("{start}-{name}"), &mut self.css)
            }
            Token::QuotedString(text) => {
                let mut written = String::new();
                let result = serialize_string(text, &mut written);
                // So that a text can say anything, also what would end the style.
                self.css.push_str(&written.replace('<', "\\3c "));
                result
            }
            Token::Hash(name) => {
                self.css.push('#');
                serialize_name(name, &mut self.css)
            }
            // As it was written, so that no digit is lost.
            Token::Number { .. } | Token::Percentage { .. } | Token::Dimension { .. }
                if piece
                    .source
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"+-.%".contains(&byte)) =>
            {
                self.css.push_str(piece.source);
                Ok(())
            }
            other => other.to_css(&mut self.css),
        };
        Ok(())
    }

    fn address(&mut self, text: &str, at: usize) -> Result<()> {
        let address = match address::read(text) {
            Ok(Address::Own(address)) => address,
            Ok(Address::Picture(id)) => {
                self.pictures.insert(id);
                (self.address_of)(id).unwrap_or_default()
            }
            Err(says) => return wrong(at, says),
        };
        self.sign("url(");
        let _ = serialize_string(&address, &mut self.css);
        self.sign(")");
        Ok(())
    }
}
