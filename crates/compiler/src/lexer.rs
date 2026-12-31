use crate::{Diagnostic, Span, diagnostic::Reports};

const MAX_TOKENS: usize = 250_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Fn,
    Async,
    Await,
    Struct,
    Enum,
    Impl,
    Protocol,
    Pub,
    Const,
    Import,
    Match,
    FatArrow,
    Question,
    TypeOpen,
    TypeClose,
    TypeCloseAssign,
    Dot,
    DotDot,
    DotDotEq,
    Let,
    Var,
    If,
    Else,
    While,
    Loop,
    For,
    In,
    Break,
    Continue,
    Return,
    True,
    False,
    Type,
    Ident,
    Integer,
    Float,
    String,
    FString,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Colon,
    Arrow,
    Assign,
    AddAssign,
    SubAssign,
    MulAssign,
    DivAssign,
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Bang,
    Nl,
    Eof,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: Kind,
    pub span: Span,
}

struct Scanner<'a> {
    text: &'a str,
    pos: usize,
}

impl Scanner<'_> {
    fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos = self.pos.saturating_add(c.len_utf8());
        Some(c)
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() != Some(c) {
            return false;
        }
        self.bump();
        true
    }
    fn span(&self, start: usize) -> Span {
        Span {
            start,
            end: self.pos,
        }
    }

    fn string(&mut self, open: Span, reports: &mut Reports) {
        while !reports.stopped() {
            let start = self.pos;
            match self.peek() {
                None | Some('\n' | '\r') => {
                    reports.push(Diagnostic::error("K0003", open, "unterminated string"));
                    return;
                }
                Some('"') => {
                    self.bump();
                    return;
                }
                Some('\\') => {
                    self.bump();
                    let slash = self.span(start);
                    match self.peek() {
                        Some('"' | '\\' | 'r' | 't' | 'n' | '0') => {
                            self.bump();
                        }
                        None | Some('\n' | '\r') => {}
                        _ => {
                            self.bump();
                            reports.push(Diagnostic::error(
                                "K0003",
                                slash,
                                "unknown escape sequence",
                            ));
                        }
                    }
                }
                Some(c) => {
                    self.bump();
                    if c < ' ' {
                        reports.push(Diagnostic::error(
                            "K0003",
                            self.span(start),
                            "control character in string",
                        ));
                    }
                }
            }
        }
    }

    fn fstring(&mut self, open: Span, reports: &mut Reports) {
        let mut brace_depth = 0usize;
        let mut in_nested_string = false;
        while !reports.stopped() {
            let start = self.pos;
            match self.peek() {
                None | Some('\n' | '\r') => {
                    reports.push(Diagnostic::error("K0003", open, "unterminated string"));
                    return;
                }
                Some('"') if brace_depth == 0 => {
                    self.bump();
                    return;
                }
                Some('"') => {
                    self.bump();
                    in_nested_string = !in_nested_string;
                }
                Some('\\') if brace_depth == 0 || in_nested_string => {
                    self.bump();
                    let slash = self.span(start);
                    match self.peek() {
                        Some('"' | '\\' | 'r' | 't' | 'n' | '0') => {
                            self.bump();
                        }
                        None | Some('\n' | '\r') => {}
                        _ => {
                            self.bump();
                            reports.push(Diagnostic::error(
                                "K0003",
                                slash,
                                "unknown escape sequence",
                            ));
                        }
                    }
                }
                Some('{') if !in_nested_string => {
                    self.bump();
                    if brace_depth == 0 && self.eat('{') {
                        continue;
                    }
                    brace_depth += 1;
                }
                Some('}') if !in_nested_string => {
                    self.bump();
                    if brace_depth == 0 && self.eat('}') {
                        continue;
                    }
                    brace_depth = brace_depth.saturating_sub(1);
                }
                Some(c) => {
                    self.bump();
                    if c < ' ' {
                        reports.push(Diagnostic::error(
                            "K0003",
                            self.span(start),
                            "control character in string",
                        ));
                    }
                }
            }
        }
    }
}

