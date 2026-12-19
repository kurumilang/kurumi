//! Typed, non-SSA control flow. Calls and checked operations have an implicit
//! failure exit: propagate the status without committing the destination.
use crate::{
    Analysis, Ast, CompileError, Kind, Layout, LayoutKind, NodeId, Semantics, Span, Symbol, Syntax,
    Type,
};

const MAX_BRANCH_CLEARS: usize = 65_536;
const CLEAR_LIMIT: CompileError =
    CompileError::Limit("native function exceeds 65536 branch root clears");

pub type Local = usize;
pub type BlockId = usize;

#[derive(Debug)]
pub struct Program {
    pub sources: Vec<(usize, String)>,
    pub layouts: Vec<Layout>,
    pub functions: Vec<Function>,
    pub entry: usize,
}

#[derive(Debug)]
pub struct Function {
    // Parameters occupy the first arity locals.
    pub arity: usize,
    pub result: Type,
    pub locals: Vec<Type>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Default)]
pub struct Block {
    pub instructions: Vec<Instruction>,
    pub exit: Option<Exit>,
}

#[derive(Debug, Clone, Copy)]
pub enum Exit {
    Jump(BlockId),
    Branch(Local, BlockId, BlockId),
    Return(Option<Local>),
}

#[derive(Debug)]
pub struct Instruction {
    pub dest: Local,
    pub op: Op,
    pub span: Span,
}

#[derive(Debug)]
pub enum Op {
    Unit,
    Construct(Vec<Local>),
    Option(Option<Local>),
    Result { error: bool, payload: Local },
    Tag(Local),
    ResultPayload { source: Local, error: bool },
    Propagate(Local),
    Payload(Local),
    // Last use of an earlier operand on an arm that returns from the function.
    EndBorrow,
    Project(Local, usize),
    // Keep the old aggregate live until this non-collecting commit.
    Replace(Local),
    Int(i64),
    Bool(bool),
    Str(String),
    Copy(Local),
    Unary(Kind, Local),
    Binary(Kind, Local, Local),
    Call(usize, Vec<Local>),
    Print(Local),
}

pub fn lower(analysis: &Analysis<'_>) -> Result<Program, CompileError> {
    let program = build(analysis)?;
    program.validate()?;
    Ok(program)
}

fn build(analysis: &Analysis<'_>) -> Result<Program, CompileError> {
    let invalid = |e: &str| CompileError::Internal(format!("MIR lowering failed: {e}"));
    if !analysis.diagnostics.is_empty() {
        return Err(invalid("cannot lower invalid input"));
    }
    let facts = analysis
        .semantics
        .as_ref()
        .ok_or_else(|| invalid("missing semantic analysis"))?;
    let text = analysis.text.ok_or_else(|| invalid("missing source"))?;
    let ast = &analysis.ast;
    let mut indices = vec![None; ast.nodes.len()];
    let declarations = ast
        .roots
        .iter()
        .copied()
        .filter(|&id| matches!(ast.nodes[id].syntax, Syntax::Function { .. }));
    for (i, id) in declarations.clone().enumerate() {
        indices[id] = Some(i);
    }
    let mut entry = None;
    let mut functions = Vec::with_capacity(ast.roots.len());
    for (index, id) in declarations.enumerate() {
        let Syntax::Function {
            name, params, body, ..
        } = &ast.nodes[id].syntax
        else {
            return Err(invalid("expected function"));
        };
        if &text[name.start..name.end] == "main" {
            entry = Some(index);
        }
        let result = facts.types[id].ok_or_else(|| invalid("missing function type"))?;
        let mut b = Builder {
            text,
            ast,
            facts,
            indices: &mut indices,
            pending: Vec::new(),
            cleanup_words: 0,
            current: 0,
            function: Function {
                arity: params.len(),
                result,
                locals: Vec::new(),
                blocks: vec![Block::default()],
            },
        };
        for &param in params {
            let slot = b.local(b.ty(param).map_err(invalid)?);
            b.indices[param] = Some(slot);
        }
        // The first non-parameter local in a Result function is its return
        // storage. Only mutually exclusive return edges write this range.
        if matches!(result, Type::Result(_)) {
            b.local(result);
        }
        let fallthrough = b.statements(*body);
        if b.cleanup_words > MAX_BRANCH_CLEARS {
            return Err(CLEAR_LIMIT);
        }
        if fallthrough.map_err(invalid)? {
            b.end(Exit::Return(None));
        }
        functions.push(b.function);
    }
    Ok(Program {
        sources: ast
            .files
            .iter()
            .map(|f| (f.base, crate::escape(&f.path)))
            .collect(),
        layouts: facts.layouts.clone(),
        functions,
        entry: entry.ok_or_else(|| invalid("missing main"))?,
    })
}

