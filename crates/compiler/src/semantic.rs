use crate::{Ast, Diagnostic, Kind, NodeId, Span, Syntax, diagnostic::Reports};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Int,
    Bool,
    Str,
    Unit,
}

impl Type {
    fn name(self) -> &'static str {
        match self {
            Self::Int => "int",
            Self::Bool => "bool",
            Self::Str => "str",
            Self::Unit => "unit",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Symbol {
    Print,
    Declaration(NodeId),
}

/// Tables are indexed by AST node ID within one source snapshot.
/// Function nodes store their result type. Failed inference leaves a type absent.
#[derive(Debug, PartialEq, Eq)]
pub struct Semantics {
    pub types: Vec<Option<Type>>,
    pub resolutions: Vec<Option<Symbol>>,
}

struct Checker<'a> {
    text: &'a str,
    ast: &'a Ast,
    reports: &'a mut Reports,
    facts: Semantics,
    visible: BTreeMap<&'a str, Symbol>,
    locals: Vec<&'a str>,
}

pub(crate) fn analyze(text: &str, ast: &Ast, reports: &mut Reports) -> Semantics {
    let mut c = Checker {
        text,
        ast,
        reports,
        facts: Semantics {
            types: vec![None; ast.nodes.len()],
            resolutions: vec![None; ast.nodes.len()],
        },
        visible: BTreeMap::from([("print", Symbol::Print)]),
        locals: Vec::new(),
    };
    // Signatures refer to parameter nodes directly. Recursive calls never visit another body.
    for &id in &ast.roots {
        let Syntax::Function {
            name,
            params,
            result,
            ..
        } = &ast.nodes[id].syntax
        else {
            unreachable!("syntax-checked function")
        };
        c.declare(*name, id, false);
        if c.reports.stopped() {
            return c.facts;
        }
        let ty = result.map_or(Type::Unit, |t| c.annotation(t));
        c.facts.types[id] = Some(ty);
        for &param in params {
            let Syntax::Parameter { ty, .. } = ast.nodes[param].syntax else {
                unreachable!("parameter list")
            };
            c.facts.types[param] = Some(c.annotation(ty));
        }
        if c.slice(*name) == "main" && (!params.is_empty() || ty != Type::Unit) {
            c.error(
                "K1008",
                *name,
                "main must take no arguments and return unit",
            );
        }
    }
    if !c.visible.contains_key("main") {
        c.error(
            "K1008",
            Span {
                start: text.len(),
                end: text.len(),
            },
            "missing entry point 'fn main()'",
        );
    }
    for &id in &ast.roots {
        if c.reports.stopped() {
            break;
        }
        let Syntax::Function {
            name, params, body, ..
        } = &ast.nodes[id].syntax
        else {
            unreachable!("syntax-checked function")
        };
        for &param in params {
            if c.reports.stopped() {
                return c.facts;
            }
            let Syntax::Parameter { name, .. } = ast.nodes[param].syntax else {
                unreachable!("parameter list")
            };
            c.declare(name, param, true);
        }
        let result = c.facts.types[id].expect("function signatures collected before bodies");
        if !c.block(*body, result) && result != Type::Unit {
            c.error(
                "K1009",
                *name,
                "function may finish without returning a value",
            );
        }
        c.leave(0);
    }
    c.facts
}

impl<'a> Checker<'a> {
    fn slice(&self, span: Span) -> &'a str {
        &self.text[span.start..span.end]
    }

    fn annotation(&mut self, id: NodeId) -> Type {
        let ty = match self.slice(self.ast.nodes[id].span) {
            "int" | "i64" => Type::Int,
            "str" => Type::Str,
            "bool" => Type::Bool,
            "unit" => Type::Unit,
            _ => unreachable!("parser accepts only core types"),
        };
        self.facts.types[id] = Some(ty);
        ty
    }

    fn error(&mut self, code: &'static str, span: Span, message: &'static str) {
        self.reports.push(Diagnostic::error(code, span, message));
    }

    fn require(&mut self, span: Span, expected: Type, actual: Option<Type>) {
        if let Some(actual) = actual
            && actual != expected
        {
            self.reports.push(Diagnostic::error(
                "K1001",
                span,
                format!("expected {}, found {}", expected.name(), actual.name()),
            ));
        }
    }

