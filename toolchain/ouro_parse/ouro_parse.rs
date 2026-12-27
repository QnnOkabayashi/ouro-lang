use ouro_index_vec::{Delta, IndexVec};
use ouro_parse_types::{Node, Nodes};
use ouro_tokenize_types::{Token, TokenId};

#[derive(Clone, Debug)]
pub struct Error {
    pub expected: Expected,
    pub actual: Option<Token>,
}

#[derive(Copy, Clone, Debug)]
pub enum Expected {
    Just(Token),
    OneOf(&'static [Token]),
}

#[derive(Copy, Clone)]
struct Cursor<'a> {
    tokens: &'a IndexVec<TokenId, Token>,
    token: TokenId,
}

impl<'a> Cursor<'a> {
    fn new(tokens: &'a IndexVec<TokenId, Token>) -> Self {
        Cursor {
            tokens,
            token: TokenId::from_raw(0),
        }
    }

    fn eat(&mut self, token: Token) -> Result<TokenId, Error> {
        self.check(token)?;
        Ok(self.advance_1())
    }

    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.token).copied()
    }

    fn check(&self, token: Token) -> Result<(), Error> {
        if self.peek() == Some(token) {
            Ok(())
        } else {
            Err(Error {
                expected: Expected::Just(token),
                actual: self.peek(),
            })
        }
    }

    fn advance_1(&mut self) -> TokenId {
        let index = self.token;
        self.token += Delta::ONE;
        self.skip_whitespace();
        index
    }

    fn skip_whitespace(&mut self) {
        while let Some(Token::Comment | Token::Whitespace | Token::Newline) = self.peek() {
            self.token += Delta::ONE;
        }
    }
}