struct Builder<'a> {
    text: &'a str,
    ast: &'a Ast,
    facts: &'a Semantics,
    // Declarations have unique IDs throughout a checked file.
    indices: &'a mut [Option<usize>],
    pending: Vec<Local>,
    cleanup_words: usize,
    current: BlockId,
    function: Function,
}

impl Builder<'_> {
    fn ty(&self, id: NodeId) -> Result<Type, &'static str> {
        self.facts.types[id].ok_or("missing expression type")
    }
    fn resolve(&self, id: NodeId) -> Result<usize, &'static str> {
        let Some(Symbol::Declaration(decl)) = self.facts.resolutions[id] else {
            return Err("unresolved declaration");
        };
        self.indices[decl].ok_or("missing declaration index")
    }
    fn local(&mut self, ty: Type) -> Local {
        let slot = self.function.locals.len();
        self.function.locals.push(ty);
        slot
    }
    fn emit(&mut self, dest: Local, op: Op, span: Span) {
        self.function.blocks[self.current]
            .instructions
            .push(Instruction { dest, op, span });
    }
    fn new_block(&mut self) -> BlockId {
        let id = self.function.blocks.len();
        self.function.blocks.push(Block::default());
        id
    }
    fn end(&mut self, exit: Exit) {
        self.function.blocks[self.current].exit = Some(exit);
    }

    // Returns whether control can fall through the end of the block.
    fn statements(&mut self, id: NodeId) -> Result<bool, &'static str> {
        let ast = self.ast;
        let Syntax::Block(stmts) = &ast.nodes[id].syntax else {
            return Err("expected block");
        };
        for &s in stmts {
            let node = &ast.nodes[s];
            match &node.syntax {
                Syntax::Binding { value, .. } => {
                    let Some(src) = self.expr(*value)? else {
                        return Ok(false);
                    };
                    let slot = self.local(self.ty(s)?);
                    self.emit(slot, Op::Copy(src), node.span);
                    self.indices[s] = Some(slot);
                }
                Syntax::Assignment { op, value, .. } => {
                    let dest = self.resolve(s)?;
                    let lhs = if op.kind == Kind::AddAssign {
                        self.snapshot(s, dest)
                    } else {
                        dest
                    };
                    let mark = self.pending.len();
                    if self.function.locals[dest].aggregate().is_some() {
                        self.retain(dest);
                    }
                    let rhs = self.expr(*value)?;
                    self.pending.truncate(mark);
                    let Some(rhs) = rhs else {
                        return Ok(false);
                    };
                    let operation = if self.function.locals[dest].aggregate().is_some() {
                        if dest == rhs {
                            continue;
                        }
                        Op::Replace(rhs)
                    } else if op.kind == Kind::Assign {
                        Op::Copy(rhs)
                    } else {
                        Op::Binary(Kind::Plus, lhs, rhs)
                    };
                    self.emit(dest, operation, op.span);
                }
                Syntax::UnitStatement(call) => {
                    if self.expr(*call)?.is_none() {
                        return Ok(false);
                    }
                }
                Syntax::Return(value) => {
                    let result = if let Some(v) = value {
                        let Some(x) = self.expr(*v)? else {
                            return Ok(false);
                        };
                        Some(x)
                    } else {
                        None
                    };
                    let staged = if let Some(src) = result
                        && matches!(self.function.result, Type::Result(_))
                    {
                        let out = self.function.arity;
                        self.emit(out, Op::Copy(src), node.span);
                        Some(out)
                    } else {
                        result
                    };
                    self.finish_return(staged, node.span)?;
                    return Ok(false);
                }
                Syntax::Conditional {
                    condition,
                    then_block,
                    else_block,
                } => {
                    let Some(test) = self.expr(*condition)? else {
                        return Ok(false);
                    };
                    let yes = self.new_block();
                    let no = self.new_block();
                    self.end(Exit::Branch(test, yes, no));
                    self.current = yes;
                    let left = self.statements(*then_block)?.then_some(self.current);
                    self.current = no;
                    let right = match else_block {
                        Some(block) => self.statements(*block)?,
                        None => true,
                    };
                    if left.is_none() && !right {
                        return Ok(false);
                    }
                    if let Some(tail) = left {
                        let join = self.new_block();
                        self.function.blocks[tail].exit = Some(Exit::Jump(join));
                        if right {
                            self.end(Exit::Jump(join));
                        }
                        self.current = join;
                    }
                }
                _ => return Err("invalid statement"),
            }
        }
        Ok(true)
    }

    fn finish_return(&mut self, result: Option<Local>, span: Span) -> Result<(), &'static str> {
        for i in (0..self.pending.len()).rev() {
            let x = self.pending[i];
            self.cleanup_words += self.function.locals[x].width(&self.facts.layouts)[1];
            if self.cleanup_words > MAX_BRANCH_CLEARS {
                return Err("cleanup budget exhausted");
            }
            self.emit(x, Op::EndBorrow, span);
        }
        self.end(Exit::Return(result));
        Ok(())
    }

    fn split_tag(&mut self, src: Local, span: Span) -> (BlockId, BlockId) {
        let tag = self.local(Type::Bool);
        self.emit(tag, Op::Tag(src), span);
        let one = self.new_block();
        let zero = self.new_block();
        self.end(Exit::Branch(tag, one, zero));
        (one, zero)
    }

    fn snapshot(&mut self, id: NodeId, x: Local) -> Local {
        // A later sibling can now assign to an earlier operand inside an arm block.
        if let Some(Symbol::Declaration(target)) = self.facts.resolutions[id]
            && self.facts.mutated_in_arm[target]
        {
            let copy = self.local(self.function.locals[x]);
            self.emit(copy, Op::Copy(x), self.ast.nodes[id].span);
            copy
        } else {
            x
        }
    }

    fn match_expr(
        &mut self,
        id: NodeId,
        input: NodeId,
        arms: &[NodeId],
    ) -> Result<Option<Local>, &'static str> {
        let Some(src) = self.expr(input)? else {
            return Ok(None);
        };
        let span = self.ast.nodes[id].span;
        let (yes, no) = self.split_tag(src, span);
        let is_result = matches!(self.function.locals[src], Type::Result(_));
        let mut result = None;
        let mut tails = [None; 2];
        for (&arm, tail) in arms.iter().zip(&mut tails) {
            let Syntax::Arm { pattern, body, .. } = self.ast.nodes[arm].syntax else {
                return Err("invalid arm");
            };
            let one = matches!(&self.text[pattern.start..pattern.end], "Some" | "Err");
            self.current = if one { yes } else { no };
            if let Some(ty) = self.facts.types[arm] {
                let value = self.local(ty);
                let op = if is_result {
                    Op::ResultPayload {
                        source: src,
                        error: one,
                    }
                } else {
                    Op::Payload(src)
                };
                self.emit(value, op, self.ast.nodes[arm].span);
                self.indices[arm] = Some(value);
            }
            let op = if matches!(self.ast.nodes[body].syntax, Syntax::Block(_)) {
                if !self.statements(body)? {
                    continue;
                }
                Op::Unit
            } else {
                let Some(value) = self.expr(body)? else {
                    continue;
                };
                Op::Copy(value)
            };
            let ty = self.ty(id)?;
            let dest = *result.get_or_insert_with(|| self.local(ty));
            self.emit(dest, op, span);
            *tail = Some(self.current);
        }
        if result.is_some() {
            let join = self.new_block();
            for tail in tails.into_iter().flatten() {
                self.function.blocks[tail].exit = Some(Exit::Jump(join));
            }
            self.current = join;
        }
        Ok(result)
    }

    fn retain(&mut self, x: Local) {
        if self.function.locals[x].width(&self.facts.layouts)[1] != 0 {
            self.pending.push(x);
        }
    }

    // None means that all paths already returned. Do not allocate a dummy local.
    fn expr(&mut self, id: NodeId) -> Result<Option<Local>, &'static str> {
        let mark = self.pending.len();
        macro_rules! operand {
            ($child:expr) => {
                match self.expr($child)? {
                    Some(value) => value,
                    None => {
                        self.pending.truncate(mark);
                        return Ok(None);
                    }
                }
            };
        }
        let node = &self.ast.nodes[id];
        let mut span = node.span;
        let op = match &node.syntax {
            Syntax::Propagate { input, question } => {
                let src = operand!(*input);
                let (err, ok) = self.split_tag(src, *question);
                self.current = err;
                let out = self.function.arity;
                self.emit(out, Op::Propagate(src), *question);
                self.finish_return(Some(out), *question)?;
                self.current = ok;
                span = *question;
                Op::ResultPayload {
                    source: src,
                    error: false,
                }
            }
            Syntax::Call { args, .. }
                if matches!(
                    self.facts.resolutions[id],
                    Some(Symbol::OkConstructor | Symbol::ErrConstructor)
                ) =>
            {
                Op::Result {
                    error: self.facts.resolutions[id] == Some(Symbol::ErrConstructor),
                    payload: operand!(args[0]),
                }
            }
            Syntax::Match { input, arms } => return self.match_expr(id, *input, arms),
            Syntax::Name if self.facts.resolutions[id] == Some(Symbol::NoneConstructor) => {
                Op::Option(None)
            }
            Syntax::Call { args, .. }
                if self.facts.resolutions[id] == Some(Symbol::SomeConstructor) =>
            {
                Op::Option(Some(operand!(args[0])))
            }
            Syntax::Name => return Ok(Some(self.snapshot(id, self.resolve(id)?))),
            Syntax::Group(inner) => return self.expr(*inner),
            Syntax::Unit => Op::Unit,
            Syntax::Project { base, .. } => {
                Op::Project(operand!(*base), self.facts.projections[&id])
            }
            Syntax::Construct { fields, .. } => {
                let mut values = vec![0; fields.len()];
                for ((_, value), &index) in fields.iter().zip(&self.facts.initializers[&id]) {
                    values[index] = operand!(*value);
                    self.retain(values[index]);
                }
                Op::Construct(values)
            }
            Syntax::Call { .. } if self.facts.initializers.contains_key(&id) => {
                Op::Construct(Vec::new())
            }
            Syntax::Integer => Op::Int(
                self.text[span.start..span.end]
                    .parse()
                    .map_err(|_| "unrepresentable integer")?,
            ),
            Syntax::Boolean(v) => Op::Bool(*v),
            Syntax::String => {
                let mut chars = self.text[span.start + 1..span.end - 1].chars();
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    s.push(if c == '\\' {
                        match chars.next() {
                            Some('n') => '\n',
                            Some('r') => '\r',
                            Some('t') => '\t',
                            Some('0') => '\0',
                            Some(c @ ('\\' | '"')) => c,
                            _ => return Err("invalid escape"),
                        }
                    } else {
                        c
                    });
                }
                Op::Str(s)
            }
            Syntax::Call { args, .. } => {
                let mut values = Vec::with_capacity(args.len());
                for &arg in args {
                    let value = operand!(arg);
                    self.retain(value);
                    values.push(value);
                }
                if self.facts.resolutions[id] == Some(Symbol::Print) {
                    Op::Print(values[0])
                } else {
                    Op::Call(self.resolve(id)?, values)
                }
            }
            Syntax::Unary { op, operand } => {
                span = op.span;
                let mut base = *operand;
                while let Syntax::Group(inner) = self.ast.nodes[base].syntax {
                    base = inner;
                }
                let literal = &self.ast.nodes[base];
                // The magnitude of MIN cannot be materialized as a positive i64.
                if op.kind == Kind::Minus
                    && literal.syntax == Syntax::Integer
                    && self.text[literal.span.start..literal.span.end].trim_start_matches('0')
                        == "9223372036854775808"
                {
                    Op::Int(i64::MIN)
                } else {
                    Op::Unary(op.kind, operand!(*operand))
                }
            }
            Syntax::Binary { op, left, right } => {
                span = op.span;
                let a = operand!(*left);
                if matches!(op.kind, Kind::And | Kind::Or) {
                    let dest = self.local(Type::Bool);
                    self.emit(dest, Op::Copy(a), span);
                    let branch = self.current;
                    let eval = self.new_block();
                    self.current = eval;
                    let rhs = self.expr(*right)?;
                    let join = self.new_block();
                    if let Some(b) = rhs {
                        self.emit(dest, Op::Copy(b), span);
                        self.end(Exit::Jump(join));
                    }
                    self.function.blocks[branch].exit = Some(if op.kind == Kind::And {
                        Exit::Branch(a, eval, join)
                    } else {
                        Exit::Branch(a, join, eval)
                    });
                    self.current = join;
                    return Ok(Some(dest));
                }
                self.retain(a);
                Op::Binary(op.kind, a, operand!(*right))
            }
            _ => return Err("invalid expression"),
        };
        self.pending.truncate(mark);
        let dest = self.local(self.ty(id)?);
        self.emit(dest, op, span);
        Ok(Some(dest))
    }
}

