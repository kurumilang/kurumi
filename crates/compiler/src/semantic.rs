use crate::{
    Ast, Diagnostic, Field, Kind, Layout, LayoutKind, NodeId, Span, Syntax, diagnostic::Reports,
};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Type {
    Int,
    Bool,
    Str,
    Unit,
    Struct(usize),
    Option(usize),
    Result(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Symbol {
    Print,
    SomeConstructor,
    NoneConstructor,
    OkConstructor,
    ErrConstructor,
    Declaration(NodeId),
}

/// Tables are indexed by AST node ID within one source snapshot.
/// Function nodes store their result type. Failed inference leaves a type absent.
#[derive(Debug, PartialEq, Eq)]
pub struct Semantics {
    pub layouts: Vec<Layout>,
    pub projections: BTreeMap<NodeId, usize>,
    pub initializers: BTreeMap<NodeId, Vec<usize>>,
    pub types: Vec<Option<Type>>,
    pub mutated_in_arm: Vec<bool>,
    pub resolutions: Vec<Option<Symbol>>,
}

// Grouping preserves these two special contexts, other operands reset them.
#[derive(Clone, Copy)]
enum Position {
    Ordinary,
    Negated,
    Arm,
}

struct Checker<'a> {
    text: &'a str,
    ast: &'a Ast,
    reports: &'a mut Reports,
    facts: Semantics,
    visible: Vec<BTreeMap<&'a str, Symbol>>,
    module: usize,
    applications: BTreeMap<(Type, Option<Type>), Type>,
    result: Type,
    in_body: bool,
    arm_depth: usize,
    diverges: Vec<bool>,
    locals: Vec<&'a str>,
}

pub(crate) fn analyze(text: &str, ast: &Ast, reports: &mut Reports) -> Semantics {
    let mut c = Checker {
        text,
        ast,
        reports,
        facts: Semantics {
            layouts: Vec::new(),
            projections: BTreeMap::new(),
            initializers: BTreeMap::new(),
            types: vec![None; ast.nodes.len()],
            mutated_in_arm: vec![false; ast.nodes.len()],
            resolutions: vec![None; ast.nodes.len()],
        },
        visible: vec![BTreeMap::from([("print", Symbol::Print)]); ast.files.len().max(1)],
        module: 0,
        applications: BTreeMap::new(),
        result: Type::Unit,
        in_body: false,
        arm_depth: 0,
        diverges: vec![false; ast.nodes.len()],
        locals: Vec::new(),
    };
    for &id in &ast.roots {
        c.module = ast.module(ast.nodes[id].span.start);
        let name = match ast.nodes[id].syntax {
            Syntax::Function { name, .. } => name,
            Syntax::Struct { name, .. } => {
                if c.facts.layouts.len() == crate::layout::MAX_LAYOUTS {
                    c.reports
                        .push(Diagnostic::limit(name, "canonical type limit exceeded"));
                    return c.facts;
                }
                c.facts.types[id] = Some(Type::Struct(c.facts.layouts.len()));
                c.facts.layouts.push(Layout {
                    kind: LayoutKind::Struct,
                    name,
                    fields: Vec::new(),
                    width: [0; 2],
                    depth: 0,
                });
                name
            }
            _ => unreachable!("checked declaration"),
        };
        c.declare(name, id, false);
        if c.reports.stopped() {
            return c.facts;
        }
    }
    c.imports();
    let mut exported = Vec::new();
    // Signatures refer to parameter nodes directly. Recursive calls never visit another body.
    for &id in &ast.roots {
        c.module = ast.module(ast.nodes[id].span.start);
        if c.reports.stopped() {
            return c.facts;
        }
        let Syntax::Function {
            name,
            params,
            result,
            ..
        } = &ast.nodes[id].syntax
        else {
            if let Syntax::Struct { fields, .. } = &ast.nodes[id].syntax {
                let Some(Type::Struct(index)) = c.facts.types[id] else {
                    unreachable!()
                };
                let mut names = std::collections::BTreeSet::new();
                for &(label, t) in fields {
                    if !names.insert(c.slice(label)) {
                        c.error("K1102", label, "duplicate field");
                    }
                    let ty = c.annotation(t);
                    if ast.public.contains(&label.start) {
                        exported.push((ty, ast.nodes[t].span));
                    }
                    c.facts.layouts[index].fields.push(Field {
                        name: label,
                        ty,
                        offset: [0; 2],
                    });
                }
            }
            continue;
        };
        let ty = result.map_or(Type::Unit, |t| c.annotation(t));
        c.facts.types[id] = Some(ty);
        let public = ast.public.contains(&name.start);
        if public && let Some(t) = result {
            exported.push((ty, ast.nodes[*t].span));
        }
        for &param in params {
            let Syntax::Parameter { ty, .. } = ast.nodes[param].syntax else {
                unreachable!("parameter list")
            };
            let t = c.annotation(ty);
            if public {
                exported.push((t, ast.nodes[ty].span));
            }
            c.facts.types[param] = Some(t);
        }
        if c.slice(*name) == "main" && c.module != ast.module(0) {
            c.error("K1008", *name, "main is only allowed in the entry module");
        } else if c.slice(*name) == "main" && (!params.is_empty() || ty != Type::Unit) {
            c.error(
                "K1008",
                *name,
                "main must take no arguments and return unit",
            );
        }
    }
    if let Err(d) = crate::layout::resolve(&mut c.facts.layouts) {
        c.reports.push(d);
        return c.facts;
    }
    let mut memo = vec![None; c.facts.layouts.len()];
    for (ty, span) in exported {
        if c.reports.stopped() {
            return c.facts;
        }
        if !c.exportable(ty, &mut memo) {
            c.error("K1109", span, "public interface exposes a private type");
        }
    }
    let end = ast.files.get(1).map_or(text.len(), |f| f.base - 1);
    let entry = ast.module(0);
    if !matches!(c.visible[entry].get("main"),Some(Symbol::Declaration(id)) if ast.module(ast.nodes[*id].span.start)==entry && matches!(ast.nodes[*id].syntax,Syntax::Function{..}))
    {
        c.error(
            "K1008",
            Span { start: end, end },
            "missing entry point 'fn main()'",
        );
    }
    for &id in &ast.roots {
        c.module = ast.module(ast.nodes[id].span.start);
        if c.reports.stopped() {
            break;
        }
        let Syntax::Function {
            name, params, body, ..
        } = &ast.nodes[id].syntax
        else {
            continue;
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
        c.in_body = true;
        c.result = result;
        if !c.block(*body) && result != Type::Unit {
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
    fn imports(&mut self) {
        let mut bound = BTreeMap::new();
        for &id in &self.ast.imports {
            if self.reports.stopped() {
                break;
            }
            let node = &self.ast.nodes[id];
            let Syntax::Import { path, item, alias } = &node.syntax else {
                unreachable!()
            };
            let module = self.ast.module(node.span.start);
            let Some(file) = self.ast.files.iter().find(|f| f.path == *path) else {
                self.error("K1107", node.span, "imported module not found");
                continue;
            };
            let Some(&Symbol::Declaration(target)) = self.visible[file.id].get(self.slice(*item))
            else {
                self.error("K1107", *item, "module does not declare this item");
                continue;
            };
            let decl = &self.ast.nodes[target];
            if self.ast.module(decl.span.start) != file.id {
                self.error("K1107", *item, "imports cannot be re-exported");
                continue;
            }
            let name = match decl.syntax {
                Syntax::Struct { name, .. } | Syntax::Function { name, .. } => name,
                _ => unreachable!("only top-level declarations"),
            };
            if !self.ast.public.contains(&name.start) {
                let mut d = Diagnostic::error("K1109", *item, "imported item is private");
                d.related = Some((name, "declared here"));
                self.reports.push(d);
                continue;
            }
            let binding = alias.unwrap_or(*item);
            let key = self.slice(binding);
            if let Some(&previous) = bound.get(&(module, target)) {
                let mut d = Diagnostic::error("K1107", node.span, "duplicate import");
                d.related = Some((previous, "first imported"));
                self.reports.push(d);
            } else if matches!(key, "Option" | "Result" | "Some" | "None" | "Ok" | "Err") {
                self.error("K1100", binding, "cannot shadow a reserved prelude name");
            } else if self.visible[module].contains_key(key) {
                self.error("K1107", binding, "import name is already in scope");
            } else {
                bound.insert((module, target), node.span);
                self.visible[module].insert(key, Symbol::Declaration(target));
                self.facts.resolutions[id] = Some(Symbol::Declaration(target));
            }
        }
    }

    // Resolved layouts are acyclic and at most 32 levels deep.
    fn exportable(&self, ty: Type, memo: &mut [Option<bool>]) -> bool {
        let Some((i, kind)) = ty.aggregate() else {
            return true;
        };
        if let Some(ok) = memo[i] {
            return ok;
        }
        let layout = &self.facts.layouts[i];
        let nominal = kind == LayoutKind::Struct;
        let ok = (!nominal || self.ast.public.contains(&layout.name.start))
            && layout
                .fields
                .iter()
                .filter(|f| !nominal || self.ast.public.contains(&f.name.start))
                .all(|f| self.exportable(f.ty, memo));
        memo[i] = Some(ok);
        ok
    }

    fn slice(&self, span: Span) -> &'a str {
        &self.text[span.start..span.end]
    }

    // One argument identifies Option, two ordered arguments identify Result.
    fn application(&mut self, first: Type, error: Option<Type>, span: Span) -> Type {
        let key = (first, error);
        if let Some(&ty) = self.applications.get(&key) {
            return ty;
        }
        let layouts = &mut self.facts.layouts;
        let i = layouts.len();
        if i == crate::layout::MAX_LAYOUTS {
            self.reports
                .push(Diagnostic::limit(span, "canonical type limit exceeded"));
            return Type::Unit;
        }
        let (kind, ty) = if error.is_some() {
            (LayoutKind::Result, Type::Result(i))
        } else {
            (LayoutKind::Option, Type::Option(i))
        };
        let fields = std::iter::once(first)
            .chain(error)
            .map(|ty| Field {
                name: span,
                ty,
                offset: [1, 0],
            })
            .collect();
        layouts.push(Layout {
            kind,
            name: span,
            fields,
            width: [0; 2],
            depth: 0,
        });
        if self.in_body
            && let Err(d) = crate::layout::finish(layouts, i)
        {
            self.reports.push(d);
        }
        self.applications.insert(key, ty);
        ty
    }

    fn annotation(&mut self, id: NodeId) -> Type {
        let node = &self.ast.nodes[id];
        let ty = match &node.syntax {
            Syntax::Nullable(inner) => {
                let ty = self.annotation(*inner);
                self.application(ty, None, node.span)
            }
            Syntax::Application { name, args }
                if self.slice(*name) == "Option" && args.len() == 1 =>
            {
                let ty = self.annotation(args[0]);
                self.application(ty, None, node.span)
            }
            Syntax::Application { name, args }
                if self.slice(*name) == "Result" && args.len() == 2 =>
            {
                let ok = self.annotation(args[0]);
                let err = self.annotation(args[1]);
                self.application(ok, Some(err), node.span)
            }
            Syntax::Application { args, .. } => {
                self.error("K1103", node.span, "expected Option<T> or Result<T, E>");
                for &arg in args {
                    if self.reports.stopped() {
                        break;
                    }
                    self.annotation(arg);
                }
                Type::Unit
            }
            _ => match self.slice(node.span) {
                "Result" => {
                    self.error("K1103", node.span, "Result requires two type arguments");
                    Type::Unit
                }
                "Option" => {
                    self.error("K1103", node.span, "Option requires one type argument");
                    Type::Unit
                }
                "int" | "i64" => Type::Int,
                "str" => Type::Str,
                "bool" => Type::Bool,
                "unit" => Type::Unit,
                name => {
                    if let Some(Symbol::Declaration(target)) = self.visible[self.module].get(name)
                        && matches!(self.ast.nodes[*target].syntax, Syntax::Struct { .. })
                        && let Some(ty) = self.facts.types[*target]
                    {
                        ty
                    } else {
                        self.error("K1003", self.ast.nodes[id].span, "unknown type");
                        return Type::Unit;
                    }
                }
            },
        };
        self.facts.types[id] = Some(ty);
        ty
    }

    fn error(&mut self, code: &'static str, span: Span, message: &'static str) {
        self.reports.push(Diagnostic::error(code, span, message));
    }

    fn type_name(&self, ty: Type) -> String {
        // Repeated Result children form a DAG. Bound rendering independently of width.
        fn write(c: &Checker<'_>, ty: Type, out: &mut String) {
            if out.len() >= 120 {
                return;
            }
            match ty {
                Type::Option(i) => {
                    write(c, c.facts.layouts[i].fields[0].ty, out);
                    out.push('?');
                }
                Type::Result(i) => {
                    let fields = &c.facts.layouts[i].fields;
                    out.push_str("Result<");
                    write(c, fields[0].ty, out);
                    out.push_str(", ");
                    write(c, fields[1].ty, out);
                    out.push('>');
                }
                Type::Int => out.push_str("int"),
                Type::Str => out.push_str("str"),
                Type::Bool => out.push_str("bool"),
                Type::Unit => out.push_str("unit"),
                Type::Struct(i) => {
                    let name = c.slice(c.facts.layouts[i].name);
                    out.push_str(if name.len() > 120 {
                        "struct (name omitted)"
                    } else {
                        name
                    });
                }
            }
        }
        let mut out = String::new();
        write(self, ty, &mut out);
        if out.len() > 120 {
            out.truncate(117);
            out.push_str("...");
        }
        out
    }

    fn require(&mut self, span: Span, expected: Type, actual: Option<Type>) {
        if let Some(actual) = actual
            && actual != expected
        {
            self.reports.push(Diagnostic::error(
                "K1001",
                span,
                format!(
                    "expected {}, found {}",
                    self.type_name(expected),
                    self.type_name(actual)
                ),
            ));
        }
    }

    fn declare(&mut self, name: Span, id: NodeId, local: bool) {
        let key = self.slice(name);
        if matches!(key, "Option" | "Result" | "Some" | "None" | "Ok" | "Err") {
            self.error("K1100", name, "cannot shadow a reserved prelude name");
            return;
        }
        let symbol = Symbol::Declaration(id);
        if let Some(&prior) = self.visible[self.module].get(key) {
            let mut d = Diagnostic::error("K1002", name, "name is already in scope");
            if let Symbol::Declaration(previous) = prior {
                let span = match self.ast.nodes[previous].syntax {
                    Syntax::Function { name, .. }
                    | Syntax::Struct { name, .. }
                    | Syntax::Parameter { name, .. }
                    | Syntax::Arm {
                        binding: Some(name),
                        ..
                    }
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
        self.visible[self.module].insert(key, symbol);
        self.facts.resolutions[id] = Some(symbol);
        if local {
            self.locals.push(key);
        }
    }

    // Shadowing is illegal, so scope exit only removes successful insertions.
    fn leave(&mut self, mark: usize) {
        for key in self.locals.drain(mark..) {
            self.visible[self.module].remove(key);
        }
    }

    fn resolve(&mut self, id: NodeId, name: Span) -> Option<Symbol> {
        let symbol = self.visible[self.module].get(self.slice(name)).copied();
        if symbol.is_none() {
            self.error("K1003", name, "undefined name");
        }
        self.facts.resolutions[id] = symbol;
        symbol
    }

    fn variable(&mut self, id: NodeId, name: Span) -> Option<NodeId> {
        if let Symbol::Declaration(target) = self.resolve(id, name)?
            && matches!(
                self.ast.nodes[target].syntax,
                Syntax::Arm { .. } | Syntax::Parameter { .. } | Syntax::Binding { .. }
            )
        {
            return Some(target);
        }
        self.error("K1004", name, "expected a variable");
        None
    }

    fn block(&mut self, id: NodeId) -> bool {
        let result = self.result;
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
                    let declared = ty.map(|t| self.annotation(t));
                    let inferred = self.expr(*value, declared, Position::Ordinary);
                    returned = self.diverges[*value];
                    if let Some(expected) = declared {
                        self.require(ast.nodes[*value].span, expected, inferred);
                    }
                    self.facts.types[stmt] = declared.or(inferred);
                    self.declare(*name, stmt, true);
                }
                Syntax::Assignment { name, op, value } => {
                    let target = self.variable(stmt, *name);
                    let rhs = self.expr(
                        *value,
                        target.and_then(|t| self.facts.types[t]),
                        Position::Ordinary,
                    );
                    returned = self.diverges[*value];
                    if let Some(target) = target {
                        if self.arm_depth > 0 {
                            self.facts.mutated_in_arm[target] = true;
                        }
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
                Syntax::UnitStatement(call) => {
                    let ty = self.expr(*call, Some(Type::Unit), Position::Ordinary);
                    returned = self.diverges[*call];
                    self.require(ast.nodes[*call].span, Type::Unit, ty);
                }
                Syntax::Conditional {
                    condition,
                    then_block,
                    else_block,
                } => {
                    let ty = self.expr(*condition, Some(Type::Bool), Position::Ordinary);
                    self.require(ast.nodes[*condition].span, Type::Bool, ty);
                    let then_returns = self.block(*then_block);
                    let else_returns = else_block.is_some_and(|e| self.block(e));
                    returned = self.diverges[*condition] || then_returns && else_returns;
                }
                Syntax::Return(value) => {
                    let ty = value.map_or(Some(Type::Unit), |v| {
                        self.expr(v, Some(result), Position::Ordinary)
                    });
                    self.require(value.map_or(node.span, |v| ast.nodes[v].span), result, ty);
                    returned = true;
                }
                _ => unreachable!("expected syntax-checked statement"),
            }
        }
        self.leave(mark);
        returned
    }

    fn field(&mut self, ty: Type, label: Span) -> Option<(usize, Type)> {
        if let Type::Struct(i) = ty
            && let Some((index, field)) = self.facts.layouts[i]
                .fields
                .iter()
                .enumerate()
                .find(|(_, f)| self.slice(f.name) == self.slice(label))
        {
            if self.ast.module(field.name.start) != self.module
                && !self.ast.public.contains(&field.name.start)
            {
                self.error("K1109", label, "field is private");
                return None;
            }
            return Some((index, field.ty));
        }
        self.error("K1102", label, "no such field on this type");
        None
    }

    fn construct(&mut self, id: NodeId, name: Span, fields: &[(Span, NodeId)]) -> Option<Type> {
        let Some(Symbol::Declaration(target)) = self.facts.resolutions[id] else {
            self.error("K1102", name, "expected a struct constructor");
            return None;
        };
        if !matches!(self.ast.nodes[target].syntax, Syntax::Struct { .. }) {
            self.error(
                "K1102",
                name,
                "only struct constructors accept labeled fields",
            );
            return None;
        }
        let ty = self.facts.types[target]?;
        let Type::Struct(i) = ty else { unreachable!() };
        if self.ast.module(name.start) != self.ast.module(self.facts.layouts[i].name.start)
            && self.facts.layouts[i]
                .fields
                .iter()
                .any(|f| !self.ast.public.contains(&f.name.start))
        {
            self.error(
                "K1109",
                name,
                "cannot construct a struct with private fields here",
            );
            for &(_, value) in fields {
                self.expr(value, None, Position::Ordinary);
            }
            return None;
        }
        let mut seen = [false; 64];
        let mut order = Vec::with_capacity(fields.len());
        for &(label, value) in fields {
            if self.reports.stopped() {
                return None;
            }

            if let Some((index, expected)) = self.field(ty, label) {
                let actual = self.expr(value, Some(expected), Position::Ordinary);
                if seen[index] {
                    self.error("K1102", label, "duplicate initializer");
                }
                seen[index] = true;
                order.push(index);
                self.require(self.ast.nodes[value].span, expected, actual);
            } else {
                self.expr(value, None, Position::Ordinary);
            }
        }
        if let Some(field) = self.facts.layouts[i]
            .fields
            .iter()
            .enumerate()
            .find(|(j, _)| !seen[*j])
        {
            let mut d = Diagnostic::error("K1102", name, "missing field initializer");
            d.related = Some((field.1.name, "field declared here"));
            self.reports.push(d);
        }
        self.facts.initializers.insert(id, order);
        Some(ty)
    }

    fn call(&mut self, id: NodeId, name: Span, args: &[NodeId]) -> Option<Type> {
        let ast = self.ast;
        let (params, result) = match self.resolve(id, name) {
            Some(
                Symbol::SomeConstructor
                | Symbol::NoneConstructor
                | Symbol::OkConstructor
                | Symbol::ErrConstructor,
            ) => {
                unreachable!("constructors are resolved before function calls")
            }
            Some(Symbol::Print) => (None, Some(Type::Unit)),
            Some(Symbol::Declaration(function)) => match &ast.nodes[function].syntax {
                Syntax::Struct { .. } => {
                    if !args.is_empty() {
                        self.error("K1102", name, "struct fields require labels");
                        return None;
                    }
                    return self.construct(id, name, &[]);
                }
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

            let expected = match params {
                Some(params) => params.get(i).and_then(|&id| self.facts.types[id]),
                None if result.is_some() && i == 0 => Some(Type::Str),
                None => None,
            };
            let ty = self.expr(arg, expected, Position::Ordinary);
            if let Some(expected) = expected {
                self.require(ast.nodes[arg].span, expected, ty);
            }
        }
        result
    }

    fn check_match(
        &mut self,
        id: NodeId,
        input: NodeId,
        arms: &[NodeId],
        position: Position,
        expected: Option<Type>,
    ) -> Option<Type> {
        let ast = self.ast;
        // Coverage and lexical scope do not depend on knowing the payload type.
        let input_type = self.expr(input, None, Position::Ordinary);
        let mut family = match input_type {
            Some(Type::Option(_)) => Some(LayoutKind::Option),
            Some(Type::Result(_)) => Some(LayoutKind::Result),
            Some(_) => {
                self.error(
                    "K1001",
                    ast.nodes[input].span,
                    "expected an Option or Result to match",
                );
                None
            }
            None => None,
        };
        let known = family.is_some();
        self.diverges[id] = self.diverges[input];
        let mut seen = [None; 2];
        let mut result = expected;
        let mut continues = false;
        for &arm in arms {
            if self.reports.stopped() {
                return None;
            }
            let Syntax::Arm {
                pattern,
                binding,
                body,
            } = ast.nodes[arm].syntax
            else {
                unreachable!("parsed arm")
            };
            let variant = match (self.slice(pattern), binding) {
                ("Some", Some(_)) => Some((LayoutKind::Option, 1)),
                ("None", None) => Some((LayoutKind::Option, 0)),
                ("Ok", Some(_)) => Some((LayoutKind::Result, 0)),
                ("Err", Some(_)) => Some((LayoutKind::Result, 1)),
                _ => None,
            };
            let tag = match variant {
                Some((kind, tag)) if *family.get_or_insert(kind) == kind => Some(tag),
                _ => {
                    self.error("K1105", pattern, "invalid pattern for this match");
                    None
                }
            };
            if let Some(tag) = tag {
                if let Some(first) = seen[tag] {
                    let mut d = Diagnostic::error("K1105", pattern, "duplicate match arm");
                    d.related = Some((first, "first matched here"));
                    self.reports.push(d);
                } else {
                    seen[tag] = Some(pattern);
                }
            }
            let mark = self.locals.len();
            if let Some(name) = binding
                && self.slice(name) != "_"
            {
                self.facts.types[arm] = match (input_type, tag) {
                    (Some(Type::Option(i)), Some(1)) => Some(self.facts.layouts[i].fields[0].ty),
                    (Some(Type::Result(i)), Some(j)) => Some(self.facts.layouts[i].fields[j].ty),
                    _ => None,
                };
                self.declare(name, arm, true);
            }
            self.arm_depth += 1;
            let (returns, actual) = if matches!(ast.nodes[body].syntax, Syntax::Block(_)) {
                (self.block(body), Some(Type::Unit))
            } else {
                let actual = self.expr(body, expected, Position::Arm);
                (self.diverges[body], actual)
            };
            self.arm_depth -= 1;
            self.leave(mark);
            if !returns {
                continues = true;
                if let Some(t) = result {
                    self.require(ast.nodes[body].span, t, actual);
                } else {
                    result = actual;
                }
            }
        }
        let span = ast.nodes[id].span;
        if seen.contains(&None) {
            self.error(
                "K1105",
                span,
                if family == Some(LayoutKind::Result) {
                    "match requires both Ok and Err"
                } else {
                    "match requires both Some and None"
                },
            );
            return None;
        }
        self.diverges[id] |= !continues;
        // The input already has a diagnostic. Do not infer a usable result
        // from an invalid match or report a second missing-context error.
        if !known {
            return None;
        }
        if !continues && expected.is_none() && !matches!(position, Position::Arm) {
            self.error("K1104", span, "returning match requires an expected type");
        }
        result
    }

    fn propagate(&mut self, input: NodeId, question: Span, expected: Option<Type>) -> Option<Type> {
        let error = match self.result {
            Type::Result(i) => Some(self.facts.layouts[i].fields[1].ty),
            _ => {
                self.error(
                    "K1106",
                    question,
                    "'?' requires a Result-returning function",
                );
                None
            }
        };
        let context = expected
            .zip(error)
            .map(|(ok, e)| self.application(ok, Some(e), question));
        let actual = self.expr(input, context, Position::Ordinary)?;
        let Type::Result(i) = actual else {
            if error.is_some() {
                self.error("K1106", question, "'?' requires a Result operand");
            }
            return None;
        };
        let fields = &self.facts.layouts[i].fields;
        let ok = fields[0].ty;
        if let Some(e) = error
            && fields[1].ty != e
        {
            self.error(
                "K1106",
                question,
                "propagated error type differs from the function error type",
            );
        }
        Some(ok)
    }

    fn result_constructor(
        &mut self,
        id: NodeId,
        name: Span,
        args: &[NodeId],
        expected: Option<Type>,
    ) -> Option<Type> {
        if args.len() != 1 {
            self.error("K1103", name, "Ok and Err require one argument");
            for &arg in args {
                self.expr(arg, None, Position::Ordinary);
            }
            return None;
        }
        let err = self.slice(name) == "Err";
        self.facts.resolutions[id] = Some(if err {
            Symbol::ErrConstructor
        } else {
            Symbol::OkConstructor
        });
        let payload = if let Some(Type::Result(i)) = expected {
            Some(self.facts.layouts[i].fields[usize::from(err)].ty)
        } else {
            self.error("K1104", name, "Ok and Err require an expected Result type");
            None
        };
        let actual = self.expr(args[0], payload, Position::Ordinary);
        if let Some(ty) = payload {
            self.require(self.ast.nodes[args[0]].span, ty, actual);
            expected
        } else {
            None
        }
    }

    fn expr(&mut self, id: NodeId, expected: Option<Type>, position: Position) -> Option<Type> {
        if self.reports.stopped() {
            return None;
        }
        let ast = self.ast;
        let node = &ast.nodes[id];
        let ty = match &node.syntax {
            Syntax::Unit => Some(Type::Unit),
            Syntax::Propagate { input, question } => self.propagate(*input, *question, expected),
            Syntax::Name if matches!(self.slice(node.span), "Ok" | "Err") => {
                self.error("K1103", node.span, "Ok and Err require one argument");
                None
            }
            Syntax::Construct { name, fields } if matches!(self.slice(*name), "Ok" | "Err") => {
                self.error("K1103", *name, "expected one positional argument");
                for &(_, arg) in fields {
                    self.expr(arg, None, Position::Ordinary);
                }
                None
            }
            Syntax::Call { name, args } if matches!(self.slice(*name), "Ok" | "Err") => {
                self.result_constructor(id, *name, args, expected)
            }
            Syntax::Construct { name, .. } if matches!(self.slice(*name), "Some" | "None") => {
                self.error("K1103", *name, "use Some(value) or None");
                None
            }
            Syntax::Construct { name, fields } => {
                self.resolve(id, *name)?;
                self.construct(id, *name, fields)
            }
            Syntax::Project { base, field } => self
                .expr(*base, None, Position::Ordinary)
                .and_then(|ty| self.field(ty, *field))
                .map(|(index, ty)| {
                    self.facts.projections.insert(id, index);
                    ty
                }),
            Syntax::Integer => {
                // Only grouping may carry the extra magnitude through a unary minus.
                let max = (i64::MAX as u64)
                    .saturating_add(u64::from(matches!(position, Position::Negated)));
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
            Syntax::Match { input, arms } => self.check_match(id, *input, arms, position, expected),
            Syntax::Name if self.slice(node.span) == "None" => {
                self.facts.resolutions[id] = Some(Symbol::NoneConstructor);
                if !matches!(expected, Some(Type::Option(_))) {
                    self.error("K1104", node.span, "None requires an expected Option type");
                    None
                } else {
                    expected
                }
            }
            Syntax::Name if self.slice(node.span) == "Some" => {
                self.error("K1103", node.span, "Some requires one argument");
                None
            }
            Syntax::Call { name, args } if matches!(self.slice(*name), "Some" | "None") => {
                if args.len() != 1 || self.slice(*name) != "Some" {
                    self.error("K1103", *name, "use Some(value) or None");
                    None
                } else {
                    self.facts.resolutions[id] = Some(Symbol::SomeConstructor);
                    let payload = if let Some(Type::Option(i)) = expected {
                        Some(self.facts.layouts[i].fields[0].ty)
                    } else {
                        None
                    };
                    self.expr(args[0], payload, Position::Ordinary)
                        .map(|t| self.application(t, None, node.span))
                }
            }
            Syntax::Name => self
                .variable(id, node.span)
                .and_then(|target| self.facts.types[target]),
            Syntax::Group(inner) => self.expr(*inner, expected, position),
            Syntax::Call { name, args } => self.call(id, *name, args),
            Syntax::Unary { op, operand } => {
                let negative = op.kind == Kind::Minus;
                let expected = if negative { Type::Int } else { Type::Bool };
                let actual = self.expr(
                    *operand,
                    Some(expected),
                    if negative {
                        Position::Negated
                    } else {
                        Position::Ordinary
                    },
                );
                self.require(ast.nodes[*operand].span, expected, actual);
                Some(expected)
            }
            Syntax::Binary { left, op, right } => {
                let context = match op.kind {
                    Kind::Or | Kind::And => Some(Type::Bool),
                    Kind::Plus | Kind::Eq | Kind::Ne => None,
                    _ => Some(Type::Int),
                };
                let lhs = self.expr(*left, context, Position::Ordinary);
                let rhs = self.expr(*right, context, Position::Ordinary);
                let (operand, result) = match op.kind {
                    Kind::Or | Kind::And => (Some(Type::Bool), Some(Type::Bool)),
                    Kind::Lt | Kind::Le | Kind::Gt | Kind::Ge => {
                        (Some(Type::Int), Some(Type::Bool))
                    }
                    Kind::Eq | Kind::Ne => {
                        if lhs.and_then(Type::aggregate).is_some()
                            || rhs.and_then(Type::aggregate).is_some()
                        {
                            self.error("K1011", op.span, "aggregate values cannot be compared");
                        } else if lhs == Some(Type::Unit) || rhs == Some(Type::Unit) {
                            self.error("K1011", op.span, "unit values cannot be compared");
                        } else if let Some(expected) = lhs {
                            self.require(ast.nodes[*right].span, expected, rhs);
                        }
                        (None, Some(Type::Bool))
                    }
                    // An unknown operand cannot select an overload.
                    Kind::Plus if lhs.is_none() || rhs.is_none() => {
                        for (child, ty) in [(*left, lhs), (*right, rhs)] {
                            if let Some(ty) = ty
                                && !matches!(ty, Type::Int | Type::Str)
                            {
                                self.error(
                                    "K1001",
                                    ast.nodes[child].span,
                                    "expected int or str for '+'",
                                );
                            }
                        }
                        (None, None)
                    }
                    Kind::Plus if lhs == Some(Type::Str) => (Some(Type::Str), Some(Type::Str)),
                    Kind::Plus | Kind::Minus | Kind::Star | Kind::Slash | Kind::Percent => {
                        (Some(Type::Int), Some(Type::Int))
                    }
                    _ => unreachable!("expected binary operator"),
                };
                if let Some(operand) = operand {
                    self.require(ast.nodes[*left].span, operand, lhs);
                    self.require(ast.nodes[*right].span, operand, rhs);
                }
                result
            }
            _ => unreachable!("expected syntax-checked expression"),
        };
        self.diverges[id] = match &node.syntax {
            Syntax::Match { .. } => self.diverges[id],
            Syntax::Group(x)
            | Syntax::Unary { operand: x, .. }
            | Syntax::Propagate { input: x, .. }
            | Syntax::Project { base: x, .. } => self.diverges[*x],
            Syntax::Call { args, .. } => args.iter().any(|&x| self.diverges[x]),
            Syntax::Construct { fields, .. } => fields.iter().any(|&(_, x)| self.diverges[x]),
            Syntax::Binary { left, right, op } => {
                self.diverges[*left]
                    || (!matches!(op.kind, Kind::Or | Kind::And) && self.diverges[*right])
            }
            _ => false,
        };
        self.facts.types[id] = ty;
        ty
    }
}
