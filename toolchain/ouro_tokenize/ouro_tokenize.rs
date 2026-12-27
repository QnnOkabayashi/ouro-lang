use logos::{Lexer, Logos};
use ouro_index_vec::Idx;
use ouro_span::Byte;
use ouro_tokenize_types::{Token, Tokenize};

// Moves the lexer to the end of the string or the end of the line, whichever comes first.
fn tokenize_string(lexer: &mut Lexer<'_, LogosToken>) -> Result<(), Error> {
    let remainder = lexer.remainder();

    let mut escaped = false;
    for (offset, byte) in remainder.bytes().enumerate() {
        if byte == b'\n' {
            lexer.bump(offset);
            return Err(Error::UnterminatedStr);
        }

        if escaped {
            escaped = false;
            continue;
        }

        if byte == b'"' {
            lexer.bump(offset + 1);
            return Ok(());
        }

        if byte == b'\\' {
            escaped = true;
        }
    }

    lexer.bump(remainder.len());
    Err(Error::UnterminatedStr)
}

fn advance_to_end_of_line(lexer: &mut Lexer<'_, LogosToken>) {
    let remainder = lexer.remainder();

    for (offset, byte) in remainder.bytes().enumerate() {
        if byte == b'\n' {
            lexer.bump(offset);
            return;
        }
    }

    lexer.bump(remainder.len());
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
enum Error {
    UnterminatedStr,
    #[default]
    Unrecognized,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Logos)]
#[logos(error = Error)]
enum LogosToken {
    /// Integers, or anything that might look like one.
    #[regex("[0-9][a-zA-Z0-9_]*", priority = 3)]
    IntLit,
    /// Identifiers.
    #[regex(r"\w+")]
    Ident,
    /// Strings like `"hello world"`.
    #[token("\"", tokenize_string)]
    StrLit,
    /// Fully escaped raw string.
    #[token("\\\\", advance_to_end_of_line)]
    RawStrLit,

    // Symbols
    #[token("{")]
    OpenBrace,
    #[token("}")]
    CloseBrace,
    #[token("(")]
    OpenParen,
    #[token(")")]
    CloseParen,
    #[token(".")]
    Dot,
    #[token(",")]
    Comma,
    #[token(":")]
    Colon,
    #[token(";")]
    Semi,
    #[token("+")]
    Plus,
    #[token("-")]
    Dash,
    #[token("*")]
    Star,
    #[token("/")]
    Slash,
    #[token("=")]
    Eq,
    #[token("==")]
    EqEq,
    #[token("->")]
    RArrow,
    #[token("!")]
    Bang,
    #[token("@")]
    At,
    #[token("&")]
    Ampersand,
    #[token("<")]
    Lt,
    #[token(">")]
    Gt,
    #[token("<=")]
    Le,
    #[token(">=")]
    Ge,
    #[token("|")]
    Pipe,
    #[token("[")]
    OpenBracket,
    #[token("]")]
    CloseBracket,

    // Keywords
    #[token("pub")]
    Pub,
    #[token("let")]
    Let,
    #[token("const")]
    Const,
    #[token("fn")]
    Fn,
    #[token("struct")]
    Struct,
    #[token("if")]
    If,
    #[token("else")]
    Else,

    // Other
    #[token("//", advance_to_end_of_line)]
    Comment,
    #[token("\n")]
    Newline,
    #[regex(r"[ \t\r\f]+")]
    Whitespace,
}

fn to_token(token: Result<LogosToken, Error>) -> Token {
    match token {
        Ok(LogosToken::IntLit) => Token::IntLit,
        Ok(LogosToken::Ident) => Token::Ident,
        Ok(LogosToken::StrLit) => Token::StrLit,
        Ok(LogosToken::RawStrLit) => Token::RawStrLit,
        Ok(LogosToken::OpenBrace) => Token::OpenBrace,
        Ok(LogosToken::CloseBrace) => Token::CloseBrace,
        Ok(LogosToken::OpenParen) => Token::OpenParen,
        Ok(LogosToken::CloseParen) => Token::CloseParen,
        Ok(LogosToken::Dot) => Token::Dot,
        Ok(LogosToken::Comma) => Token::Comma,
        Ok(LogosToken::Colon) => Token::Colon,
        Ok(LogosToken::Semi) => Token::Semi,
        Ok(LogosToken::Plus) => Token::Plus,
        Ok(LogosToken::Dash) => Token::Dash,
        Ok(LogosToken::Star) => Token::Star,
        Ok(LogosToken::Slash) => Token::Slash,
        Ok(LogosToken::Eq) => Token::Eq,
        Ok(LogosToken::EqEq) => Token::EqEq,
        Ok(LogosToken::RArrow) => Token::RArrow,
        Ok(LogosToken::Bang) => Token::Bang,
        Ok(LogosToken::At) => Token::At,
        Ok(LogosToken::Ampersand) => Token::Ampersand,
        Ok(LogosToken::Lt) => Token::Lt,
        Ok(LogosToken::Gt) => Token::Gt,
        Ok(LogosToken::Le) => Token::Le,
        Ok(LogosToken::Ge) => Token::Ge,
        Ok(LogosToken::Pipe) => Token::Pipe,
        Ok(LogosToken::OpenBracket) => Token::OpenBracket,
        Ok(LogosToken::CloseBracket) => Token::CloseBracket,
        Ok(LogosToken::Pub) => Token::Pub,
        Ok(LogosToken::Let) => Token::Let,
        Ok(LogosToken::Const) => Token::Const,
        Ok(LogosToken::Fn) => Token::Fn,
        Ok(LogosToken::Struct) => Token::Struct,
        Ok(LogosToken::If) => Token::If,
        Ok(LogosToken::Else) => Token::Else,
        Ok(LogosToken::Comment) => Token::Comment,
        Ok(LogosToken::Newline) => Token::Newline,
        Ok(LogosToken::Whitespace) => Token::Whitespace,
        Err(Error::UnterminatedStr) => Token::UnterminatedStrLit,
        Err(Error::Unrecognized) => Token::Unrecognized,
    }
}

pub fn tokenize(input: &str) -> Tokenize {
    let (tokens, spans) = LogosToken::lexer(input)
        .spanned()
        .map(|(token, span)| (to_token(token), Byte::from_usize(span.end)))
        .unzip();

    Tokenize { tokens, spans }
}