impl Program {
    pub fn validate(&self) -> Result<(), CompileError> {
        let invalid =
            |reason: &str| CompileError::Internal(format!("MIR validation failed: {reason}"));
        if self.sources.first().is_some_and(|f| f.0 != 0)
            || self.sources.windows(2).any(|w| w[0].0 >= w[1].0)
            || self.sources.iter().any(|(_, path)| path.contains('\0'))
        {
            return Err(invalid("invalid source intervals"));
        }
        let main = self
            .functions
            .get(self.entry)
            .ok_or_else(|| invalid("invalid entry"))?;
        if main.arity != 0 || main.result != Type::Unit {
            return Err(invalid("invalid entry signature"));
        }
        if self.layouts.len() > crate::layout::MAX_LAYOUTS {
            return Err(CompileError::Limit("canonical type limit exceeded"));
        }
        let mut applications = std::collections::BTreeSet::new();
        for layout in &self.layouts {
            let tagged = layout.kind != LayoutKind::Struct;
            if tagged {
                let args = match (layout.kind, layout.fields.as_slice()) {
                    (LayoutKind::Option, [t]) => (t.ty, None),
                    (LayoutKind::Result, [t, e]) => (t.ty, Some(e.ty)),
                    _ => return Err(invalid("invalid variant payload count")),
                };
                if !applications.insert(args) {
                    return Err(invalid("duplicate variant layout"));
                }
            }
            let mut width = [usize::from(tagged), 0];
            let mut depth = 1;
            if layout.fields.len() > 64 || layout.depth > 32 {
                return Err(invalid("invalid layout size"));
            }
            for field in &layout.fields {
                if field.offset != if tagged { [1, 0] } else { width } {
                    return Err(invalid("invalid field offset"));
                }
                if let Some((i, kind)) = field.ty.aggregate() {
                    let child = self
                        .layouts
                        .get(i)
                        .ok_or_else(|| invalid("unknown field type"))?;
                    if child.kind != kind || child.depth >= layout.depth {
                        return Err(invalid("invalid layout dependency"));
                    }
                    depth = depth.max(child.depth + 1);
                }
                for (part, (n, w)) in width
                    .iter_mut()
                    .zip(field.ty.width(&self.layouts))
                    .enumerate()
                {
                    if w > 256 {
                        return Err(invalid("invalid field width"));
                    }
                    if tagged {
                        *n = (*n).max(w + usize::from(part == 0));
                    } else {
                        *n += w;
                    }
                }
            }
            if depth != layout.depth || width != layout.width || width[0] + width[1] > 256 {
                return Err(invalid("invalid aggregate layout"));
            }
        }
        for f in &self.functions {
            if f.arity > f.locals.len() || f.blocks.is_empty() {
                return Err(invalid("malformed function"));
            }
            if f.locals.len() > 16384 || f.blocks.len() > 4096 || f.arity > 256 {
                return Err(CompileError::Limit(
                    "native function exceeds 16384 locals, 4096 blocks or 256 parameters",
                ));
            }
            let mut words = 0;
            let mut args = 0;
            for (i, &ty) in f.locals.iter().enumerate() {
                if let Some((id, kind)) = ty.aggregate()
                    && self.layouts.get(id).is_none_or(|l| l.kind != kind)
                {
                    return Err(invalid("unknown local type"));
                }
                let [s, m] = ty.width(&self.layouts);
                words += s + m;
                if i < f.arity {
                    args += match ty {
                        Type::Unit => 0,
                        Type::Struct(_) | Type::Option(_) | Type::Result(_) => 2,
                        _ => 1,
                    };
                }
            }
            if words > 16384 {
                return Err(CompileError::Limit(
                    "native frame exceeds 16384 value words",
                ));
            }
            if args > 256 {
                return Err(CompileError::Limit(
                    "K1110: native signature exceeds 256 explicit argument words",
                ));
            }
            f.validate(&self.functions, &self.layouts)
                .map_err(invalid)?;
        }
        Ok(())
    }
}

