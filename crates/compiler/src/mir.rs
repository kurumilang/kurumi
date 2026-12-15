//! Typed, non-SSA control flow. Calls and checked operations have an implicit
//! failure exit: propagate the status without committing the destination.
use crate::{Analysis, Ast, CompileError, Kind, NodeId, Semantics, Span, Symbol, Syntax, Type};

pub type Local = usize;
pub type BlockId = usize;

#[derive(Debug)]
pub struct Program {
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
    let program =
        build(analysis).map_err(|e| CompileError::Internal(format!("MIR lowering failed: {e}")))?;
    program.validate()?;
    Ok(program)
}

fn build(analysis: &Analysis<'_>) -> Result<Program, &'static str> {
    if !analysis.diagnostics.is_empty() {
        return Err("cannot lower invalid input");
    }
    let facts = analysis
        .semantics
        .as_ref()
        .ok_or("missing semantic analysis")?;
    let text = analysis.text.ok_or("missing source")?;
    let ast = &analysis.ast;
    let mut indices = vec![None; ast.nodes.len()];
    for (i, &id) in ast.roots.iter().enumerate() {
        indices[id] = Some(i);
    }
    let mut entry = None;
    let mut functions = Vec::with_capacity(ast.roots.len());
    for (index, &id) in ast.roots.iter().enumerate() {
        let Syntax::Function {
            name, params, body, ..
        } = &ast.nodes[id].syntax
        else {
            return Err("expected function");
        };
        if &text[name.start..name.end] == "main" {
            entry = Some(index);
        }
        let result = facts.types[id].ok_or("missing function type")?;
        let mut b = Builder {
            text,
            ast,
            facts,
            indices: &mut indices,
            current: 0,
            function: Function {
                arity: params.len(),
                result,
                locals: Vec::new(),
                blocks: vec![Block::default()],
            },
        };
        for &param in params {
            let slot = b.local(b.ty(param)?);
            b.indices[param] = Some(slot);
        }
        if b.statements(*body)? {
            b.end(Exit::Return(None));
        }
        functions.push(b.function);
    }
    Ok(Program {
        functions,
        entry: entry.ok_or("missing main")?,
    })
}

struct Builder<'a> {
    text: &'a str,
    ast: &'a Ast,
    facts: &'a Semantics,
    // Declarations have unique IDs throughout a checked file.
    indices: &'a mut [Option<usize>],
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
                    let src = self.expr(*value)?;
                    let slot = self.local(self.ty(s)?);
                    self.emit(slot, Op::Copy(src), node.span);
                    self.indices[s] = Some(slot);
                }
                Syntax::Assignment { op, value, .. } => {
                    let dest = self.resolve(s)?;
                    let rhs = self.expr(*value)?;
                    let operation = if op.kind == Kind::Assign {
                        Op::Copy(rhs)
                    } else {
                        Op::Binary(Kind::Plus, dest, rhs)
                    };
                    self.emit(dest, operation, op.span);
                }
                Syntax::CallStatement(call) => {
                    self.expr(*call)?;
                }
                Syntax::Return(value) => {
                    let result = value.map(|v| self.expr(v)).transpose()?;
                    self.end(Exit::Return(result));
                    return Ok(false);
                }
                Syntax::Conditional {
                    condition,
                    then_block,
                    else_block,
                } => {
                    let test = self.expr(*condition)?;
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

    fn expr(&mut self, id: NodeId) -> Result<Local, &'static str> {
        let node = &self.ast.nodes[id];
        let mut span = node.span;
        let op = match &node.syntax {
            Syntax::Name => return self.resolve(id),
            Syntax::Group(inner) => return self.expr(*inner),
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
                let args = args
                    .iter()
                    .map(|&a| self.expr(a))
                    .collect::<Result<Vec<_>, _>>()?;
                if self.facts.resolutions[id] == Some(Symbol::Print) {
                    Op::Print(args[0])
                } else {
                    Op::Call(self.resolve(id)?, args)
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
                    Op::Unary(op.kind, self.expr(*operand)?)
                }
            }
            Syntax::Binary { op, left, right } => {
                span = op.span;
                let a = self.expr(*left)?;
                if matches!(op.kind, Kind::And | Kind::Or) {
                    let dest = self.local(Type::Bool);
                    self.emit(dest, Op::Copy(a), span);
                    let branch = self.current;
                    let eval = self.new_block();
                    self.current = eval;
                    let b = self.expr(*right)?;
                    self.emit(dest, Op::Copy(b), span);
                    let join = self.new_block();
                    self.end(Exit::Jump(join));
                    self.function.blocks[branch].exit = Some(if op.kind == Kind::And {
                        Exit::Branch(a, eval, join)
                    } else {
                        Exit::Branch(a, join, eval)
                    });
                    self.current = join;
                    return Ok(dest);
                }
                Op::Binary(op.kind, a, self.expr(*right)?)
            }
            _ => return Err("invalid expression"),
        };
        let dest = self.local(self.ty(id)?);
        self.emit(dest, op, span);
        Ok(dest)
    }
}