pub(crate) fn scan(
    text: &str,
    base: usize,
    remaining: usize,
    tokens: &mut Vec<Token>,
    starts: &mut Vec<usize>,
    reports: &mut Reports,
) {
    use Kind::*;
    let mut s = Scanner { text, pos: base };
    while !reports.stopped() {
        let start = s.pos;
        let Some(c) = s.bump() else {
            tokens.push(Token {
                kind: Eof,
                span: s.span(start),
            });
            return;
        };
        let kind = match c {
            ' ' | '\t' => continue,
            '/' if s.eat('/') => {
                while !matches!(s.peek(), None | Some('\n' | '\r')) && !reports.stopped() {
                    let offset = s.pos;
                    if s.bump() == Some('\0') {
                        reports.push(Diagnostic::error("K0002", s.span(offset), "NUL in comment"));
                    }
                }
                continue;
            }
            '\n' => Nl,
            '\r' if s.eat('\n') => Nl,
            'a'..='z' | 'A'..='Z' | '_' => {
                while s
                    .peek()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    s.bump();
                }
                if &text[start..s.pos] == "f" && s.eat('"') {
                    FString
                } else {
                    match &text[start..s.pos] {
                        "fn" => Fn,
                        "async" => Async,
                        "await" => Await,
                        "struct" => Struct,
                        "enum" => Enum,
                        "impl" => Impl,
                        "trait" | "protocol" => Protocol,
                        "match" => Match,
                        "pub" => Pub,
                        "const" => Const,
                        "import" => Import,
                        "let" => Let,
                        "var" => Var,
                        "if" => If,
                        "else" => Else,
                        "while" => While,
                        "loop" => Loop,
                        "for" => For,
                        "in" => In,
                        "break" => Break,
                        "continue" => Continue,
                        "return" => Return,
                        "true" => True,
                        "false" => False,
                        "int" | "i64" | "bool" | "str" | "unit" => Type,
                        _ => Ident,
                    }
                }
            }
            '0'..='9' => {
                while s.peek().is_some_and(|c| c.is_ascii_digit()) {
                    s.bump();
                }
                let mut is_float = false;
                if s.peek() == Some('.')
                    && s.text[s.pos + 1..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_digit())
                {
                    is_float = true;
                    s.bump(); // '.'
                    while s.peek().is_some_and(|c| c.is_ascii_digit()) {
                        s.bump();
                    }
                }
                if matches!(s.peek(), Some('e' | 'E')) {
                    is_float = true;
                    s.bump();
                    if matches!(s.peek(), Some('+' | '-')) {
                        s.bump();
                    }
                    let exp_start = s.pos;
                    while s.peek().is_some_and(|c| c.is_ascii_digit()) {
                        s.bump();
                    }
                    if s.pos == exp_start {
                        reports.push(Diagnostic::error(
                            "K0002",
                            s.span(start),
                            "invalid float exponent",
                        ));
                    }
                }
                if is_float { Float } else { Integer }
            }
            '"' => String,
            '(' => LParen,
            ')' => RParen,
            '{' => LBrace,
            '}' => RBrace,
            '[' => LBracket,
            ']' => RBracket,
            '.' if s.eat('.') => {
                if s.eat('=') {
                    DotDotEq
                } else {
                    DotDot
                }
            }
            '.' => Dot,
            ',' => Comma,
            ':' => Colon,
            '?' => Question,
            '=' if s.eat('>') => FatArrow,
            '-' if s.eat('>') => Arrow,
            '-' if s.eat('=') => SubAssign,
            '+' if s.eat('=') => AddAssign,
            '*' if s.eat('=') => MulAssign,
            '/' if s.eat('=') => DivAssign,
            '|' if s.eat('|') => Or,
            '&' if s.eat('&') => And,
            '=' if s.eat('=') => Eq,
            '!' if s.eat('=') => Ne,
            '<' if s.eat('=') => Le,
            '>' if s.eat('=') => Ge,
            '=' => Assign,
            '!' => Bang,
            '<' => Lt,
            '>' => Gt,
            '+' => Plus,
            '-' => Minus,
            '*' => Star,
            '/' => Slash,
            '%' => Percent,
            _ => {
                reports.push(Diagnostic::error(
                    "K0002",
                    s.span(start),
                    "unexpected character",
                ));
                continue;
            }
        };
        if tokens.len() == MAX_TOKENS.min(remaining) {
            reports.push(Diagnostic::limit(
                Span { start, end: start },
                "token limit exceeded",
            ));
            return;
        }
        if kind == String {
            s.string(s.span(start), reports);
        } else if kind == FString {
            s.fstring(s.span(start), reports);
        }
        if kind == Nl {
            starts.push(s.pos);
        }
        tokens.push(Token {
            kind,
            span: s.span(start),
        });
    }
}