impl Function {
    fn validate(&self, functions: &[Function], layouts: &[Layout]) -> Result<(), &'static str> {
        // The core has no loops. Forward edges make block order topological.
        let mut incoming = vec![None; self.blocks.len()];
        let mut entry = vec![false; self.locals.len()];
        entry[..self.arity].fill(true);
        incoming[0] = Some(entry);
        let scratch = matches!(self.result, Type::Result(_)).then_some(self.arity);
        if let Some(x) = scratch
            && self.locals.get(x) != Some(&self.result)
        {
            return Err("missing Result return storage");
        }
        // Only a unique edge from the matching tag test permits extraction.
        let mut guards = vec![None; self.blocks.len()];
        for (i, block) in self.blocks.iter().enumerate() {
            let mut init = incoming[i].take().ok_or("unreachable block")?;
            let read = |n: Local, assigned: &[bool]| {
                if assigned.get(n) == Some(&true) {
                    Ok(self.locals[n])
                } else {
                    Err("invalid or uninitialized local")
                }
            };
            let mut staged = false;
            for (position, inst) in block.instructions.iter().enumerate() {
                if staged && !matches!(inst.op, Op::EndBorrow) {
                    return Err("operation after staging Result");
                }
                if Some(inst.dest) == scratch {
                    if !matches!(inst.op, Op::Copy(_) | Op::Propagate(_)) {
                        return Err("invalid return storage write");
                    }
                    staged = true;
                }
                let ty = |n| read(n, &init);
                let result = match &inst.op {
                    Op::EndBorrow => ty(inst.dest)?,
                    Op::Unit => Type::Unit,
                    Op::Option(payload) => {
                        let Some(&Type::Option(i)) = self.locals.get(inst.dest) else {
                            return Err("invalid Option destination");
                        };
                        if let Some(x) = payload
                            && ty(*x)? != layouts[i].fields[0].ty
                        {
                            return Err("invalid Some payload");
                        }
                        Type::Option(i)
                    }
                    Op::Result { error, payload } => {
                        let Some(&Type::Result(j)) = self.locals.get(inst.dest) else {
                            return Err("invalid Result destination");
                        };
                        if ty(*payload)? != layouts[j].fields[usize::from(*error)].ty {
                            return Err("invalid Result payload");
                        }
                        Type::Result(j)
                    }
                    Op::Tag(x) if matches!(ty(*x)?, Type::Option(_) | Type::Result(_)) => {
                        Type::Bool
                    }
                    Op::ResultPayload { source, error }
                        if position == 0 && guards[i] == Some((*source, *error)) =>
                    {
                        let Type::Result(j) = ty(*source)? else {
                            return Err("invalid Result projection");
                        };
                        layouts[j].fields[usize::from(*error)].ty
                    }
                    Op::Propagate(x)
                        if position == 0
                            && guards[i] == Some((*x, true))
                            && scratch == Some(inst.dest) =>
                    {
                        let (Type::Result(j), Type::Result(k)) = (ty(*x)?, self.result) else {
                            return Err("invalid propagation");
                        };
                        if layouts[j].fields[1].ty != layouts[k].fields[1].ty {
                            return Err("incompatible propagation error type");
                        }
                        self.result
                    }
                    Op::Payload(x) if position == 0 && guards[i] == Some((*x, true)) => {
                        let Type::Option(j) = ty(*x)? else {
                            return Err("invalid Option projection");
                        };
                        layouts[j].fields[0].ty
                    }
                    Op::Construct(values) => {
                        let Some(&Type::Struct(i)) = self.locals.get(inst.dest) else {
                            return Err("invalid construction");
                        };
                        let fields = &layouts[i].fields;
                        if fields.len() != values.len() {
                            return Err("invalid field count");
                        }
                        for (&x, field) in values.iter().zip(fields) {
                            if ty(x)? != field.ty || x == inst.dest {
                                return Err("invalid field source");
                            }
                        }
                        Type::Struct(i)
                    }
                    Op::Project(x, j) => {
                        let Type::Struct(i) = ty(*x)? else {
                            return Err("invalid projection base");
                        };
                        layouts[i].fields.get(*j).ok_or("invalid projection")?.ty
                    }
                    Op::Replace(x) => {
                        if *x == inst.dest || ty(inst.dest)?.aggregate().is_none() {
                            return Err("invalid replacement");
                        }
                        ty(*x)?
                    }
                    Op::Int(_) => Type::Int,
                    Op::Str(_) => Type::Str,
                    Op::Bool(_) => Type::Bool,
                    Op::Copy(x) => ty(*x)?,
                    Op::Print(x) if ty(*x)? == Type::Str => Type::Unit,
                    Op::Unary(Kind::Minus, x) if ty(*x)? == Type::Int => Type::Int,
                    Op::Unary(Kind::Bang, x) if ty(*x)? == Type::Bool => Type::Bool,
                    Op::Binary(op, a, b) if ty(*a)? == ty(*b)? => match (op, ty(*a)?) {
                        (Kind::Plus, Type::Str) => Type::Str,
                        (Kind::Eq | Kind::Ne, Type::Int | Type::Str | Type::Bool) => Type::Bool,
                        (Kind::Lt | Kind::Le | Kind::Gt | Kind::Ge, Type::Int) => Type::Bool,
                        (
                            Kind::Plus | Kind::Minus | Kind::Star | Kind::Slash | Kind::Percent,
                            Type::Int,
                        ) => Type::Int,
                        _ => return Err("invalid binary operator"),
                    },
                    Op::Call(target, args) => {
                        let callee = functions.get(*target).ok_or("invalid call target")?;
                        if callee.arity != args.len() || callee.arity > callee.locals.len() {
                            return Err("invalid call arity");
                        }
                        for (&arg, &expected) in args.iter().zip(&callee.locals) {
                            if ty(arg)? != expected {
                                return Err("invalid argument type");
                            }
                        }
                        callee.result
                    }
                    _ => return Err("invalid operand type"),
                };
                if result.aggregate().is_some()
                    && !matches!(inst.op, Op::Replace(_) | Op::EndBorrow)
                {
                    let mut alias = false;
                    inst.inputs(|x| alias |= x == inst.dest);
                    if alias {
                        return Err("aggregate result aliases input");
                    }
                }
                if self.locals.get(inst.dest) != Some(&result) {
                    return Err("invalid destination");
                }
                init[inst.dest] = true;
            }
            if staged && !matches!(block.exit,Some(Exit::Return(x)) if x==scratch) {
                return Err("staged Result must return immediately");
            }
            let mut merge =
                |target: usize, guard: Option<(Local, bool)>| -> Result<(), &'static str> {
                    if target <= i || target >= incoming.len() {
                        return Err("invalid control flow edge");
                    }
                    if let Some(existing) = &mut incoming[target] {
                        guards[target] = None;
                        for (a, b) in existing.iter_mut().zip(&init) {
                            *a &= *b;
                        }
                    } else {
                        guards[target] = guard;
                        incoming[target] = Some(init.clone());
                    }
                    Ok(())
                };
            match block.exit.ok_or("missing terminator")? {
                Exit::Return(value) => {
                    if scratch.is_some() && !staged {
                        return Err("unstaged Result return");
                    }
                    if value.map_or(Ok(Type::Unit), |v| read(v, &init))? != self.result {
                        return Err("invalid return type");
                    }
                }
                Exit::Jump(to) => merge(to, None)?,
                Exit::Branch(test, yes, no) => {
                    if read(test, &init)? != Type::Bool {
                        return Err("invalid branch condition");
                    }
                    let guard = match block.instructions.last() {
                        Some(Instruction {
                            dest,
                            op: Op::Tag(x),
                            ..
                        }) if *dest == test => Some(*x),
                        _ => None,
                    };
                    merge(yes, guard.map(|x| (x, true)))?;
                    merge(no, guard.map(|x| (x, false)))?;
                }
            }
        }
        Ok(())
    }
}

