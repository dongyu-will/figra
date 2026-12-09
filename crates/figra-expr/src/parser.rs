use crate::ast::{BinaryOp, BuiltinFunc, Expr, UnaryOp};
use crate::lexer::{ExprError, Token, TokenKind, tokenize};

struct Parser {
    tokens: Vec<Token>,
    cursor: usize,
    abs_depth: usize,
    depth: usize,
    node_count: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            cursor: 0,
            abs_depth: 0,
            depth: 0,
            node_count: 0,
        }
    }

    fn alloc_node(&mut self) -> Result<(), ExprError> {
        self.node_count += 1;
        if self.node_count > crate::MAX_AST_NODES {
            return Err(ExprError::LimitExceeded(format!(
                "expression AST node count exceeds limit ({})",
                crate::MAX_AST_NODES
            )));
        }
        Ok(())
    }

    fn with_depth<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, ExprError>,
    ) -> Result<T, ExprError> {
        self.depth += 1;
        if self.depth > crate::MAX_EXPR_DEPTH {
            self.depth -= 1;
            return Err(ExprError::LimitExceeded(format!(
                "expression nesting depth exceeds limit ({})",
                crate::MAX_EXPR_DEPTH
            )));
        }
        let res = f(self);
        self.depth -= 1;
        res
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.cursor]
    }

    fn advance(&mut self) -> &Token {
        let tok = &self.tokens[self.cursor];
        if self.cursor + 1 < self.tokens.len() {
            self.cursor += 1;
        }
        tok
    }

    fn parse_expr(&mut self, min_bp: u8) -> Result<Expr, ExprError> {
        self.with_depth(|this| this.parse_expr_inner(min_bp))
    }

    fn parse_expr_inner(&mut self, min_bp: u8) -> Result<Expr, ExprError> {
        let mut lhs = self.parse_prefix()?;

        loop {
            // Check implicit multiplication: e.g. `2x`, `2pi`, `2(x+1)`, `(x+1)(x-1)`, `x sin(x)`
            if min_bp < 20 && self.starts_implicit_mul_rhs() {
                let rhs = self.parse_expr(21)?;
                self.alloc_node()?;
                lhs = Expr::Binary(BinaryOp::Mul, Box::new(lhs), Box::new(rhs));
                continue;
            }

            let Some((op, l_bp, r_bp)) = infix_binding_power(&self.peek().kind) else {
                break;
            };
            if l_bp < min_bp {
                break;
            }
            self.advance();
            let rhs = self.parse_expr(r_bp)?;
            self.alloc_node()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }

        Ok(lhs)
    }

    fn starts_implicit_mul_rhs(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Ident(_) | TokenKind::LParen | TokenKind::Number(_)
        ) || (self.abs_depth == 0 && matches!(self.peek().kind, TokenKind::Pipe))
    }

    fn parse_prefix(&mut self) -> Result<Expr, ExprError> {
        let tok = self.advance().clone();
        match tok.kind {
            TokenKind::Number(n) => {
                self.alloc_node()?;
                Ok(Expr::Number(n))
            }
            TokenKind::Plus => self.parse_expr(25),
            TokenKind::Minus => {
                // Binding power 25 < power(30), so `-x^2` parses as `-(x^2)`.
                let rhs = self.parse_expr(25)?;
                self.alloc_node()?;
                Ok(Expr::Unary(UnaryOp::Neg, Box::new(rhs)))
            }
            TokenKind::LParen => {
                let inner = self.parse_expr(0)?;
                match &self.peek().kind {
                    TokenKind::RParen => {
                        self.advance();
                        Ok(inner)
                    }
                    _ => Err(ExprError::ParseError {
                        pos: self.peek().pos,
                        message: "expected ')'".to_owned(),
                    }),
                }
            }
            TokenKind::Pipe => {
                self.abs_depth += 1;
                let inner_res = self.parse_expr(0);
                self.abs_depth -= 1;
                let inner = inner_res?;
                match &self.peek().kind {
                    TokenKind::Pipe => {
                        self.advance();
                        self.alloc_node()?;
                        Ok(Expr::Call(BuiltinFunc::Abs, vec![inner]))
                    }
                    _ => Err(ExprError::ParseError {
                        pos: self.peek().pos,
                        message: "expected closing '|'".to_owned(),
                    }),
                }
            }
            TokenKind::Ident(name) => {
                if matches!(self.peek().kind, TokenKind::LParen) {
                    self.advance();
                    let Some((func, expected_arity)) = BuiltinFunc::from_name(&name) else {
                        return Err(ExprError::UnknownFunction { name, pos: tok.pos });
                    };
                    let mut args = Vec::new();
                    if !matches!(self.peek().kind, TokenKind::RParen) {
                        loop {
                            args.push(self.parse_expr(0)?);
                            if matches!(self.peek().kind, TokenKind::Comma) {
                                self.advance();
                            } else {
                                break;
                            }
                        }
                    }
                    if !matches!(self.peek().kind, TokenKind::RParen) {
                        return Err(ExprError::ParseError {
                            pos: self.peek().pos,
                            message: "expected ')' after function arguments".to_owned(),
                        });
                    }
                    self.advance();
                    if args.len() != expected_arity {
                        return Err(ExprError::WrongArity {
                            name,
                            expected: expected_arity,
                            actual: args.len(),
                        });
                    }
                    self.alloc_node()?;
                    Ok(Expr::Call(func, args))
                } else if let Some((func, 1)) = BuiltinFunc::from_name(&name)
                    && (matches!(self.peek().kind, TokenKind::Caret)
                        || matches!(
                            self.peek().kind,
                            TokenKind::Number(_)
                                | TokenKind::Ident(_)
                                | TokenKind::LParen
                                | TokenKind::Pipe
                        ))
                {
                    if matches!(self.peek().kind, TokenKind::Caret) {
                        self.advance();
                        let exp = self.with_depth(|this| this.parse_prefix())?;
                        let arg = if matches!(self.peek().kind, TokenKind::LParen) {
                            self.advance();
                            let inner = self.parse_expr(0)?;
                            if !matches!(self.peek().kind, TokenKind::RParen) {
                                return Err(ExprError::ParseError {
                                    pos: self.peek().pos,
                                    message: "expected ')' after function argument".to_owned(),
                                });
                            }
                            self.advance();
                            inner
                        } else if matches!(
                            self.peek().kind,
                            TokenKind::Number(_) | TokenKind::Ident(_) | TokenKind::Pipe
                        ) {
                            self.parse_expr(21)?
                        } else {
                            return Err(ExprError::ParseError {
                                pos: self.peek().pos,
                                message: format!("expected argument after `{name}^...`"),
                            });
                        };
                        self.alloc_node()?;
                        self.alloc_node()?;
                        Ok(Expr::Binary(
                            BinaryOp::Pow,
                            Box::new(Expr::Call(func, vec![arg])),
                            Box::new(exp),
                        ))
                    } else {
                        let arg = self.parse_expr(21)?;
                        self.alloc_node()?;
                        Ok(Expr::Call(func, vec![arg]))
                    }
                } else {
                    self.alloc_node()?;
                    match name.as_str() {
                        "pi" => Ok(Expr::ConstPi),
                        "e" => Ok(Expr::ConstE),
                        _ => Ok(Expr::Var(name)),
                    }
                }
            }
            TokenKind::Eof => Err(ExprError::ParseError {
                pos: tok.pos,
                message: "unexpected end of expression".to_owned(),
            }),
            _ => Err(ExprError::ParseError {
                pos: tok.pos,
                message: "unexpected token".to_owned(),
            }),
        }
    }
}

fn infix_binding_power(kind: &TokenKind) -> Option<(BinaryOp, u8, u8)> {
    match kind {
        TokenKind::Plus => Some((BinaryOp::Add, 10, 11)),
        TokenKind::Minus => Some((BinaryOp::Sub, 10, 11)),
        TokenKind::Star => Some((BinaryOp::Mul, 20, 21)),
        TokenKind::Slash => Some((BinaryOp::Div, 20, 21)),
        // Right-associative exponentiation (`2^3^2 == 2^(3^2)`) and higher than unary `-` (25).
        TokenKind::Caret => Some((BinaryOp::Pow, 31, 30)),
        _ => None,
    }
}

pub fn parse_expr(src: &str) -> Result<Expr, ExprError> {
    if src.trim().is_empty() {
        return Err(ExprError::Empty);
    }
    let normalized = crate::normalize::normalize_expr_checked(src)?;
    let tokens = tokenize(&normalized)?;
    let mut parser = Parser::new(tokens);
    let expr = parser.parse_expr(0)?;
    if !matches!(parser.peek().kind, TokenKind::Eof) {
        return Err(ExprError::ParseError {
            pos: parser.peek().pos,
            message: "trailing tokens after expression".to_owned(),
        });
    }
    Ok(expr)
}
