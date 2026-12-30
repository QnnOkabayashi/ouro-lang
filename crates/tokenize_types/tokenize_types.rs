use index_vec::{Delta, IndexVec};
use span::{Byte, Span, Unit};

index_vec::define_index_type! {
    #[derive(Default)]
    pub struct TokenId = u32;
}

#[derive(Debug)]
pub struct Tokenize {
    pub tokens: IndexVec<TokenId, Token>,
    pub spans: ByteSpans,
}

/// Where each token starts and ends.
///
/// `starts` holds where each token starts, plus one extra entry at the end:
/// where the next token *would* start. Each token ends where the next one
/// starts, so the ends are the same list shifted by one:
///
/// ```text
/// starts:  0     5  6        12
/// tokens:  [ t0 ][t1][  t2   ]
/// ```
///
/// The extra entry sits at the one-past-the-end token: with `n` tokens,
/// `starts[TokenId(n)]` is valid even though there is no token `n`.
#[derive(Debug)]
pub struct Spans<U: Unit> {
    starts: IndexVec<TokenId, U>,
}

pub type ByteSpans = Spans<Byte>;

/// No tokens yet: the first token will start at 0.
impl<U: Unit> Default for Spans<U> {
    fn default() -> Self {
        Spans {
            starts: IndexVec::from_vec(vec![U::from_usize(0)]),
        }
    }
}

/// Extends with each new token's end, which is where the next one starts.
impl<U: Unit> Extend<U> for Spans<U> {
    fn extend<I: IntoIterator<Item = U>>(&mut self, ends: I) {
        self.starts.extend(ends);
    }
}

impl<U: Unit> Spans<U> {
    pub fn to_span(&self, token: TokenId) -> Span<U> {
        // Each token ends where the next one starts.
        Span {
            start: self.starts[token],
            end: self.starts[token + Delta::ONE],
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Token {
    /// Integers, or anything that might look like one.
    IntLit,
    /// Identifiers.
    Ident,
    /// Strings like `"hello world"`.
    StrLit,
    UnterminatedStrLit,
    /// Fully escaped raw string.
    RawStrLit,

    // Symbols
    OpenBrace,
    CloseBrace,
    OpenParen,
    CloseParen,
    Dot,
    Comma,
    Colon,
    Semi,
    Plus,
    Dash,
    Star,
    Slash,
    Eq,
    EqEq,
    RArrow,
    Bang,
    At,
    Ampersand,
    Lt,
    Gt,
    Le,
    Ge,
    Pipe,
    OpenBracket,
    CloseBracket,

    // Keywords
    Pub,
    Let,
    Const,
    Fn,
    Struct,
    If,
    Else,

    // Other
    Comment,
    Newline,
    Whitespace,

    Unrecognized,
}