/// Managed words live directly in registered slots. Clear a slot at its last
/// use, or on entry to a successor that does not need the value.
#[derive(Default)]
pub struct RootPlan {
    pub entry: Vec<Local>,
    pub after: Vec<Vec<Local>>,
}

impl Instruction {
    fn inputs(&self, mut visit: impl FnMut(Local)) {
        match &self.op {
            Op::Unit | Op::Int(_) | Op::Bool(_) | Op::Str(_) => {}
            Op::EndBorrow => visit(self.dest),
            Op::Result { payload: x, .. }
            | Op::ResultPayload { source: x, .. }
            | Op::Propagate(x) => visit(*x),
            Op::Option(None) => {}
            Op::Option(Some(x)) | Op::Tag(x) | Op::Payload(x) | Op::Project(x, _) => visit(*x),
            Op::Replace(x) => {
                visit(*x);
                visit(self.dest);
            }
            Op::Construct(values) => values.iter().copied().for_each(visit),
            Op::Copy(x) | Op::Print(x) | Op::Unary(_, x) => visit(*x),
            Op::Binary(_, x, y) => {
                visit(*x);
                visit(*y);
            }
            Op::Call(_, args) => args.iter().copied().for_each(visit),
        }
    }

    pub fn may_collect(&self, f: &Function) -> bool {
        match self.op {
            Op::Call(..) | Op::Str(_) => true,
            Op::Binary(Kind::Plus, ..) => f.locals[self.dest] == Type::Str,
            // Equality and print are synchronous leaves without heap access.
            Op::Unit
            | Op::EndBorrow
            | Op::Result { .. }
            | Op::ResultPayload { .. }
            | Op::Propagate(_)
            | Op::Option(_)
            | Op::Tag(_)
            | Op::Payload(_)
            | Op::Construct(_)
            | Op::Replace(_)
            | Op::Project(..)
            | Op::Int(_)
            | Op::Bool(_)
            | Op::Copy(_)
            | Op::Print(_)
            | Op::Unary(..)
            | Op::Binary(..) => false,
        }
    }
}

