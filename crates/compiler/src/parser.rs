use crate::{Diagnostic, Kind, Kind::*, Span, Token, diagnostic::Reports};

const MAX_NODES: usize = 250_000;
const PROJECT_NODES: usize = 1_000_000;
fn node_limit(used: usize) -> usize {
    used.saturating_add(MAX_NODES).min(PROJECT_NODES)
}
const MAX_DEPTH: usize = 128;

pub type NodeId = usize;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Ast {
    pub(crate) files: Vec<crate::modules::File>,
    pub(crate) public: std::collections::BTreeSet<usize>,
    pub imports: Vec<NodeId>,
    pub roots: Vec<NodeId>,
    pub nodes: Vec<Node>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Node {
    pub span: Span,
    pub syntax: Syntax,
    // Height of the expression subtree, including the left spine of a flat chain.
    height: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Syntax {
    Import {
        path: std::string::String,
        item: Span,
        alias: Option<Span>,
    },
    Struct {
        name: Span,
        fields: Vec<(Span, NodeId)>,
    },
    Construct {
        name: Span,
        fields: Vec<(Span, NodeId)>,
    },
    Project {
        base: NodeId,
        field: Span,
    },
    Unit,
    Function {
        name: Span,
        params: Vec<NodeId>,
        result: Option<NodeId>,
        body: NodeId,
    },
    Parameter {
        name: Span,
        ty: NodeId,
    },
    Type,
    Application {
        name: Span,
        args: Vec<NodeId>,
    },
    Nullable(NodeId),
    Propagate {
        input: NodeId,
        question: Span,
    },
    Match {
        input: NodeId,
        arms: Vec<NodeId>,
    },
    Arm {
        pattern: Span,
        binding: Option<Span>,
        body: NodeId,
    },
    Block(Vec<NodeId>),
    Binding {
        mutable: bool,
        name: Span,
        ty: Option<NodeId>,
        value: NodeId,
    },
    Assignment {
        name: Span,
        op: Token,
        value: NodeId,
    },
    Conditional {
        condition: NodeId,
        then_block: NodeId,
        else_block: Option<NodeId>,
    },
    Return(Option<NodeId>),
    UnitStatement(NodeId),
    Call {
        name: Span,
        args: Vec<NodeId>,
    },
    Group(NodeId),
    Unary {
        op: Token,
        operand: NodeId,
    },
    Binary {
        left: NodeId,
        op: Token,
        right: NodeId,
    },
    Integer,
    String,
    Boolean(bool),
    Name,
    Error,
}

#[derive(Clone, Copy)]
enum Context {
    File,
    Block,
    Params,
    CallArgs,
    Paren,
}

type Parsed<T> = Result<T, ()>;

struct Parser<'a> {
    text: &'a str,
    node_limit: usize,
    tokens: &'a mut [Token],
    pos: usize,
    ast: &'a mut Ast,
    reports: &'a mut Reports,
    events: usize,
    skips: usize,
}

pub(crate) fn parse(text: &str, tokens: &mut [Token], ast: &mut Ast, reports: &mut Reports) {
    let mut p = Parser {
        text,
        node_limit: node_limit(ast.nodes.len()),
        tokens,
        pos: 0,
        ast,
        reports,
        events: 0,
        skips: 0,
    };
    p.lines();
    while p.at(Import) && !p.reports.stopped() {
        let start = p.bump().span.start;
        match p.import(start).or_else(|_| p.recover(Context::File, start)) {
            Ok(id) => p.ast.imports.push(id),
            Err(()) => break,
        }
        p.lines();
    }
    while !p.at(Eof) && !p.reports.stopped() {
        let start = p.token().span.start;
        let public = p.eat(Pub);
        let item = if matches!(p.token().kind, Fn | Struct) {
            let kind = p.bump().kind;
            if public {
                p.ast.public.insert(p.token().span.start);
            }
            if kind == Fn {
                p.function(start)
            } else {
                p.structure(start)
            }
        } else {
            p.unexpected("expected a function or struct declaration")
        };
        match item.or_else(|_| p.recover(Context::File, start)) {
            Ok(id) => p.ast.roots.push(id),
            Err(()) => break,
        }
        p.lines();
    }
}

impl Parser<'_> {
    fn token(&self) -> Token {
        self.tokens[self.pos]
    }
    fn at(&self, kind: Kind) -> bool {
        self.token().kind == kind
    }
    fn bump(&mut self) -> Token {
        let t = self.token();
        if t.kind != Eof {
            self.pos = self.pos.saturating_add(1);
        }
        t
    }
    fn eat(&mut self, kind: Kind) -> bool {
        if !self.at(kind) {
            return false;
        }
        self.bump();
        true
    }
    fn need(&mut self, kind: Kind, message: &'static str) -> Parsed<Span> {
        if self.at(kind) {
            Ok(self.bump().span)
        } else {
            self.unexpected(message)
        }
    }
    fn unexpected<T>(&mut self, message: &'static str) -> Parsed<T> {
        self.reports.push(Diagnostic::error(
            if matches!(self.token().kind, Struct | Match | Import | Pub) {
                "K1100"
            } else {
                "K0101"
            },
            self.token().span,
            message,
        ));
        Err(())
    }
    fn limit<T>(&mut self, span: Span, message: &'static str) -> Parsed<T> {
        self.reports.push(Diagnostic::limit(span, message));
        Err(())
    }
    fn missing(&mut self, open: Span, message: &'static str) {
        let mut d = Diagnostic::error("K0102", open, message);
        d.related = Some((self.token().span, "stopped here"));
        self.reports.push(d);
    }
    fn node(&mut self, start: usize, syntax: Syntax, height: usize) -> Parsed<NodeId> {
        if self.reports.stopped() {
            return Err(());
        }
        let id = self.ast.nodes.len();
        if id == self.node_limit {
            return self.limit(self.token().span, "AST node limit exceeded");
        }
        let end = self.tokens[self.pos.saturating_sub(1)].span.end.max(start);
        self.ast.nodes.push(Node {
            span: Span { start, end },
            syntax,
            height,
        });
        Ok(id)
    }
    fn deeper(&mut self, depth: usize) -> Parsed<usize> {
        if depth >= MAX_DEPTH {
            self.limit(self.token().span, "syntax depth exceeded")
        } else {
            Ok(depth.saturating_add(1))
        }
    }
    fn lines(&mut self) {
        while self.eat(Nl) {}
    }
    fn after_lines(&self) -> usize {
        let mut i = self.pos;
        while self.tokens[i].kind == Nl {
            i = i.saturating_add(1);
        }
        i
    }
    fn boundary(&self) -> bool {
        if matches!(self.token().kind, RBrace | Fn | Struct | Pub | Eof) {
            return true;
        }
        if !self.at(Nl) {
            return false;
        }
        let i = self.after_lines();
        match self.tokens[i].kind {
            Let | Var | If | Return | Fn | Struct | RBrace | Eof => true,
            Ident => matches!(self.tokens[i.saturating_add(1)].kind, Assign | AddAssign),
            _ => false,
        }
    }
    fn continuation(&mut self) {
        if !self.boundary() {
            self.lines();
        }
    }

    fn recover(&mut self, ctx: Context, start: usize) -> Parsed<NodeId> {
        if self.reports.stopped() {
            return Err(());
        }
        if self.events == 100 {
            return self.limit(self.token().span, "too many recovery events");
        }
        self.events = self.events.saturating_add(1);
        let mut skipped = 0usize;
        loop {
            let stop = match ctx {
                Context::File => matches!(self.token().kind, Fn | Struct | Pub | Eof),
                Context::Block => {
                    matches!(self.token().kind, Nl | RBrace | Fn | Struct | Pub | Eof)
                }
                _ => self.at(RParen) || self.boundary(),
            };
            if stop {
                break;
            }
            if self.skips == 2048 {
                return self.limit(self.token().span, "file recovery limit exceeded");
            }
            if skipped == 64 {
                return self.limit(self.token().span, "recovery site limit exceeded");
            }
            self.bump();
            skipped = skipped.saturating_add(1);
            self.skips = self.skips.saturating_add(1);
        }
        self.node(start, Syntax::Error, 0)
    }

    fn import(&mut self, start: usize) -> Parsed<NodeId> {
        let mut part = self.need(Ident, "expected module name")?;
        let mut path = std::string::String::new();
        loop {
            path.push_str(&self.text[part.start..part.end]);
            self.need(Dot, "expected '.' before imported item")?;
            part = self.need(Ident, "expected import component")?;
            if !self.at(Dot) {
                break;
            }
            path.push('/');
        }
        path.push_str(".krm");
        let alias = if self.at(Ident)
            && &self.text[self.token().span.start..self.token().span.end] == "as"
        {
            self.bump();
            Some(self.need(Ident, "expected import alias")?)
        } else {
            None
        };
        if !matches!(self.token().kind, Nl | Eof) {
            return self.unexpected("expected newline after import");
        }
        self.node(
            start,
            Syntax::Import {
                path,
                item: part,
                alias,
            },
            0,
        )
    }

    fn function(&mut self, start: usize) -> Parsed<NodeId> {
        let name = self.need(Ident, "expected function name")?;
        let params = self.list(Context::Params, 0)?;
        let result = if self.eat(Arrow) {
            self.continuation();
            Some(self.ty()?)
        } else {
            None
        };
        let body = self.block(0)?;
        self.node(
            start,
            Syntax::Function {
                name,
                params,
                result,
                body,
            },
            0,
        )
    }
    fn structure(&mut self, start: usize) -> Parsed<NodeId> {
        let name = self.need(Ident, "expected struct name")?;
        self.need(LBrace, "expected '{' after struct name")?;
        let fields = self.fields(RBrace, 0)?;
        self.node(start, Syntax::Struct { name, fields }, 0)
    }

    fn fields(&mut self, close: Kind, depth: usize) -> Parsed<Vec<(Span, NodeId)>> {
        let mut fields = Vec::new();
        loop {
            let next = self.after_lines();
            if self.tokens[next].kind == close {
                self.pos = next;
                self.bump();
                break;
            }
            if close == RParen && self.boundary() {
                return self.unexpected("expected initializer or ')'");
            }
            self.lines();
            if close == RBrace && self.eat(Pub) {
                self.ast.public.insert(self.token().span.start);
            }
            let name = self.need(Ident, "expected field name")?;
            if fields.len() == 64 {
                return self.limit(name, "field limit exceeded");
            }
            self.need(Colon, "expected ':' after field name")?;
            self.continuation();
            let value = if close == RBrace {
                self.ty()?
            } else {
                self.expr(depth, 1)?
            };
            fields.push((name, value));
            if !self.eat(Comma) && self.tokens[self.after_lines()].kind != close {
                return self.unexpected("expected comma or closing delimiter");
            }
        }
        Ok(fields)
    }

    fn ty(&mut self) -> Parsed<NodeId> {
        self.type_at(0)
    }
    fn type_at(&mut self, depth: usize) -> Parsed<NodeId> {
        let span = if self.at(Ident) {
            self.bump().span
        } else {
            self.need(Type, "expected a type")?
        };
        let mut height = 0;
        let mut id = if self.at(Lt) {
            let nested = self.deeper(depth)?;
            self.tokens[self.pos].kind = TypeOpen;
            self.bump();
            self.lines();
            let mut args = Vec::new();
            if !matches!(self.token().kind, Gt | Ge) {
                loop {
                    let arg = self.type_at(nested)?;
                    height = height.max(self.ast.nodes[arg].height);
                    args.push(arg);
                    if !self.eat(Comma) {
                        break;
                    }
                    self.lines();
                }
            }
            self.lines();
            match self.token().kind {
                Gt => {
                    self.tokens[self.pos].kind = TypeClose;
                    self.bump();
                }
                Ge => {
                    self.tokens[self.pos].kind = TypeCloseAssign;
                }
                _ => return self.unexpected("expected '>' after type argument"),
            }
            height += 1;
            let id = self.node(span.start, Syntax::Application { name: span, args }, height)?;
            if self.at(TypeCloseAssign) {
                self.ast.nodes[id].span.end = self.token().span.start + 1;
            }
            id
        } else {
            self.node(span.start, Syntax::Type, 0)?
        };
        while self.at(Question) {
            self.deeper(depth + height)?;
            self.bump();
            height += 1;
            id = self.node(span.start, Syntax::Nullable(id), height)?;
        }
        Ok(id)
    }
    fn parameter(&mut self) -> Parsed<NodeId> {
        let name = self.need(Ident, "expected parameter name")?;
        self.need(Colon, "expected ':' after parameter name")?;
        self.continuation();
        let ty = self.ty()?;
        self.node(name.start, Syntax::Parameter { name, ty }, 0)
    }

    // Commit whitespace before ')' only after confirming that it belongs to this list.
    fn close(&mut self) -> bool {
        let i = self.after_lines();
        if self.tokens[i].kind != RParen {
            return false;
        }
        self.pos = i;
        self.bump();
        true
    }
    fn list(&mut self, ctx: Context, depth: usize) -> Parsed<Vec<NodeId>> {
        let open = self.need(LParen, "expected '('")?;
        let mut items = Vec::new();
        let group = matches!(ctx, Context::Paren);
        if self.close() {
            return Ok(items);
        }
        loop {
            let start = self.token().span.start;
            if self.boundary() {
                self.missing(open, "unclosed '('");
                items.push(self.recover(ctx, start)?);
                break;
            }
            self.lines();
            let item = if matches!(ctx, Context::Params) {
                self.parameter()
            } else {
                self.expr(depth, 1)
            };
            if let Ok(id) = item {
                items.push(id);
                if self.close() {
                    break;
                }
                if !group && self.eat(Comma) {
                    continue;
                }
                if !self.boundary() {
                    self.reports.push(Diagnostic::error(
                        "K0101",
                        self.token().span,
                        if group {
                            "expected ')'"
                        } else {
                            "expected ',' or ')'"
                        },
                    ));
                }
            }
            items.push(self.recover(ctx, self.token().span.start)?);
            if !self.eat(RParen) {
                self.missing(open, "unclosed '('");
            }
            break;
        }
        Ok(items)
    }

    fn block(&mut self, depth: usize) -> Parsed<NodeId> {
        let depth = self.deeper(depth)?;
        let open = self.need(LBrace, "expected '{' on the header line")?;
        let mut statements = Vec::new();
        self.lines();
        while !self.eat(RBrace) {
            if self.at(Fn) || self.at(Struct) || self.at(Pub) || self.at(Eof) {
                self.missing(open, "unclosed '{'");
                statements.push(self.recover(Context::Block, self.token().span.start)?);
                break;
            }
            let start = self.token().span.start;
            let result = self.statement(depth).and_then(|id| {
                if matches!(self.token().kind, Nl | RBrace | Fn | Struct | Pub | Eof) {
                    Ok(id)
                } else {
                    self.unexpected("expected a newline or '}' after statement")
                }
            });
            statements.push(result.or_else(|_| self.recover(Context::Block, start))?);
            self.lines();
        }
        let height = statements
            .iter()
            .map(|&id| self.ast.nodes[id].height)
            .max()
            .unwrap_or(0);
        self.node(open.start, Syntax::Block(statements), height + 1)
    }
    fn statement(&mut self, depth: usize) -> Parsed<NodeId> {
        let t = self.token();
        let start = t.span.start;
        let kind = match t.kind {
            Let | Var => {
                self.bump();
                let name = self.need(Ident, "expected binding name")?;
                let ty = if self.eat(Colon) {
                    self.continuation();
                    Some(self.type_at(depth)?)
                } else {
                    None
                };
                if !self.eat(TypeCloseAssign) {
                    self.need(Assign, "expected '=' in binding")?;
                }
                self.continuation();
                let value = self.expr(depth, 1)?;
                Syntax::Binding {
                    mutable: t.kind == Var,
                    name,
                    ty,
                    value,
                }
            }
            Ident if matches!(self.tokens[self.pos + 1].kind, Assign | AddAssign) => {
                let name = self.bump().span;
                let op = self.bump();
                self.continuation();
                let value = self.expr(depth, 1)?;
                Syntax::Assignment { name, op, value }
            }
            Ident | Match | LParen | Integer | String | True | False => {
                let value = self.expr(depth, 1)?;
                if !matches!(
                    self.ast.nodes[value].syntax,
                    Syntax::Call { .. }
                        | Syntax::Construct { .. }
                        | Syntax::Match { .. }
                        | Syntax::Propagate { .. }
                ) {
                    return self.unexpected("expected a call, match or propagation statement");
                }
                Syntax::UnitStatement(value)
            }
            If => {
                let nested = self.deeper(depth)?;
                self.bump();
                let condition = self.expr(nested, 1)?;
                let then_block = self.block(nested)?;
                let else_block = if self.eat(Else) {
                    Some(self.block(nested)?)
                } else {
                    None
                };
                Syntax::Conditional {
                    condition,
                    then_block,
                    else_block,
                }
            }
            Return => {
                self.bump();
                let value = if matches!(self.token().kind, Nl | RBrace | Fn | Struct | Pub | Eof) {
                    None
                } else {
                    Some(self.expr(depth, 1)?)
                };
                Syntax::Return(value)
            }
            _ => return self.unexpected("expected a statement"),
        };
        // Arm blocks nest inside expressions. Include their left spines when
        // checking an enclosing chain, even though the parser loops over it.
        let height = match &kind {
            Syntax::Binding { value, .. }
            | Syntax::Assignment { value, .. }
            | Syntax::UnitStatement(value)
            | Syntax::Return(Some(value)) => self.ast.nodes[*value].height,
            Syntax::Conditional {
                condition,
                then_block,
                else_block,
            } => {
                1 + self.ast.nodes[*condition]
                    .height
                    .max(self.ast.nodes[*then_block].height)
                    .max(else_block.map_or(0, |x| self.ast.nodes[x].height))
            }
            _ => 0,
        };
        self.node(start, kind, height)
    }

    fn call(&mut self, name: Span, depth: usize) -> Parsed<NodeId> {
        let nested = self.deeper(depth)?;
        let mut i = self.pos.saturating_add(1);
        while self.tokens[i].kind == Nl {
            i = i.saturating_add(1);
        }
        if self.tokens[i].kind == Ident && self.tokens[i.saturating_add(1)].kind == Colon {
            self.bump();
            let fields = self.fields(RParen, nested)?;
            let height = fields
                .iter()
                .map(|&(_, id)| self.ast.nodes[id].height)
                .max()
                .unwrap_or(0)
                .saturating_add(1);
            return self.node(name.start, Syntax::Construct { name, fields }, height);
        }
        let args = self.list(Context::CallArgs, nested)?;
        let height = args
            .iter()
            .map(|&id| self.ast.nodes[id].height)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        self.node(name.start, Syntax::Call { name, args }, height)
    }
    fn match_expr(&mut self, depth: usize) -> Parsed<NodeId> {
        let start = self.bump().span.start;
        let nested = self.deeper(depth)?;
        let input = self.expr(nested, 1)?;
        self.need(LBrace, "expected '{' after match input")?;
        let mut arms = Vec::new();
        let mut height = self.ast.nodes[input].height;
        self.lines();
        while !self.eat(RBrace) {
            let pattern = self.need(Ident, "expected a variant pattern")?;
            let binding = if self.eat(LParen) {
                self.lines();
                let name = self.need(Ident, "expected a payload name or '_'")?;
                self.lines();
                self.need(RParen, "expected ')' after payload name")?;
                Some(name)
            } else {
                None
            };
            self.need(FatArrow, "expected '=>' after pattern")?;
            self.lines();
            let body = if self.at(LBrace) {
                self.block(nested)?
            } else {
                self.expr(nested, 1)?
            };
            height = height.max(self.ast.nodes[body].height);
            arms.push(self.node(
                pattern.start,
                Syntax::Arm {
                    pattern,
                    binding,
                    body,
                },
                0,
            )?);
            if !self.eat(Comma) && self.tokens[self.after_lines()].kind != RBrace {
                return self.unexpected("expected ',' or '}' after match arm");
            }
            self.lines();
        }
        self.node(start, Syntax::Match { input, arms }, height + 1)
    }
    fn expr(&mut self, depth: usize, min: u8) -> Parsed<NodeId> {
        let t = self.token();
        let start = t.span.start;
        let mut left = match t.kind {
            Match => self.match_expr(depth)?,
            Minus | Bang => {
                let nested = self.deeper(depth)?;
                let op = self.bump();
                self.continuation();
                let operand = self.expr(nested, 6)?;
                let h = self.ast.nodes[operand].height.saturating_add(1);
                self.node(start, Syntax::Unary { op, operand }, h)?
            }
            LParen => {
                let nested = self.deeper(depth)?;
                let group = self.list(Context::Paren, nested)?;
                if group.is_empty() {
                    self.node(start, Syntax::Unit, 1)?
                } else {
                    let inner = group[0];
                    let h = self.ast.nodes[inner].height.saturating_add(1);
                    self.node(start, Syntax::Group(inner), h)?
                }
            }
            Ident | Integer | String | True | False => {
                self.bump();
                if t.kind == Ident && self.at(LParen) {
                    self.call(t.span, depth)?
                } else {
                    let kind = match t.kind {
                        Ident => Syntax::Name,
                        Integer => Syntax::Integer,
                        String => Syntax::String,
                        _ => Syntax::Boolean(t.kind == True),
                    };
                    self.node(start, kind, 0)?
                }
            }
            _ => return self.unexpected("expected an expression"),
        };
        while matches!(self.token().kind, Dot | Question) {
            let height = self.ast.nodes[left].height.saturating_add(1);
            self.deeper(depth.saturating_add(self.ast.nodes[left].height))?;
            if self.at(Question) {
                let question = self.bump().span;
                left = self.node(
                    start,
                    Syntax::Propagate {
                        input: left,
                        question,
                    },
                    height,
                )?;
                continue;
            }
            self.bump();
            let field = self.need(Ident, "expected field name after '.'")?;
            left = self.node(start, Syntax::Project { base: left, field }, height)?;
        }
        let mut compared = false;
        loop {
            let precedence = match self.token().kind {
                Or => 1,
                And => 2,
                Eq | Ne | Lt | Le | Gt | Ge => 3,
                Plus | Minus => 4,
                Star | Slash | Percent => 5,
                _ => break,
            };
            if precedence < min {
                break;
            }
            if precedence == 3 && compared {
                return self.unexpected("comparisons cannot be chained");
            }
            compared = precedence == 3;
            self.deeper(depth.saturating_add(self.ast.nodes[left].height))?;
            let op = self.bump();
            self.continuation();
            let right = self.expr(depth.saturating_add(1), precedence + 1)?;
            let h = self.ast.nodes[left]
                .height
                .max(self.ast.nodes[right].height)
                .saturating_add(1);
            left = self.node(start, Syntax::Binary { left, op, right }, h)?;
        }
        Ok(left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Isolate counters that can otherwise be masked by token and diagnostic limits.
    #[test]
    fn graph_arena_stops_at_combined_limit() {
        let mut ast = Ast::default();
        let mut reports = Reports::default();
        let eof = Token {
            kind: Eof,
            span: Span { start: 7, end: 7 },
        };
        // Isolate arena accounting from the earlier token budget.
        for _ in 0..4 {
            let mut p = Parser {
                text: "",
                tokens: &mut [eof],
                pos: 0,
                node_limit: node_limit(ast.nodes.len()),
                ast: &mut ast,
                reports: &mut reports,
                events: 0,
                skips: 0,
            };
            for _ in 0..MAX_NODES {
                p.node(7, Syntax::Error, 0).unwrap();
            }
        }
        assert_eq!(ast.nodes.len(), PROJECT_NODES);
        let mut p = Parser {
            text: "",
            tokens: &mut [eof],
            pos: 0,
            node_limit: node_limit(ast.nodes.len()),
            ast: &mut ast,
            reports: &mut reports,
            events: 0,
            skips: 0,
        };
        assert!(p.node(7, Syntax::Error, 0).is_err());
        assert_eq!(reports.finish()[0].code, "K0199");
    }

    #[test]
    fn arena_limit_preserves_partial_tree() {
        let eof = Token {
            kind: Eof,
            span: Span { start: 12, end: 12 },
        };
        let mut ast = Ast::default();
        let mut reports = Reports::default();
        let mut p = Parser {
            text: "",
            node_limit: MAX_NODES,
            tokens: &mut [eof],
            pos: 0,
            ast: &mut ast,
            reports: &mut reports,
            events: 0,
            skips: 0,
        };
        for i in 0..250_000 {
            assert_eq!(p.node(12, Syntax::Error, 0), Ok(i));
        }
        assert!(!p.reports.stopped());
        assert!(p.node(12, Syntax::Error, 0).is_err());
        assert_eq!(ast.nodes.len(), 250_000);
        let d = reports.finish();
        assert_eq!(d[0].code, "K0199");
        assert_eq!(d[0].span, eof.span);
    }

    #[test]
    fn regression_recovery_limit_precedes_full_arena() {
        let mut tokens = [Token {
            kind: RParen,
            span: Span { start: 0, end: 1 },
        }; 66];
        tokens[65].kind = Eof;
        let mut ast = Ast::default();
        let mut reports = Reports::default();
        let mut p = Parser {
            text: "",
            node_limit: MAX_NODES,
            tokens: &mut tokens,
            pos: 0,
            ast: &mut ast,
            reports: &mut reports,
            events: 0,
            skips: 0,
        };
        for _ in 0..MAX_NODES {
            p.node(0, Syntax::Error, 0).unwrap();
        }
        assert!(p.recover(Context::File, 0).is_err());
        let diagnostics = reports.finish();
        assert_eq!(diagnostics[0].code, "K0199");
        assert_eq!(diagnostics[0].message, "recovery site limit exceeded");
    }

    #[test]
    fn recovery_event_limit_is_independent_of_skip_count() {
        let eof = Token {
            kind: Eof,
            span: Span::default(),
        };
        let mut ast = Ast::default();
        let mut reports = Reports::default();
        let mut p = Parser {
            text: "",
            node_limit: MAX_NODES,
            tokens: &mut [eof],
            pos: 0,
            ast: &mut ast,
            reports: &mut reports,
            events: 0,
            skips: 0,
        };
        for i in 0..100 {
            assert_eq!(p.recover(Context::Block, 0), Ok(i));
        }
        assert!(!p.reports.stopped());
        assert!(p.recover(Context::Block, 0).is_err());
        assert_eq!(p.skips, 0);
        assert_eq!(reports.finish()[0].message, "too many recovery events");
    }
}