    fn declare(&mut self, name: Span, id: NodeId, local: bool) {
        let key = self.slice(name);
        let symbol = Symbol::Declaration(id);
        if let Some(&prior) = self.visible.get(key) {
            let mut d = Diagnostic::error("K1002", name, "name is already in scope");
            if let Symbol::Declaration(previous) = prior {
                let span = match self.ast.nodes[previous].syntax {
                    Syntax::Function { name, .. }
                    | Syntax::Parameter { name, .. }
                    | Syntax::Binding { name, .. } => name,
                    _ => unreachable!("only declarations enter scope"),
                };
                d.related = Some((span, "first declared"));
            } else {
                d.message = "cannot redefine the built-in function 'print'".into();
            }
            self.reports.push(d);
            return;
        }
        self.visible.insert(key, symbol);
        self.facts.resolutions[id] = Some(symbol);
        if local {
            self.locals.push(key);
        }
    }

    // Shadowing is illegal, so scope exit only removes successful insertions.
    fn leave(&mut self, mark: usize) {
        for key in self.locals.drain(mark..) {
            self.visible.remove(key);
        }
    }

    fn resolve(&mut self, id: NodeId, name: Span) -> Option<Symbol> {
        let symbol = self.visible.get(self.slice(name)).copied();
        if symbol.is_none() {
            self.error("K1003", name, "undefined name");
        }
        self.facts.resolutions[id] = symbol;
        symbol
    }

    fn variable(&mut self, id: NodeId, name: Span) -> Option<NodeId> {
        if let Symbol::Declaration(target) = self.resolve(id, name)?
            && !matches!(self.ast.nodes[target].syntax, Syntax::Function { .. })
        {
            return Some(target);
        }
        self.error("K1004", name, "expected a variable, found a function");
        None
    }

    fn block(&mut self, id: NodeId, result: Type) -> bool {
        let ast = self.ast;
        let Syntax::Block(stmts) = &ast.nodes[id].syntax else {
            unreachable!("expected block")
        };
        let mark = self.locals.len();
        let mut returned = false;
        for &stmt in stmts {
            if self.reports.stopped() {
                break;
            }
            let node = &ast.nodes[stmt];
            if returned {
                self.error("K1010", node.span, "unreachable statement");
                continue;
            }
            match &node.syntax {
                Syntax::Binding {
                    name, ty, value, ..
                } => {
                    let inferred = self.expr(*value, false);
                    let declared = ty.map(|t| self.annotation(t));
                    if let Some(expected) = declared {
                        self.require(ast.nodes[*value].span, expected, inferred);
                    }
                    self.facts.types[stmt] = declared.or(inferred);
                    self.declare(*name, stmt, true);
                }
                Syntax::Assignment { name, op, value } => {
                    let target = self.variable(stmt, *name);
                    let rhs = self.expr(*value, false);
                    if let Some(target) = target {
                        if !matches!(
                            ast.nodes[target].syntax,
                            Syntax::Binding { mutable: true, .. }
                        ) {
                            self.error("K1005", *name, "cannot assign to an immutable binding");
                        }
                        let lhs = self.facts.types[target];
                        if op.kind == Kind::AddAssign {
                            self.require(*name, Type::Int, lhs);
                            self.require(ast.nodes[*value].span, Type::Int, rhs);
                        } else if let Some(expected) = lhs {
                            self.require(ast.nodes[*value].span, expected, rhs);
                        }
                    }
                }
                Syntax::CallStatement(call) => {
                    let ty = self.expr(*call, false);
                    self.require(ast.nodes[*call].span, Type::Unit, ty);
                }
                Syntax::Conditional {
                    condition,
                    then_block,
                    else_block,
                } => {
                    let ty = self.expr(*condition, false);
                    self.require(ast.nodes[*condition].span, Type::Bool, ty);
                    let then_returns = self.block(*then_block, result);
                    let else_returns = else_block.is_some_and(|e| self.block(e, result));
                    returned = then_returns && else_returns;
                }
                Syntax::Return(value) => {
                    let ty = value.map_or(Some(Type::Unit), |v| self.expr(v, false));
                    self.require(value.map_or(node.span, |v| ast.nodes[v].span), result, ty);
                    returned = true;
                }
                _ => unreachable!("expected syntax-checked statement"),
            }
        }
        self.leave(mark);
        returned
    }