struct Parser<'a> {
    cursor: Cursor<'a>,
    nodes: Nodes,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a IndexVec<TokenId, Token>) -> Self {
        Parser {
            cursor: Cursor::new(tokens),
            nodes: Nodes {
                nodes: IndexVec::with_capacity(tokens.len()),
                tokens: IndexVec::with_capacity(tokens.len()),
            },
        }
    }

    fn parse_file(&mut self) -> Result<(), Error> {
        self.nodes.push(self.cursor.token, Node::FileBegin);
        self.parse_struct_body()?;
        self.nodes.push(self.cursor.token, Node::FileEnd);
        Ok(())
    }

    fn parse_struct_body(&mut self) -> Result<(), Error> {
        loop {
            self.cursor.skip_whitespace();
            if let Some(Token::Pub) = self.cursor.peek() {
                self.nodes.push(self.cursor.advance_1(), Node::Pub);
                self.cursor.skip_whitespace();
            }
            match self.cursor.peek() {
                Some(Token::Fn) => self.parse_fn()?,
                Some(Token::Ident) => {
                    self.parse_field_decl()?;
                    match self.cursor.peek() {
                        Some(Token::Comma) => {
                            let _ = self.cursor.advance_1();
                        }
                        Some(Token::CloseBrace) | None => return Ok(()),
                        actual => {
                            return Err(Error {
                                expected: Expected::OneOf(&[Token::Comma, Token::CloseBrace]),
                                actual,
                            });
                        }
                    }
                }
                Some(Token::Const) => self.parse_const()?,
                Some(Token::Struct) => self.parse_struct_decl()?,
                _ => return Ok(()),
            }
        }
    }

    fn parse_struct_decl(&mut self) -> Result<(), Error> {
        self.nodes
            .push(self.cursor.eat(Token::Struct)?, Node::Struct);
        self.nodes
            .push(self.cursor.eat(Token::Ident)?, Node::StructIdent);
        self.nodes
            .push(self.cursor.eat(Token::OpenBrace)?, Node::StructBodyBegin);
        self.parse_struct_body()?;
        self.nodes
            .push(self.cursor.eat(Token::CloseBrace)?, Node::StructBodyEnd);
        Ok(())
    }

    fn parse_fn(&mut self) -> Result<(), Error> {
        self.nodes.push(self.cursor.eat(Token::Fn)?, Node::Fn);
        self.nodes
            .push(self.cursor.eat(Token::Ident)?, Node::FnIdent);
        self.parse_fn_params()?;
        // Optional return type: `fn id(T: type, x: T) T { ... }`.
        if self.cursor.peek() != Some(Token::OpenBrace) {
            self.parse_expr()?;
        }
        self.nodes
            .push(self.cursor.eat(Token::OpenBrace)?, Node::FnBodyBegin);
        self.parse_block_body()?;
        self.nodes
            .push(self.cursor.eat(Token::CloseBrace)?, Node::FnBodyEnd);
        Ok(())
    }

    fn parse_fn_params(&mut self) -> Result<(), Error> {
        self.nodes
            .push(self.cursor.eat(Token::OpenParen)?, Node::FnParams);
        let mut accept_comma = false;
        loop {
            match self.cursor.peek() {
                Some(Token::CloseParen) => {
                    self.nodes.push(self.cursor.advance_1(), Node::FnParamsEnd);
                    return Ok(());
                }
                Some(Token::Comma) if accept_comma => {
                    let _ = self.cursor.advance_1();
                    accept_comma = false;
                }
                _ => {
                    self.parse_fn_param()?;
                    accept_comma = true;
                }
            }
        }
    }

    fn parse_fn_param(&mut self) -> Result<(), Error> {
        let fn_param_ident = self.cursor.eat(Token::Ident)?;
        self.cursor.eat(Token::Colon)?;
        self.parse_expr()?;
        self.nodes.push(fn_param_ident, Node::FnParamIdent);
        Ok(())
    }

    fn parse_block_body(&mut self) -> Result<(), Error> {
        loop {
            match self.cursor.peek() {
                Some(Token::Let) => self.parse_let()?,
                Some(Token::CloseBrace) => return Ok(()),
                _ => return self.parse_expr(),
            }
        }
    }

    fn parse_let(&mut self) -> Result<(), Error> {
        self.nodes.push(self.cursor.advance_1(), Node::Let);
        let let_ident = self.cursor.eat(Token::Ident)?;
        self.nodes.push(self.cursor.eat(Token::Eq)?, Node::LetEq);
        self.parse_expr()?;
        self.nodes.push(let_ident, Node::LetIdent);
        self.cursor.eat(Token::Semi)?;
        Ok(())
    }

    fn parse_const(&mut self) -> Result<(), Error> {
        self.nodes.push(self.cursor.advance_1(), Node::Const);
        self.nodes
            .push(self.cursor.eat(Token::Ident)?, Node::ConstIdent);
        self.nodes.push(self.cursor.eat(Token::Eq)?, Node::ConstEq);
        self.parse_expr()?;
        self.nodes
            .push(self.cursor.eat(Token::Semi)?, Node::ConstEnd);
        Ok(())
    }

    fn parse_expr(&mut self) -> Result<(), Error> {
        self.parse_sum()?;
        let kind = match self.cursor.peek() {
            Some(Token::Lt) => Some(Node::Lt),
            Some(Token::Gt) => Some(Node::Gt),
            Some(Token::Le) => Some(Node::Le),
            Some(Token::Ge) => Some(Node::Ge),
            Some(Token::EqEq) => Some(Node::EqEq),
            _ => None,
        };
        if let Some(kind) = kind {
            let token = self.cursor.advance_1();
            self.parse_sum()?;
            self.nodes.push(token, kind);
        }
        Ok(())
    }

    fn parse_sum(&mut self) -> Result<(), Error> {
        self.parse_term()?;
        loop {
            let kind = match self.cursor.peek() {
                Some(Token::Plus) => Node::Add,
                Some(Token::Dash) => Node::Sub,
                _ => return Ok(()),
            };
            let token = self.cursor.advance_1();
            self.parse_term()?;
            self.nodes.push(token, kind);
        }
    }

    fn parse_term(&mut self) -> Result<(), Error> {
        self.parse_factor()?;
        loop {
            let kind = match self.cursor.peek() {
                Some(Token::Star) => Node::Mul,
                Some(Token::Slash) => Node::Div,
                _ => return Ok(()),
            };
            let token = self.cursor.advance_1();
            self.parse_factor()?;
            self.nodes.push(token, kind);
        }
    }

    fn parse_factor(&mut self) -> Result<(), Error> {
        let kind = match self.cursor.peek() {
            Some(Token::Bang) => Node::Not,
            Some(Token::Dash) => Node::Neg,
            _ => return self.parse_atom(),
        };
        let token = self.cursor.advance_1();
        self.parse_factor()?;
        self.nodes.push(token, kind);
        Ok(())
    }

    fn parse_atom(&mut self) -> Result<(), Error> {
        match self.cursor.peek() {
            Some(Token::OpenBrace) => self.parse_block()?,
            Some(Token::If) => self.parse_if()?,
            Some(Token::Ident) => {
                self.nodes.push(self.cursor.advance_1(), Node::Ident);
            }
            Some(Token::IntLit) => {
                self.nodes.push(self.cursor.advance_1(), Node::IntLit);
            }
            Some(Token::StrLit) => {
                self.nodes.push(self.cursor.advance_1(), Node::Str);
            }
            Some(Token::At) => self.parse_builtin()?,
            actual => {
                return Err(Error {
                    expected: Expected::OneOf(&[
                        Token::OpenBrace,
                        Token::If,
                        Token::Ident,
                        Token::IntLit,
                        Token::StrLit,
                        Token::At,
                    ]),
                    actual,
                });
            }
        }
        loop {
            match self.cursor.peek() {
                Some(Token::Dot) => {
                    let _dot = self.cursor.advance_1();
                    self.nodes.push(self.cursor.eat(Token::Ident)?, Node::Field);
                }
                Some(Token::OpenParen) => self.parse_call_args()?,
                _ => return Ok(()),
            }
        }
    }

    fn parse_block(&mut self) -> Result<(), Error> {
        self.nodes
            .push(self.cursor.eat(Token::OpenBrace)?, Node::Block);
        self.parse_block_body()?;
        self.nodes
            .push(self.cursor.eat(Token::CloseBrace)?, Node::BlockEnd);
        Ok(())
    }

    fn parse_if(&mut self) -> Result<(), Error> {
        self.nodes.push(self.cursor.eat(Token::If)?, Node::If);
        self.parse_expr()?;
        self.nodes
            .push(self.cursor.eat(Token::OpenBrace)?, Node::IfThen);
        self.parse_block_body()?;
        self.nodes
            .push(self.cursor.eat(Token::CloseBrace)?, Node::BlockEnd);
        if self.cursor.peek() == Some(Token::Else) {
            self.nodes.push(self.cursor.advance_1(), Node::Else);
            self.parse_block()?;
        }
        let end_token = *self.nodes.tokens.last().unwrap();
        self.nodes.push(end_token, Node::IfEnd);
        Ok(())
    }

    fn parse_call_args(&mut self) -> Result<(), Error> {
        self.nodes.push(self.cursor.advance_1(), Node::Call);
        let mut accept_comma = false;
        let mut in_kwargs = false;
        loop {
            match self.cursor.peek() {
                Some(Token::CloseParen) => {
                    self.nodes.push(self.cursor.advance_1(), Node::CallEnd);
                    return Ok(());
                }
                Some(Token::Comma) if accept_comma => {
                    let _ = self.cursor.advance_1();
                    accept_comma = false;
                }
                peek => {
                    let mut lookahead = self.cursor;
                    let _ = lookahead.advance_1();
                    let second = lookahead.peek();
                    let mut arg_name = None;
                    if peek == Some(Token::Ident) && second == Some(Token::Colon) {
                        arg_name = Some(self.cursor.advance_1());
                        let _colon = self.cursor.advance_1();
                        in_kwargs = true;
                    } else if in_kwargs {
                        return Err(match peek {
                            Some(Token::Ident) => Error {
                                expected: Expected::Just(Token::Colon),
                                actual: second,
                            },
                            actual => Error {
                                expected: Expected::Just(Token::Ident),
                                actual,
                            },
                        });
                    }
                    self.parse_expr()?;
                    if let Some(ident) = arg_name {
                        self.nodes.push(ident, Node::CallArgIdent);
                    }
                    accept_comma = true;
                }
            }
        }
    }

    fn parse_field_decl(&mut self) -> Result<(), Error> {
        let field_ident = self.cursor.eat(Token::Ident)?;
        self.cursor.eat(Token::Colon)?;
        self.parse_expr()?;
        self.nodes.push(field_ident, Node::StructFieldIdent);
        Ok(())
    }

    fn parse_builtin(&mut self) -> Result<(), Error> {
        self.nodes.push(self.cursor.advance_1(), Node::BuiltinAt);
        self.nodes
            .push(self.cursor.eat(Token::Ident)?, Node::BuiltinIdent);
        self.cursor.skip_whitespace();
        self.cursor.check(Token::OpenParen)?;
        self.parse_call_args()
    }
}

pub fn parse(tokens: &IndexVec<TokenId, Token>) -> Parse {
    let mut parser = Parser::new(tokens);
    let ok = parser.parse_file();
    Parse {
        nodes: parser.nodes,
        ok,
    }
}

#[derive(Debug)]
pub struct Parse {
    pub nodes: Nodes,
    pub ok: Result<(), Error>,
}
