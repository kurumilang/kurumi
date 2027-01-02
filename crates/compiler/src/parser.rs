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
pub enum FPart {
    Literal(std::string::String),
    Expr(NodeId),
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
        type_params: Vec<Span>,
        fields: Vec<(Span, NodeId)>,
    },
    Enum {
        name: Span,
        type_params: Vec<Span>,
        variants: Vec<(Span, Vec<NodeId>)>,
    },
    TypeAlias {
        name: Span,
        target: NodeId,
    },
    Protocol {
        name: Span,
        requirements: Vec<NodeId>,
    },
    Requirement {
        name: Span,
        params: Vec<NodeId>,
        result: Option<NodeId>,
    },
    Impl {
        target: Span,
        methods: Vec<NodeId>,
    },
    Const {
        name: Span,
        ty: NodeId,
        value: NodeId,
    },
    LetElse {
        variant: Span,
        binding: Span,
        value: NodeId,
        else_block: NodeId,
    },
    SelfType,
    Construct {
        name: Span,
        type_args: Vec<NodeId>,
        fields: Vec<(Span, NodeId)>,
    },
    Project {
        base: NodeId,
        field: Span,
    },
    TupleProject {
        base: NodeId,
        index: Span,
    },
    Tuple(Vec<NodeId>),
    TupleType(Vec<NodeId>),
    FnType {
        params: Vec<NodeId>,
        result: Option<NodeId>,
    },
    LambdaParam {
        name: Span,
        ty: Option<NodeId>,
    },
    Lambda {
        is_async: bool,
        params: Vec<NodeId>,
        result: Option<NodeId>,
        body: NodeId,
    },
    TupleBind {
        mutable: bool,
        name: Span,
    },
    TupleDestructure {
        mutable: bool,
        bindings: Vec<NodeId>,
        value: NodeId,
    },
    List(Vec<NodeId>),
    Index {
        base: NodeId,
        index: NodeId,
    },
    IndexAssign {
        target: Span,
        index: NodeId,
        value: NodeId,
    },
    MethodCall {
        receiver: NodeId,
        name: Span,
        args: Vec<NodeId>,
    },
    Unit,
    Function {
        is_async: bool,
        name: Span,
        type_params: Vec<Span>,
        bounds: Vec<(usize, Span)>,
        params: Vec<NodeId>,
        result: Option<NodeId>,
        body: NodeId,
    },
    Await(NodeId),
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
        qualifier: Option<Span>,
        pattern: Span,
        synthetic: Option<&'static str>,
        guard: Option<NodeId>,
        binding: Option<Span>,
        bindings: Vec<NodeId>,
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
    IfExpr {
        condition: NodeId,
        then_expr: NodeId,
        else_expr: NodeId,
    },
    While {
        condition: NodeId,
        body: NodeId,
    },
    Loop {
        body: NodeId,
    },
    For {
        var: Span,
        start: NodeId,
        end: NodeId,
        inclusive: bool,
        body: NodeId,
    },
    ForIn {
        var: Span,
        iterable: NodeId,
        body: NodeId,
    },
    Break,
    Continue,
    Return(Option<NodeId>),
    UnitStatement(NodeId),
    Call {
        name: Span,
        type_args: Vec<NodeId>,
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
    Float,
    String,
    FString(Vec<FPart>),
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
        let item = if p.at_type_alias() {
            p.bump();
            if public {
                p.ast.public.insert(p.token().span.start);
            }
            p.type_alias(start)
        } else if matches!(
            p.token().kind,
            Async | Fn | Struct | Enum | Impl | Protocol | Const
        ) {
            let is_async = p.eat(Async);
            if is_async {
                if !p.at(Fn) {
                    p.unexpected("expected 'fn' after 'async'")
                } else {
                    p.bump();
                    if public {
                        p.ast.public.insert(p.token().span.start);
                    }
                    p.function(start, true)
                }
            } else {
                let kind = p.bump().kind;
                if public && kind != Impl {
                    p.ast.public.insert(p.token().span.start);
                }
                if kind == Fn {
                    p.function(start, false)
                } else if kind == Protocol {
                    p.protocol(start)
                } else if kind == Struct {
                    p.structure(start)
                } else if kind == Enum {
                    p.enum_decl(start)
                } else if kind == Const {
                    p.const_decl(start)
                } else {
                    p.impl_block(start)
                }
            }
        } else {
            p.unexpected("expected a top-level declaration")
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
        let is_fn_decl = |idx: usize| {
            self.tokens.get(idx).is_some_and(|t| t.kind == Fn)
                && self.tokens.get(idx + 1).is_some_and(|t| t.kind != LParen)
        };
        if matches!(
            self.token().kind,
            RBrace | Struct | Enum | Impl | Protocol | Const | Pub | Eof
        ) || is_fn_decl(self.pos)
        {
            return true;
        }
        if !self.at(Nl) {
            return false;
        }
        let i = self.after_lines();
        match self.tokens[i].kind {
            Let | Var | If | Return | Struct | Enum | Impl | Protocol | Const | RBrace | Eof => {
                true
            }
            Fn => is_fn_decl(i),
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
                Context::File => {
                    self.at_type_alias() || matches!(self.token().kind, Fn | Struct | Pub | Eof)
                }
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

    fn at_type_alias(&self) -> bool {
        let token = self.token();
        token.kind == Ident && &self.text[token.span.start..token.span.end] == "type"
    }

    fn type_alias(&mut self, start: usize) -> Parsed<NodeId> {
        let name = self.need(Ident, "expected type alias name")?;
        self.need(Assign, "expected '=' after type alias name")?;
        self.continuation();
        let target = self.ty()?;
        self.node(start, Syntax::TypeAlias { name, target }, 0)
    }

    fn const_decl(&mut self, start: usize) -> Parsed<NodeId> {
        let name = self.need(Ident, "expected constant name")?;
        self.need(Colon, "expected ':' and explicit type in const declaration")?;
        self.continuation();
        let ty = self.type_at(0)?;
        if !self.eat(TypeCloseAssign) {
            self.need(Assign, "expected '=' in const declaration")?;
        }
        self.continuation();
        let value = self.expr(0, 1)?;
        let h = self.ast.nodes[value].height.saturating_add(1);
        self.node(start, Syntax::Const { name, ty, value }, h)
    }

    fn protocol(&mut self, start: usize) -> Parsed<NodeId> {
        let name = self.need(Ident, "expected protocol name")?;
        self.need(LBrace, "expected '{' after protocol name")?;
        let mut requirements = Vec::new();
        self.lines();
        while !self.eat(RBrace) {
            let at = self.need(Fn, "expected method signature")?.start;
            let name = self.need(Ident, "expected method name")?;
            let params = self.list(Context::Params, 0)?;
            let result = if self.eat(Arrow) {
                self.continuation();
                Some(self.ty()?)
            } else {
                None
            };
            requirements.push(self.node(
                at,
                Syntax::Requirement {
                    name,
                    params,
                    result,
                },
                0,
            )?);
            if !self.at(Nl) && !self.at(RBrace) {
                return self.unexpected("expected newline after method signature");
            }
            self.lines();
        }
        self.node(start, Syntax::Protocol { name, requirements }, 0)
    }

    fn function(&mut self, start: usize, is_async: bool) -> Parsed<NodeId> {
        let name = self.need(Ident, "expected function name")?;
        let mut type_params = Vec::new();
        let mut bounds = Vec::new();
        if self.eat(Lt) {
            self.lines();
            while !self.at(Gt) && !self.at(Eof) {
                type_params.push(self.need(Ident, "expected type parameter name")?);
                if self.eat(Colon) {
                    loop {
                        bounds.push((
                            type_params.len() - 1,
                            self.need(Ident, "expected protocol after bound")?,
                        ));
                        if !self.eat(Plus) {
                            break;
                        }
                    }
                }
                self.lines();
                if !self.eat(Comma) {
                    break;
                }
                self.lines();
            }
            self.need(Gt, "expected '>' after type parameters")?;
        }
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
                is_async,
                name,
                type_params,
                bounds,
                params,
                result,
                body,
            },
            0,
        )
    }
    fn structure(&mut self, start: usize) -> Parsed<NodeId> {
        let name = self.need(Ident, "expected struct name")?;
        let type_params = self.parse_type_params()?;
        self.need(LBrace, "expected '{' after struct name")?;
        let fields = self.fields(RBrace, 0)?;
        self.node(
            start,
            Syntax::Struct {
                name,
                type_params,
                fields,
            },
            0,
        )
    }

    fn parse_type_params(&mut self) -> Parsed<Vec<Span>> {
        let mut type_params = Vec::new();
        if self.eat(Lt) {
            self.lines();
            while !self.at(Gt) && !self.at(Eof) {
                type_params.push(self.need(Ident, "expected type parameter name")?);
                self.lines();
                if !self.eat(Comma) {
                    break;
                }
                self.lines();
            }
            self.need(Gt, "expected '>' after type parameters")?;
        }
        Ok(type_params)
    }

    fn enum_decl(&mut self, start: usize) -> Parsed<NodeId> {
        let name = self.need(Ident, "expected enum name")?;
        let type_params = self.parse_type_params()?;
        self.need(LBrace, "expected '{' after enum name")?;
        let mut variants = Vec::new();
        loop {
            let next = self.after_lines();
            if self.tokens[next].kind == RBrace {
                self.pos = next;
                self.bump();
                break;
            }
            self.lines();
            let vname = self.need(Ident, "expected variant name")?;
            let mut payloads = Vec::new();
            if self.eat(LParen) {
                self.lines();
                while !self.at(RParen) && !self.at(Eof) {
                    payloads.push(self.type_at(1)?);
                    self.lines();
                    if !self.eat(Comma) {
                        break;
                    }
                    self.lines();
                }
                self.need(RParen, "expected ')' after variant payload types")?;
            }
            variants.push((vname, payloads));
            if !self.eat(Comma) && self.tokens[self.after_lines()].kind != RBrace {
                return self.unexpected("expected ',' or '}' after enum variant");
            }
            self.lines();
        }
        if variants.is_empty() {
            return self.unexpected("enum must declare at least one variant");
        }
        self.node(
            start,
            Syntax::Enum {
                name,
                type_params,
                variants,
            },
            0,
        )
    }

    fn impl_block(&mut self, start: usize) -> Parsed<NodeId> {
        let target = self.need(Ident, "expected type name after 'impl'")?;
        self.need(LBrace, "expected '{' after impl target")?;
        let mut methods = Vec::new();
        self.lines();
        while !self.eat(RBrace) && !self.at(Eof) {
            let mstart = self.token().span.start;
            let public = self.eat(Pub);
            let is_async = self.eat(Async);
            self.need(Fn, "expected 'fn' inside impl block")?;
            if public {
                self.ast.public.insert(self.token().span.start);
            }
            methods.push(self.function(mstart, is_async)?);
            self.lines();
        }
        self.node(start, Syntax::Impl { target, methods }, 0)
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
        if self.at(LParen) {
            let open = self.bump().span;
            let nested = self.deeper(depth)?;
            self.lines();
            let mut items = Vec::new();
            let mut height = 0usize;
            if !self.at(RParen) {
                loop {
                    let elem = self.type_at(nested)?;
                    height = height.max(self.ast.nodes[elem].height);
                    items.push(elem);
                    self.lines();
                    if self.eat(Comma) {
                        self.lines();
                        if self.at(RParen) {
                            break;
                        }
                        continue;
                    }
                    break;
                }
            }
            self.need(RParen, "expected ')' to close tuple type")?;
            let mut id = self.node(open.start, Syntax::TupleType(items), height + 1)?;
            while self.eat(Question) {
                let next = self.ast.nodes[id].height.saturating_add(1);
                self.deeper(depth.saturating_add(next))?;
                id = self.node(open.start, Syntax::Nullable(id), next)?;
            }
            return Ok(id);
        }
        if self.at(Fn)
            && self
                .tokens
                .get(self.pos + 1)
                .is_some_and(|t| t.kind == LParen)
        {
            let start = self.bump().span.start;
            let nested = self.deeper(depth)?;
            self.need(LParen, "expected '(' after 'fn' in function type")?;
            let mut params = Vec::new();
            let mut height = 0usize;
            self.lines();
            if !self.at(RParen) {
                loop {
                    let param = self.type_at(nested)?;
                    height = height.max(self.ast.nodes[param].height);
                    params.push(param);
                    self.lines();
                    if self.eat(Comma) {
                        self.lines();
                        if self.at(RParen) {
                            break;
                        }
                        continue;
                    }
                    break;
                }
            }
            self.need(RParen, "expected ')' to close function type parameters")?;
            let result = if self.eat(Arrow) {
                let ret = self.type_at(nested)?;
                height = height.max(self.ast.nodes[ret].height);
                Some(ret)
            } else {
                None
            };
            let mut id = self.node(start, Syntax::FnType { params, result }, height + 1)?;
            while self.eat(Question) {
                let next = self.ast.nodes[id].height.saturating_add(1);
                self.deeper(depth.saturating_add(next))?;
                id = self.node(start, Syntax::Nullable(id), next)?;
            }
            return Ok(id);
        }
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
                    let arg = if self.at(Integer)
                        && &self.text[span.start..span.end] == "Array"
                        && args.len() == 1
                    {
                        let n = self.bump().span;
                        self.node(n.start, Syntax::Integer, 0)?
                    } else {
                        self.type_at(nested)?
                    };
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
        if &self.text[name.start..name.end] == "self" && !self.at(Colon) {
            let ty = self.node(name.start, Syntax::SelfType, 0)?;
            return self.node(name.start, Syntax::Parameter { name, ty }, 0);
        }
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
                let mutable = t.kind == Var;
                if self.eat(LParen) {
                    let mut bindings = Vec::new();
                    self.lines();
                    while !self.at(RParen) && !self.at(Eof) {
                        let bname = self.need(Ident, "expected binding name in tuple pattern")?;
                        let bid = self.node(
                            bname.start,
                            Syntax::TupleBind {
                                mutable,
                                name: bname,
                            },
                            0,
                        )?;
                        bindings.push(bid);
                        self.lines();
                        if !self.eat(Comma) {
                            break;
                        }
                        self.lines();
                    }
                    self.need(RParen, "expected ')' after tuple pattern")?;
                    if bindings.is_empty() {
                        return self
                            .unexpected("tuple destructuring requires at least one binding");
                    }
                    self.need(Assign, "expected '=' in tuple destructuring")?;
                    self.continuation();
                    let value = self.expr(depth, 1)?;
                    Syntax::TupleDestructure {
                        mutable,
                        bindings,
                        value,
                    }
                } else if !mutable
                    && self.at(Ident)
                    && self
                        .tokens
                        .get(self.pos + 1)
                        .is_some_and(|t| t.kind == LParen)
                {
                    let variant = self.bump().span;
                    self.bump(); // '('
                    let binding = self.need(Ident, "expected binding name in let-else pattern")?;
                    self.need(RParen, "expected ')' after let-else binding")?;
                    self.need(Assign, "expected '=' in let-else statement")?;
                    self.continuation();
                    let value = self.expr(depth, 1)?;
                    self.need(Else, "expected 'else' block in let-else statement")?;
                    let else_block = self.block(depth)?;
                    Syntax::LetElse {
                        variant,
                        binding,
                        value,
                        else_block,
                    }
                } else {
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
                        mutable,
                        name,
                        ty,
                        value,
                    }
                }
            }
            Ident
                if matches!(
                    self.tokens[self.pos + 1].kind,
                    Assign | AddAssign | SubAssign | MulAssign | DivAssign
                ) =>
            {
                let name = self.bump().span;
                let op = self.bump();
                self.continuation();
                let value = self.expr(depth, 1)?;
                Syntax::Assignment { name, op, value }
            }
            Await | Ident | Match | LParen | LBracket | Integer | Float | String | FString
            | True | False => {
                let value = self.expr(depth, 1)?;
                if self.eat(Assign) {
                    if let Syntax::Index { base, index } = self.ast.nodes[value].syntax
                        && self.ast.nodes[base].syntax == Syntax::Name
                    {
                        let target = self.ast.nodes[base].span;
                        self.continuation();
                        let rhs = self.expr(depth, 1)?;
                        Syntax::IndexAssign {
                            target,
                            index,
                            value: rhs,
                        }
                    } else {
                        return self.unexpected("invalid assignment target");
                    }
                } else {
                    if !matches!(
                        self.ast.nodes[value].syntax,
                        Syntax::Call { .. }
                            | Syntax::MethodCall { .. }
                            | Syntax::Construct { .. }
                            | Syntax::Match { .. }
                            | Syntax::Propagate { .. }
                            | Syntax::Await(_)
                    ) {
                        return self
                            .unexpected("expected a call, match, await or propagation statement");
                    }
                    Syntax::UnitStatement(value)
                }
            }
            Type if self.tokens[self.pos + 1].kind == LParen => {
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
                if self.eat(Let) {
                    let first = self.need(Ident, "expected pattern in 'if let'")?;
                    let (qualifier, pattern) = if self.eat(Dot) {
                        (
                            Some(first),
                            self.need(Ident, "expected variant name after '.'")?,
                        )
                    } else {
                        (None, first)
                    };
                    let mut binding = None;
                    let mut bindings = Vec::new();
                    if self.eat(LParen) {
                        self.lines();
                        while !self.at(RParen) && !self.at(Eof) {
                            let bname = self.need(Ident, "expected binding name or '_'")?;
                            if binding.is_none() {
                                binding = Some(bname);
                            }
                            let bid = self.node(
                                bname.start,
                                Syntax::TupleBind {
                                    mutable: false,
                                    name: bname,
                                },
                                0,
                            )?;
                            bindings.push(bid);
                            self.lines();
                            if !self.eat(Comma) {
                                break;
                            }
                            self.lines();
                        }
                        self.need(RParen, "expected ')' after if-let bindings")?;
                    }
                    self.need(Assign, "expected '=' in 'if let'")?;
                    self.continuation();
                    let input = self.expr(nested, 1)?;
                    let then_block = self.block(nested)?;
                    let else_block = if self.eat(Else) {
                        if self.at(If) {
                            let elif_start = self.token().span.start;
                            let elif = self.statement(nested)?;
                            let h = self.ast.nodes[elif].height;
                            self.node(elif_start, Syntax::Block(vec![elif]), h + 1)?
                        } else {
                            self.block(nested)?
                        }
                    } else {
                        self.node(start, Syntax::Block(Vec::new()), 0)?
                    };
                    let pat_str = &self.text[pattern.start..pattern.end];
                    let (else_synth, else_binding) = if qualifier.is_some() {
                        ("_", None)
                    } else {
                        match pat_str {
                            "Some" => ("None", None),
                            "None" => ("Some", Some(pattern)),
                            "Ok" => ("Err", Some(pattern)),
                            "Err" => ("Ok", Some(pattern)),
                            _ => ("_", None),
                        }
                    };
                    let then_arm = self.node(
                        first.start,
                        Syntax::Arm {
                            qualifier,
                            pattern,
                            guard: None,
                            synthetic: None,
                            binding,
                            bindings,
                            body: then_block,
                        },
                        0,
                    )?;
                    let else_arm = self.node(
                        start,
                        Syntax::Arm {
                            qualifier: None,
                            pattern,
                            guard: None,
                            synthetic: Some(else_synth),
                            binding: else_binding,
                            bindings: Vec::new(),
                            body: else_block,
                        },
                        0,
                    )?;
                    let h = self.ast.nodes[input]
                        .height
                        .max(self.ast.nodes[then_block].height)
                        .max(self.ast.nodes[else_block].height)
                        .saturating_add(1);
                    let m = self.node(
                        start,
                        Syntax::Match {
                            input,
                            arms: vec![then_arm, else_arm],
                        },
                        h,
                    )?;
                    Syntax::UnitStatement(m)
                } else {
                    let condition = self.expr(nested, 1)?;
                    let then_block = self.block(nested)?;
                    let else_block = if self.eat(Else) {
                        if self.at(If) {
                            let elif_start = self.token().span.start;
                            let elif = self.statement(nested)?;
                            let h = self.ast.nodes[elif].height;
                            Some(self.node(elif_start, Syntax::Block(vec![elif]), h + 1)?)
                        } else {
                            Some(self.block(nested)?)
                        }
                    } else {
                        None
                    };
                    Syntax::Conditional {
                        condition,
                        then_block,
                        else_block,
                    }
                }
            }
            While => {
                let nested = self.deeper(depth)?;
                self.bump();
                let condition = self.expr(nested, 1)?;
                let body = self.block(nested)?;
                Syntax::While { condition, body }
            }
            Loop => {
                let nested = self.deeper(depth)?;
                self.bump();
                let body = self.block(nested)?;
                Syntax::Loop { body }
            }
            For => {
                let nested = self.deeper(depth)?;
                self.bump();
                let var = self.need(Ident, "expected loop variable name")?;
                self.need(In, "expected 'in' after loop variable")?;
                self.continuation();
                let first = self.expr(nested, 1)?;
                if self.eat(DotDotEq) {
                    self.continuation();
                    let range_end = self.expr(nested, 1)?;
                    let body = self.block(nested)?;
                    Syntax::For {
                        var,
                        start: first,
                        end: range_end,
                        inclusive: true,
                        body,
                    }
                } else if self.eat(DotDot) {
                    self.continuation();
                    let range_end = self.expr(nested, 1)?;
                    let body = self.block(nested)?;
                    Syntax::For {
                        var,
                        start: first,
                        end: range_end,
                        inclusive: false,
                        body,
                    }
                } else {
                    let body = self.block(nested)?;
                    Syntax::ForIn {
                        var,
                        iterable: first,
                        body,
                    }
                }
            }
            Break => {
                self.bump();
                Syntax::Break
            }
            Continue => {
                self.bump();
                Syntax::Continue
            }
            Return => {
                self.bump();
                let is_fn_decl = self.at(Fn)
                    && self
                        .tokens
                        .get(self.pos + 1)
                        .is_some_and(|t| t.kind != LParen);
                let value = if matches!(self.token().kind, Nl | RBrace | Struct | Pub | Eof)
                    || is_fn_decl
                {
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
            | Syntax::TupleDestructure { value, .. }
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
            Syntax::While { condition, body } => {
                1 + self.ast.nodes[*condition]
                    .height
                    .max(self.ast.nodes[*body].height)
            }
            Syntax::Loop { body } => 1 + self.ast.nodes[*body].height,
            Syntax::For {
                start, end, body, ..
            } => {
                1 + self.ast.nodes[*start]
                    .height
                    .max(self.ast.nodes[*end].height)
                    .max(self.ast.nodes[*body].height)
            }
            Syntax::ForIn { iterable, body, .. } => {
                1 + self.ast.nodes[*iterable]
                    .height
                    .max(self.ast.nodes[*body].height)
            }
            Syntax::IndexAssign { index, value, .. } => {
                1 + self.ast.nodes[*index]
                    .height
                    .max(self.ast.nodes[*value].height)
            }
            _ => 0,
        };
        self.node(start, kind, height)
    }

    fn looks_like_type_args(&self) -> bool {
        if !self.at(Lt) {
            return false;
        }
        let mut i = self.pos + 1;
        let mut angle = 1usize;
        let mut paren = 0usize;
        while i < self.tokens.len() && angle > 0 {
            match self.tokens[i].kind {
                Lt => angle += 1,
                Gt => {
                    angle -= 1;
                    if angle == 0 {
                        return self.tokens.get(i + 1).is_some_and(|t| t.kind == LParen);
                    }
                }
                LParen => paren += 1,
                RParen => {
                    if paren == 0 {
                        return false;
                    }
                    paren -= 1;
                }
                Ident | Type | Integer | Comma | Question => {}
                _ => return false,
            }
            i += 1;
        }
        false
    }

    fn call(&mut self, name: Span, type_args: Vec<NodeId>, depth: usize) -> Parsed<NodeId> {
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
            return self.node(
                name.start,
                Syntax::Construct {
                    name,
                    type_args,
                    fields,
                },
                height,
            );
        }
        let args = self.list(Context::CallArgs, nested)?;
        let height = args
            .iter()
            .map(|&id| self.ast.nodes[id].height)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        self.node(
            name.start,
            Syntax::Call {
                name,
                type_args,
                args,
            },
            height,
        )
    }
    fn lambda_expr(&mut self, depth: usize) -> Parsed<NodeId> {
        let start = self.token().span.start;
        let is_async = self.eat(Async);
        self.need(Fn, "expected 'fn' in anonymous function")?;
        let nested = self.deeper(depth)?;
        self.need(LParen, "expected '(' after 'fn' in anonymous function")?;
        let mut params = Vec::new();
        let mut height = 0usize;
        self.lines();
        if !self.at(RParen) {
            loop {
                let pname = self.need(Ident, "expected parameter name in anonymous function")?;
                let ty = if self.eat(Colon) {
                    let t = self.type_at(nested)?;
                    height = height.max(self.ast.nodes[t].height);
                    Some(t)
                } else {
                    None
                };
                let pid = self.node(
                    pname.start,
                    Syntax::LambdaParam { name: pname, ty },
                    height.saturating_add(1),
                )?;
                params.push(pid);
                self.lines();
                if self.eat(Comma) {
                    self.lines();
                    if self.at(RParen) {
                        break;
                    }
                    continue;
                }
                break;
            }
        }
        self.need(RParen, "expected ')' after anonymous function parameters")?;
        let result = if self.eat(Arrow) {
            let ret = self.type_at(nested)?;
            height = height.max(self.ast.nodes[ret].height);
            Some(ret)
        } else {
            None
        };
        let body = self.block(nested)?;
        height = height.max(self.ast.nodes[body].height);
        self.node(
            start,
            Syntax::Lambda {
                is_async,
                params,
                result,
                body,
            },
            height.saturating_add(1),
        )
    }
    fn if_expr(&mut self, depth: usize) -> Parsed<NodeId> {
        let start = self.bump().span.start;
        let nested = self.deeper(depth)?;
        let condition = self.expr(nested, 1)?;
        self.need(LBrace, "expected '{' after if condition")?;
        self.lines();
        let then_expr = self.expr(nested, 1)?;
        self.lines();
        self.need(RBrace, "expected '}' after if branch expression")?;
        self.need(Else, "expected 'else' in if expression")?;
        let else_expr = if self.at(If) {
            self.if_expr(nested)?
        } else {
            self.need(LBrace, "expected '{' after else")?;
            self.lines();
            let e = self.expr(nested, 1)?;
            self.lines();
            self.need(RBrace, "expected '}' after else branch expression")?;
            e
        };
        let h = self.ast.nodes[condition]
            .height
            .max(self.ast.nodes[then_expr].height)
            .max(self.ast.nodes[else_expr].height)
            .saturating_add(1);
        self.node(
            start,
            Syntax::IfExpr {
                condition,
                then_expr,
                else_expr,
            },
            h,
        )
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
            let first = self.need(Ident, "expected a variant pattern")?;
            let (qualifier, pattern) = if self.eat(Dot) {
                (
                    Some(first),
                    self.need(Ident, "expected variant name after '.'")?,
                )
            } else {
                (None, first)
            };
            let mut binding = None;
            let mut bindings = Vec::new();
            if self.eat(LParen) {
                self.lines();
                while !self.at(RParen) && !self.at(Eof) {
                    let bname = self.need(Ident, "expected a payload name or '_'")?;
                    if binding.is_none() {
                        binding = Some(bname);
                    }
                    let bid = self.node(
                        bname.start,
                        Syntax::TupleBind {
                            mutable: false,
                            name: bname,
                        },
                        0,
                    )?;
                    bindings.push(bid);
                    self.lines();
                    if !self.eat(Comma) {
                        break;
                    }
                    self.lines();
                }
                self.need(RParen, "expected ')' after payload bindings")?;
            }
            let guard = if self.eat(If) {
                let condition = self.expr(nested, 1)?;
                height = height.max(self.ast.nodes[condition].height);
                Some(condition)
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
                first.start,
                Syntax::Arm {
                    qualifier,
                    pattern,
                    synthetic: None,
                    guard,
                    binding,
                    bindings,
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

    fn parse_fstring(&mut self, span: Span, depth: usize) -> Parsed<NodeId> {
        let nested = self.deeper(depth)?;
        let raw = &self.text[span.start..span.end];
        if !raw.starts_with("f\"") || !raw.ends_with('"') || raw.len() < 3 {
            return self.node(span.start, Syntax::FString(Vec::new()), 1);
        }
        let body_start = span.start + 2;
        let body_end = span.end - 1;
        let bytes = self.text.as_bytes();
        let mut i = body_start;
        let mut literal = std::string::String::new();
        let mut parts = Vec::new();
        let mut height = 1usize;

        while i < body_end && !self.reports.stopped() {
            let b = bytes[i];
            if b == b'\\' && i + 1 < body_end {
                let esc = bytes[i + 1];
                let ch = match esc {
                    b'n' => '\n',
                    b'r' => '\r',
                    b't' => '\t',
                    b'0' => '\0',
                    b'\\' => '\\',
                    b'"' => '"',
                    _ => {
                        i += 2;
                        continue;
                    }
                };
                literal.push(ch);
                i += 2;
            } else if b == b'{' {
                if i + 1 < body_end && bytes[i + 1] == b'{' {
                    literal.push('{');
                    i += 2;
                    continue;
                }
                if !literal.is_empty() {
                    parts.push(FPart::Literal(std::mem::take(&mut literal)));
                }
                let open_pos = i;
                i += 1;
                let expr_start = i;
                let mut brace_depth = 1usize;
                let mut in_str = false;
                while i < body_end && brace_depth > 0 {
                    let c = bytes[i];
                    if in_str {
                        if c == b'\\' && i + 1 < body_end {
                            i += 2;
                            continue;
                        }
                        if c == b'"' {
                            in_str = false;
                        }
                        i += 1;
                    } else if c == b'"' {
                        in_str = true;
                        i += 1;
                    } else if c == b'{' {
                        brace_depth += 1;
                        i += 1;
                    } else if c == b'}' {
                        brace_depth -= 1;
                        if brace_depth == 0 {
                            break;
                        }
                        i += 1;
                    } else {
                        i += 1;
                    }
                }
                if brace_depth != 0 {
                    self.reports.push(Diagnostic::error(
                        "K0101",
                        Span {
                            start: open_pos,
                            end: open_pos + 1,
                        },
                        "unclosed '{' in interpolated string",
                    ));
                    break;
                }
                let expr_end = i;
                i += 1; // consume '}'
                if self.text[expr_start..expr_end].trim().is_empty() {
                    self.reports.push(Diagnostic::error(
                        "K0101",
                        Span {
                            start: open_pos,
                            end: expr_end + 1,
                        },
                        "empty interpolation expression",
                    ));
                    continue;
                }
                let mut sub_tokens = Vec::new();
                let mut sub_starts = Vec::new();
                crate::lexer::scan(
                    &self.text[..expr_end],
                    expr_start,
                    1024,
                    &mut sub_tokens,
                    &mut sub_starts,
                    self.reports,
                );
                if self.reports.stopped() {
                    break;
                }
                let mut sub = Parser {
                    text: self.text,
                    node_limit: self.node_limit,
                    tokens: &mut sub_tokens,
                    pos: 0,
                    ast: self.ast,
                    reports: self.reports,
                    events: self.events,
                    skips: self.skips,
                };
                if let Ok(expr_id) = sub.expr(nested, 1) {
                    if !sub.at(Eof) {
                        let extra = sub.token().span;
                        sub.reports.push(Diagnostic::error(
                            "K0101",
                            extra,
                            "unexpected token in interpolation expression",
                        ));
                    }
                    height = height.max(sub.ast.nodes[expr_id].height.saturating_add(1));
                    parts.push(FPart::Expr(expr_id));
                }
                self.events = sub.events;
                self.skips = sub.skips;
            } else if b == b'}' {
                if i + 1 < body_end && bytes[i + 1] == b'}' {
                    literal.push('}');
                    i += 2;
                    continue;
                }
                self.reports.push(Diagnostic::error(
                    "K0101",
                    Span {
                        start: i,
                        end: i + 1,
                    },
                    "unmatched '}' in interpolated string",
                ));
                i += 1;
            } else {
                let ch = self.text[i..body_end].chars().next().unwrap();
                literal.push(ch);
                i += ch.len_utf8();
            }
        }
        if !literal.is_empty() {
            parts.push(FPart::Literal(literal));
        }
        self.node(span.start, Syntax::FString(parts), height)
    }
    fn expr(&mut self, depth: usize, min: u8) -> Parsed<NodeId> {
        let t = self.token();
        let start = t.span.start;
        let mut left = match t.kind {
            Match => self.match_expr(depth)?,
            If => self.if_expr(depth)?,
            Async => self.lambda_expr(depth)?,
            Fn if self
                .tokens
                .get(self.pos + 1)
                .is_some_and(|t| t.kind == LParen) =>
            {
                self.lambda_expr(depth)?
            }
            Await => {
                let nested = self.deeper(depth)?;
                self.bump();
                self.continuation();
                let operand = self.expr(nested, 6)?;
                let h = self.ast.nodes[operand].height.saturating_add(1);
                self.node(start, Syntax::Await(operand), h)?
            }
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
                let open = self.bump().span;
                if self.close() {
                    self.node(start, Syntax::Unit, 1)?
                } else if self.boundary() {
                    self.missing(open, "unclosed '('");
                    self.recover(Context::Paren, self.token().span.start)?
                } else {
                    self.lines();
                    let first = match self.expr(nested, 1) {
                        Ok(id) => id,
                        Err(()) => {
                            let err = self.recover(Context::Paren, self.token().span.start)?;
                            if !self.eat(RParen) {
                                self.missing(open, "unclosed '('");
                            }
                            return Ok(err);
                        }
                    };
                    if self.close() {
                        let h = self.ast.nodes[first].height.saturating_add(1);
                        self.node(start, Syntax::Group(first), h)?
                    } else if self.eat(Comma) {
                        let mut elems = vec![first];
                        let mut h = self.ast.nodes[first].height;
                        if !self.close() {
                            loop {
                                if self.boundary() {
                                    self.missing(open, "unclosed '('");
                                    let _ =
                                        self.recover(Context::Paren, self.token().span.start)?;
                                    break;
                                }
                                self.lines();
                                let item = self.expr(nested, 1)?;
                                h = h.max(self.ast.nodes[item].height);
                                elems.push(item);
                                if self.close() {
                                    break;
                                }
                                if self.eat(Comma) {
                                    if self.close() {
                                        break;
                                    }
                                    continue;
                                }
                                self.missing(open, "unclosed '('");
                                break;
                            }
                        }
                        self.node(start, Syntax::Tuple(elems), h.saturating_add(1))?
                    } else {
                        if !self.boundary() {
                            self.reports.push(Diagnostic::error(
                                "K0101",
                                self.token().span,
                                "expected ')'",
                            ));
                        }
                        let _ = self.recover(Context::Paren, self.token().span.start)?;
                        if !self.eat(RParen) {
                            self.missing(open, "unclosed '('");
                        }
                        let h = self.ast.nodes[first].height.saturating_add(1);
                        self.node(start, Syntax::Group(first), h)?
                    }
                }
            }
            LBracket => {
                let nested = self.deeper(depth)?;
                let open = self.bump().span;
                let mut elems = Vec::new();
                let mut h = 0usize;
                self.lines();
                if !self.eat(RBracket) {
                    loop {
                        if self.boundary() {
                            self.missing(open, "unclosed '['");
                            break;
                        }
                        self.lines();
                        let item = self.expr(nested, 1)?;
                        h = h.max(self.ast.nodes[item].height);
                        elems.push(item);
                        self.lines();
                        if self.eat(RBracket) {
                            break;
                        }
                        if self.eat(Comma) {
                            self.lines();
                            if self.eat(RBracket) {
                                break;
                            }
                            continue;
                        }
                        self.missing(open, "unclosed '['");
                        break;
                    }
                }
                self.node(start, Syntax::List(elems), h.saturating_add(1))?
            }
            Type if self.tokens[self.pos + 1].kind == LParen => {
                self.bump();
                self.call(t.span, Vec::new(), depth)?
            }
            FString => {
                self.bump();
                self.parse_fstring(t.span, depth)?
            }
            Ident | Integer | Float | String | True | False => {
                self.bump();
                if t.kind == Ident && self.at(LParen) {
                    self.call(t.span, Vec::new(), depth)?
                } else if t.kind == Ident && self.looks_like_type_args() {
                    let nested = self.deeper(depth)?;
                    self.bump(); // '<'
                    let mut type_args = Vec::new();
                    self.lines();
                    while !self.at(Gt) && !self.at(Eof) {
                        type_args.push(self.type_at(nested)?);
                        self.lines();
                        if !self.eat(Comma) {
                            break;
                        }
                        self.lines();
                    }
                    self.need(Gt, "expected '>' after type arguments")?;
                    self.call(t.span, type_args, depth)?
                } else {
                    let kind = match t.kind {
                        Ident => Syntax::Name,
                        Integer => Syntax::Integer,
                        Float => Syntax::Float,
                        String => Syntax::String,
                        _ => Syntax::Boolean(t.kind == True),
                    };
                    self.node(start, kind, 0)?
                }
            }
            _ => return self.unexpected("expected an expression"),
        };
        while matches!(self.token().kind, Dot | Question | LBracket) {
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
            if self.at(LBracket) {
                let nested = self.deeper(depth)?;
                self.bump();
                self.lines();
                let index = self.expr(nested, 1)?;
                self.lines();
                self.need(RBracket, "expected ']' after index")?;
                let h = height.max(self.ast.nodes[index].height.saturating_add(1));
                left = self.node(start, Syntax::Index { base: left, index }, h)?;
                continue;
            }
            self.bump();
            if self.at(Integer) {
                let index = self.bump().span;
                left = self.node(start, Syntax::TupleProject { base: left, index }, height)?;
            } else if self.at(Float) {
                let span = self.bump().span;
                let raw = &self.text[span.start..span.end];
                if let Some(dot) = raw.find('.')
                    && raw[..dot].bytes().all(|b| b.is_ascii_digit())
                    && raw[dot + 1..].bytes().all(|b| b.is_ascii_digit())
                {
                    let first = Span {
                        start: span.start,
                        end: span.start + dot,
                    };
                    let second = Span {
                        start: span.start + dot + 1,
                        end: span.end,
                    };
                    left = self.node(
                        start,
                        Syntax::TupleProject {
                            base: left,
                            index: first,
                        },
                        height,
                    )?;
                    let h2 = self.ast.nodes[left].height.saturating_add(1);
                    left = self.node(
                        start,
                        Syntax::TupleProject {
                            base: left,
                            index: second,
                        },
                        h2,
                    )?;
                } else {
                    return self.unexpected("expected field name or tuple index after '.'");
                }
            } else {
                let field = self.need(Ident, "expected field name after '.'")?;
                if self.at(LParen) {
                    let nested = self.deeper(depth)?;
                    let args = self.list(Context::CallArgs, nested)?;
                    let h = args
                        .iter()
                        .map(|&id| self.ast.nodes[id].height)
                        .max()
                        .unwrap_or(0)
                        .max(self.ast.nodes[left].height)
                        .saturating_add(1);
                    left = self.node(
                        start,
                        Syntax::MethodCall {
                            receiver: left,
                            name: field,
                            args,
                        },
                        h,
                    )?;
                } else {
                    left = self.node(start, Syntax::Project { base: left, field }, height)?;
                }
            }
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