impl Function {
    /// Requires validated forward-only MIR. Failure edges only pop the frame.
    pub fn root_plan(&self, layouts: &[Layout]) -> Result<Vec<RootPlan>, CompileError> {
        let managed = |x: Local| self.locals[x].width(layouts)[1] != 0;
        let mut plans: Vec<_> = self.blocks.iter().map(|_| RootPlan::default()).collect();
        let mut incoming = vec![Vec::new(); self.blocks.len()];
        let mut clears = 0;
        for (i, block) in self.blocks.iter().enumerate().rev() {
            let mut live = vec![false; self.locals.len()];
            match block.exit {
                Some(Exit::Return(value)) => {
                    if let Some(x) = value {
                        live[x] = managed(x);
                    }
                }
                Some(Exit::Jump(to)) => live.clone_from(&incoming[to]),
                Some(Exit::Branch(_, yes, no)) => {
                    for (x, bit) in live.iter_mut().enumerate() {
                        let (a, b) = (incoming[yes][x], incoming[no][x]);
                        *bit = a || b;
                        if a != b {
                            clears += self.locals[x].width(layouts)[1];
                            if clears > MAX_BRANCH_CLEARS {
                                return Err(CLEAR_LIMIT);
                            }
                            plans[if a { no } else { yes }].entry.push(x);
                        }
                    }
                }
                None => return Err(CompileError::Internal("missing MIR terminator".into())),
            }
            let plan = &mut plans[i];
            for inst in block.instructions.iter().rev() {
                let dest = inst.dest;
                if matches!(inst.op, Op::EndBorrow) {
                    clears += self.locals[dest].width(layouts)[1];
                    if clears > MAX_BRANCH_CLEARS {
                        return Err(CLEAR_LIMIT);
                    }
                }
                let mut dead = Vec::new();
                let mut alias = false;
                inst.inputs(|x| {
                    alias |= x == dest;
                    if managed(x) && x != dest && !live[x] {
                        dead.push(x);
                        live[x] = true;
                    }
                });
                if alias && inst.may_collect(self) {
                    return Err(CompileError::Internal(
                        "collecting result aliases an input".into(),
                    ));
                }
                if managed(dest) {
                    if !live[dest] {
                        dead.push(dest);
                    }
                    live[dest] = alias;
                }
                plan.after.push(dead);
            }
            plan.after.reverse();
            incoming[i] = live;
        }
        for (x, &live) in incoming[0].iter().take(self.arity).enumerate() {
            if managed(x) && !live {
                plans[0].entry.push(x);
            }
        }
        // Independently replay the stores forward. A slot read must have a
        // value on every edge. Dead branch-specific values are cleared before
        // the first instruction in the successor. Failure has no managed uses.
        for (i, block) in self.blocks.iter().enumerate() {
            let mut filled = incoming[i].clone();
            for (inst, dead) in block.instructions.iter().zip(&plans[i].after) {
                let mut missing = false;
                inst.inputs(|x| missing |= managed(x) && !filled[x]);
                if missing {
                    return Err(CompileError::Internal("unrooted MIR operand".into()));
                }
                filled[inst.dest] = managed(inst.dest);
                for &x in dead {
                    filled[x] = false;
                }
            }
            let edge = |to: usize| {
                let mut sent = filled.clone();
                for &x in &plans[to].entry {
                    sent[x] = false;
                }
                sent == incoming[to]
            };
            let valid = match block.exit {
                Some(Exit::Branch(_, a, b)) => edge(a) && edge(b),
                Some(Exit::Jump(to)) => edge(to),
                Some(Exit::Return(value)) => filled
                    .iter()
                    .enumerate()
                    .all(|(x, &rooted)| rooted == (value == Some(x) && managed(x))),
                None => false,
            };
            if !valid {
                return Err(CompileError::Internal("invalid MIR root transition".into()));
            }
        }
        Ok(plans)
    }
}