    fn call(&mut self, id: NodeId, name: Span, args: &[NodeId]) -> Option<Type> {
        let ast = self.ast;
        let (params, result) = match self.resolve(id, name) {
            Some(Symbol::Print) => (None, Some(Type::Unit)),
            Some(Symbol::Declaration(function)) => match &ast.nodes[function].syntax {
                Syntax::Function { params, .. } => {
                    (Some(params.as_slice()), self.facts.types[function])
                }
                _ => {
                    self.error("K1004", name, "expected a function, found a variable");
                    (None, None)
                }
            },
            None => (None, None),
        };
        // Only the prelude function has a result without an AST parameter list.
        if result.is_some() {
            let count = params.map_or(1, <[NodeId]>::len);
            if count != args.len() {
                let noun = if count == 1 { "argument" } else { "arguments" };
                self.reports.push(Diagnostic::error(
                    "K1006",
                    name,
                    format!("expected {count} {noun}, found {}", args.len()),
                ));
            }
        }
        for (i, &arg) in args.iter().enumerate() {
            if self.reports.stopped() {
                break;
            }
            let ty = self.expr(arg, false);
            let expected = match params {
                Some(params) => params.get(i).and_then(|&id| self.facts.types[id]),
                None if result.is_some() && i == 0 => Some(Type::Str),
                None => None,
            };
            if let Some(expected) = expected {
                self.require(ast.nodes[arg].span, expected, ty);
            }
        }
        result
    }

    fn expr(&mut self, id: NodeId, allow_min: bool) -> Option<Type> {
        if self.reports.stopped() {
            return None;
        }
        let ast = self.ast;
        let node = &ast.nodes[id];
        let ty = match &node.syntax {
            Syntax::Integer => {
                // Only grouping may carry the extra magnitude through a unary minus.
                let max = (i64::MAX as u64).saturating_add(u64::from(allow_min));
                let magnitude = self.slice(node.span).bytes().try_fold(0u64, |n, d| {
                    n.checked_mul(10)?.checked_add(u64::from(d - b'0'))
                });
                if magnitude.is_none_or(|n| n > max) {
                    self.error(
                        "K1007",
                        node.span,
                        "integer literal exceeds the signed 64-bit range",
                    );
                    None
                } else {
                    Some(Type::Int)
                }
            }
            Syntax::Boolean(_) => Some(Type::Bool),
            Syntax::String => Some(Type::Str),
            Syntax::Name => self
                .variable(id, node.span)
                .and_then(|target| self.facts.types[target]),
            Syntax::Group(inner) => self.expr(*inner, allow_min),
            Syntax::Call { name, args } => self.call(id, *name, args),
            Syntax::Unary { op, operand } => {
                let negative = op.kind == Kind::Minus;
                let expected = if negative { Type::Int } else { Type::Bool };
                let actual = self.expr(*operand, negative);
                self.require(ast.nodes[*operand].span, expected, actual);
                Some(expected)
            }
            Syntax::Binary { left, op, right } => {
                let lhs = self.expr(*left, false);
                let rhs = self.expr(*right, false);
                let (operand, result) = match op.kind {
                    Kind::Or | Kind::And => (Some(Type::Bool), Type::Bool),
                    Kind::Lt | Kind::Le | Kind::Gt | Kind::Ge => (Some(Type::Int), Type::Bool),
                    Kind::Eq | Kind::Ne => {
                        if lhs == Some(Type::Unit) || rhs == Some(Type::Unit) {
                            self.error("K1011", op.span, "unit values cannot be compared");
                        } else if let Some(expected) = lhs {
                            self.require(ast.nodes[*right].span, expected, rhs);
                        }
                        (None, Type::Bool)
                    }
                    Kind::Plus if lhs == Some(Type::Str) => (Some(Type::Str), Type::Str),
                    Kind::Plus | Kind::Minus | Kind::Star | Kind::Slash | Kind::Percent => {
                        (Some(Type::Int), Type::Int)
                    }
                    _ => unreachable!("expected binary operator"),
                };
                if let Some(operand) = operand {
                    self.require(ast.nodes[*left].span, operand, lhs);
                    self.require(ast.nodes[*right].span, operand, rhs);
                }
                Some(result)
            }
            _ => unreachable!("expected syntax-checked expression"),
        };
        self.facts.types[id] = ty;
        ty
    }
}