impl Program {
    pub fn validate(&self) -> Result<(), CompileError> {
        let invalid =
            |reason: &str| CompileError::Internal(format!("MIR validation failed: {reason}"));
        let main = self
            .functions
            .get(self.entry)
            .ok_or_else(|| invalid("invalid entry"))?;
        if main.arity != 0 || main.result != Type::Unit {
            return Err(invalid("invalid entry signature"));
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
            f.validate(&self.functions).map_err(invalid)?;
        }
        Ok(())
    }
}

impl Function {
    fn validate(&self, functions: &[Function]) -> Result<(), &'static str> {
        // The core has no loops. Forward edges make block order topological.
        let mut incoming = vec![None; self.blocks.len()];
        let mut entry = vec![false; self.locals.len()];
        entry[..self.arity].fill(true);
        incoming[0] = Some(entry);
        for (i, block) in self.blocks.iter().enumerate() {
            let mut init = incoming[i].take().ok_or("unreachable block")?;
            let read = |n: Local, assigned: &[bool]| {
                if assigned.get(n) == Some(&true) {
                    Ok(self.locals[n])
                } else {
                    Err("invalid or uninitialized local")
                }
            };
            for inst in &block.instructions {
                let ty = |n| read(n, &init);
                let result = match &inst.op {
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
                if self.locals.get(inst.dest) != Some(&result) {
                    return Err("invalid destination");
                }
                init[inst.dest] = true;
            }
            let mut merge = |target: usize| -> Result<(), &'static str> {
                if target <= i || target >= incoming.len() {
                    return Err("invalid control flow edge");
                }
                if let Some(existing) = &mut incoming[target] {
                    for (a, b) in existing.iter_mut().zip(&init) {
                        *a &= *b;
                    }
                } else {
                    incoming[target] = Some(init.clone());
                }
                Ok(())
            };
            match block.exit.ok_or("missing terminator")? {
                Exit::Return(value) => {
                    if value.map_or(Ok(Type::Unit), |v| read(v, &init))? != self.result {
                        return Err("invalid return type");
                    }
                }
                Exit::Jump(to) => merge(to)?,
                Exit::Branch(test, yes, no) => {
                    if read(test, &init)? != Type::Bool {
                        return Err("invalid branch condition");
                    }
                    merge(yes)?;
                    merge(no)?;
                }
            }
        }
        Ok(())
    }
}

/// String locals live directly in registered slots. Clear a slot at its last
/// use, or on entry to a successor that does not need the value.
#[derive(Default)]
pub struct RootPlan {
    pub entry: Vec<Local>,
    pub after: Vec<Vec<Local>>,
}

impl Instruction {
    fn inputs(&self, mut visit: impl FnMut(Local)) {
        match &self.op {
            Op::Int(_) | Op::Bool(_) | Op::Str(_) => {}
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
            Op::Int(_)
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
    pub fn root_plan(&self) -> Result<Vec<RootPlan>, CompileError> {
        let mut plans: Vec<_> = self.blocks.iter().map(|_| RootPlan::default()).collect();
        let mut incoming = vec![Vec::new(); self.blocks.len()];
        let mut clears = 0;
        for (i, block) in self.blocks.iter().enumerate().rev() {
            let mut live = vec![false; self.locals.len()];
            match block.exit {
                Some(Exit::Return(value)) => {
                    if let Some(x) = value {
                        live[x] = self.locals[x] == Type::Str;
                    }
                }
                Some(Exit::Jump(to)) => live.clone_from(&incoming[to]),
                Some(Exit::Branch(_, yes, no)) => {
                    for (x, bit) in live.iter_mut().enumerate() {
                        let (a, b) = (incoming[yes][x], incoming[no][x]);
                        *bit = a || b;
                        if a != b {
                            clears += 1;
                            if clears > 65536 {
                                return Err(CompileError::Limit(
                                    "native function exceeds 65536 branch root clears",
                                ));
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
                let mut dead = Vec::new();
                let mut alias = false;
                inst.inputs(|x| {
                    alias |= x == dest;
                    if self.locals[x] == Type::Str && x != dest && !live[x] {
                        dead.push(x);
                        live[x] = true;
                    }
                });
                if alias && inst.may_collect(self) {
                    return Err(CompileError::Internal(
                        "collecting result aliases an input".into(),
                    ));
                }
                if self.locals[dest] == Type::Str {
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
        for x in 0..self.arity {
            if self.locals[x] == Type::Str && !incoming[0][x] {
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
                inst.inputs(|x| missing |= self.locals[x] == Type::Str && !filled[x]);
                if missing {
                    return Err(CompileError::Internal("unrooted MIR operand".into()));
                }
                filled[inst.dest] = self.locals[inst.dest] == Type::Str;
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
                    .all(|(x, &rooted)| rooted == (value == Some(x) && self.result == Type::Str)),
                None => false,
            };
            if !valid {
                return Err(CompileError::Internal("invalid MIR root transition".into()));
            }
        }
        Ok(plans)
    }
}
