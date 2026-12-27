//! Nodes produced by the parser.

use ouro_index_vec::IndexVec;
use ouro_tokenize_types::{ByteSpans, TokenId};

ouro_index_vec::define_index_type! {
    #[derive(Default)]
    pub struct NodeId = u32;
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Node {
    FileBegin,
    FileEnd,
    Pub,
    Struct,
    StructIdent,
    StructBodyBegin,
    StructFieldIdent,
    StructBodyEnd,
    Fn,
    FnIdent,
    FnParams,
    FnParamIdent,
    FnParamsEnd,
    FnBodyBegin,
    FnBodyEnd,
    Let,
    LetIdent,
    LetEq,
    Const,
    ConstIdent,
    ConstEq,
    ConstEnd,
    Lt,
    Gt,
    Le,
    Ge,
    EqEq,
    Add,
    Sub,
    Mul,
    Div,
    Not,
    Neg,
    Block,
    BlockEnd,
    If,
    IfThen,
    Else,
    IfEnd,
    Ident,
    IntLit,
    Field,
    Call,
    CallArgIdent,
    CallEnd,
    Str,
    BuiltinAt,
    BuiltinIdent,
}

impl Node {
    pub fn has_token(self) -> bool {
        !matches!(self, Node::FileBegin | Node::FileEnd)
    }
}

#[derive(Debug)]
pub struct Nodes {
    pub nodes: IndexVec<NodeId, Node>,
    pub tokens: IndexVec<NodeId, TokenId>,
}

impl Nodes {
    pub fn push(&mut self, token: TokenId, node_kind: Node) {
        self.nodes.push(node_kind);
        self.tokens.push(token);
    }

    pub fn source<'a>(&'a self, spans: &'a ByteSpans, source: &'a str) -> NodeSource<'a> {
        NodeSource {
            tokens: &self.tokens,
            spans,
            source,
        }
    }
}

#[derive(Copy, Clone)]
pub struct NodeSource<'a> {
    pub tokens: &'a IndexVec<NodeId, TokenId>,
    pub spans: &'a ByteSpans,
    pub source: &'a str,
}

impl<'a> NodeSource<'a> {
    pub fn text(&self, node: NodeId) -> &'a str {
        self.spans.to_span(self.tokens[node]).lookup(self.source)
    }
}
